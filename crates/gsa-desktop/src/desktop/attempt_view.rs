//! Orthogonal attempt/status and result navigation. No collection or raw reports.
use super::{clear, label};
use adw::prelude::*;
use gsa_workspace::*;
use gtk::{
    accessible::{Property, State},
    glib,
};
use std::{rc::Rc, time::UNIX_EPOCH};

/// Only safe presentation values from the accepted operation, regardless of page.
pub(super) fn operation_announcement(
    session: &WorkspaceSession,
    request: &JobRequest,
) -> Option<String> {
    match request {
        JobRequest::Discover { .. } => Some(session.heading()),
        JobRequest::Assess { token, key, .. } => {
            let attempt = session.installation(key)?.latest_attempt.as_ref()?;
            if attempt.token != *token {
                return None;
            }
            Some(if attempt.outcome.is_none() {
                format!("Starting assessment for {}.", attempt.installation.title)
            } else {
                format!(
                    "{}. {}. {}",
                    attempt.installation.title,
                    attempt.heading(),
                    attempt.explanation(),
                )
            })
        }
    }
}

/// Native 1.5 dialog: both the default activation and Escape keep the operation.
pub(super) fn quit_confirmation(discovery: bool) -> adw::AlertDialog {
    let (heading, body, keep) = if discovery {
        (
            "Quit during discovery?",
            "Quitting stops this session and clears its in-memory results.",
            "Keep discovering",
        )
    } else {
        (
            "Quit during assessment?",
            "Quitting discards the active attempt and clears results kept only in this session. Game and launcher settings are not changed.",
            "Keep assessing",
        )
    };
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.set_widget_name("quit-confirmation");
    dialog.add_responses(&[("keep", keep), ("quit", "Quit application")]);
    dialog.set_response_appearance("quit", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("keep"));
    dialog.set_close_response("keep");
    // The destructive response is deliberately never initially focused.
    dialog.set_focus(dialog.default_widget().as_ref());
    dialog
}

pub(super) struct AttemptView {
    pub root: gtk::Box,
    pub actions: gtk::Box,
    busy: adw::Banner,
    owner: gtk::Label,
    recheck: gtk::Label,
    heading: gtk::Label,
    explanation: gtk::Label,
    guard: gtk::Label,
    diagnostic: adw::Banner,
    payload_notice: adw::Banner,
    details: gtk::Expander,
    /// Compact workspace replacement for the inline `details` expander.
    details_button: gtk::Button,
    metadata: gtk::Label,
    elapsed: gtk::Label,
    spinner: gtk::Spinner,
    attempt: gtk::Button,
    previous: gtk::Button,
    evidence: gtk::Button,
    new_result: gtk::Button,
    quiet_on_clean_success: bool,
    compact: bool,
}
impl AttemptView {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.set_widget_name("attempt-status");
        root.add_css_class("card");
        root.add_css_class("gsa-attempt-card");
        let busy = adw::Banner::builder()
            .use_markup(false)
            .revealed(false)
            .build();
        let owner = label("", "metadata");
        let recheck = label("", "gsa-recheck");
        recheck.set_selectable(true);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let spinner = gtk::Spinner::new();
        let heading = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .accessible_role(gtk::AccessibleRole::Status)
            .hexpand(true)
            .build();
        heading.add_css_class("title-4");
        row.append(&spinner);
        row.append(&heading);
        let explanation = label("", "body");
        let guard = label("", "metadata");
        let diagnostic = adw::Banner::builder()
            .use_markup(false)
            .revealed(false)
            .build();
        let payload_notice = adw::Banner::builder()
            .use_markup(false)
            .revealed(false)
            .build();
        let metadata = label("", "metadata");
        let elapsed = label("", "caption");
        elapsed.add_css_class("dim-label");
        elapsed.add_css_class("numeric");
        root.append(&busy);
        root.append(&row);
        root.append(&recheck);
        row.append(&elapsed);
        let details_button = gtk::Button::with_label("Details");
        details_button.set_widget_name("attempt-details");
        details_button.add_css_class("flat");
        details_button.set_valign(gtk::Align::Center);
        details_button.set_tooltip_text(Some(
            "Show collection details: guard status, attempt timing and the full assessment summary",
        ));
        details_button.set_visible(false);
        row.append(&details_button);
        root.append(&explanation);
        root.append(&diagnostic);
        root.append(&payload_notice);
        let details = super::expander("Collection details");
        let detail_content = gtk::Box::new(gtk::Orientation::Vertical, 6);
        detail_content.set_margin_top(6);
        for widget in [&owner, &guard, &metadata] {
            detail_content.append(widget);
        }
        details.set_child(Some(&detail_content));
        root.append(&details);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_halign(gtk::Align::Start);
        let attempt = gtk::Button::with_label("View attempt");
        let previous = gtk::Button::with_label("View previous result");
        let evidence = gtk::Button::with_label("View attempt evidence");
        let new_result = gtk::Button::with_label("View new result");
        for button in [&attempt, &previous, &evidence, &new_result] {
            actions.append(button);
        }
        root.append(&actions);
        Self {
            root,
            actions,
            busy,
            owner,
            recheck,
            heading,
            explanation,
            guard,
            diagnostic,
            payload_notice,
            details,
            details_button,
            metadata,
            elapsed,
            spinner,
            attempt,
            previous,
            evidence,
            new_result,
            quiet_on_clean_success: false,
            compact: false,
        }
    }
    pub fn set_quiet_on_clean_success(&mut self, quiet: bool) {
        self.quiet_on_clean_success = quiet;
    }
    /// Workspace mode: one compact status strip whose Details button opens the
    /// Collection details dialog instead of expanding the same text inline.
    pub fn use_details_button(&mut self, on_details: impl Fn() + 'static) {
        self.compact = true;
        self.root.add_css_class("gsa-attempt-compact");
        self.root.set_spacing(4);
        self.details.set_visible(false);
        self.details_button.connect_clicked(move |_| on_details());
    }
    pub fn collection_details(&self, session: &WorkspaceSession) -> CollectionDetails {
        collection_details(session)
    }
    pub fn connect_intent(&self, handler: impl Fn(SessionIntent) + 'static) {
        let handler = Rc::new(handler);
        for (button, intent) in [
            (&self.attempt, SessionIntent::ViewAttempt),
            (&self.previous, SessionIntent::ViewPreviousResult),
            (&self.evidence, SessionIntent::ViewAttemptEvidence),
            (&self.new_result, SessionIntent::ViewNewResult),
        ] {
            let handler = handler.clone();
            button.connect_clicked(move |_| handler(intent.clone()));
        }
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn render(&self, session: &WorkspaceSession, library: bool) {
        let snap = AttemptRenderSnapshot::from_session(session, library);
        self.render_snapshot(&snap, library);
    }

    pub fn render_snapshot(&self, snap: &AttemptRenderSnapshot, library: bool) {
        banner(&self.busy, &snap.busy_banner);
        text(&self.owner, &snap.owner_label);
        if self.heading.label() != snap.heading {
            self.heading
                .update_property(&[Property::Label(&snap.heading)]);
        }
        text(&self.heading, &snap.heading);
        text(&self.explanation, &snap.explanation);
        let has_recheck = snap.recheck_result.is_some();
        for class in ["gsa-good", "gsa-medium", "gsa-neutral"] {
            self.recheck.remove_css_class(class);
        }
        if let Some((status, message)) = &snap.recheck_result {
            self.recheck.add_css_class(match status {
                RecheckStatus::Confirmed => "gsa-good",
                RecheckStatus::Different => "gsa-medium",
                RecheckStatus::Unverified => "gsa-neutral",
            });
            text(&self.recheck, &format!("{}\n{message}", status.label()));
        } else {
            text(&self.recheck, "");
        }
        if snap.hide_explanation_for_complete {
            self.explanation.set_visible(false);
        }
        text(&self.guard, snap.guard);
        let diagnostic_text = if snap.inconsistent_report {
            "The returned assessment and guard statuses are inconsistent. This attempt is not a finalized result. Advice from this attempt is withheld."
        } else {
            ""
        };
        banner(&self.diagnostic, diagnostic_text);
        text(&self.metadata, &snap.metadata);
        banner(&self.payload_notice, snap.payload_notice);
        // Ordinary text outside the status node; ticks are not live announcements.
        text(&self.elapsed, &snap.elapsed);
        let spinning = snap.running || (snap.discovery && library);
        let finished = snap.record_is_some && !spinning;
        self.details.set_visible(!self.compact && finished);
        self.details_button.set_visible(self.compact && finished);
        self.spinner.set_visible(spinning);
        self.spinner.set_spinning(spinning);
        self.spinner.update_state(&[State::Busy(spinning)]);
        self.attempt.set_visible(snap.show_attempt);
        self.previous.set_visible(snap.show_previous);
        self.evidence.set_visible(snap.show_evidence);
        self.new_result.set_visible(snap.show_new_result);
        self.actions.set_visible(
            snap.show_attempt || snap.show_previous || snap.show_evidence || snap.show_new_result,
        );
        let clean_success = self.quiet_on_clean_success
            && !library
            && !spinning
            && snap.busy_banner.is_empty()
            && diagnostic_text.is_empty()
            && snap.payload_notice.is_empty()
            && !has_recheck
            && !snap.show_attempt
            && !snap.show_previous
            && !snap.show_evidence
            && !snap.show_new_result
            && snap.clean_completed_consistent;
        self.root.set_visible(snap.has_content && !clean_success);
    }
}

pub(super) struct AttemptRenderSnapshot {
    pub has_content: bool,
    pub discovery: bool,
    pub busy_banner: String,
    pub owner_label: String,
    pub running: bool,
    pub heading: String,
    pub explanation: String,
    pub hide_explanation_for_complete: bool,
    pub recheck_result: Option<(RecheckStatus, String)>,
    pub guard: &'static str,
    pub inconsistent_report: bool,
    pub metadata: String,
    pub payload_notice: &'static str,
    pub elapsed: String,
    pub record_is_some: bool,
    pub show_attempt: bool,
    pub show_previous: bool,
    pub show_evidence: bool,
    pub show_new_result: bool,
    pub clean_completed_consistent: bool,
}

impl AttemptRenderSnapshot {
    pub fn from_session(session: &WorkspaceSession, library: bool) -> Self {
        let active = session.active();
        let selected = session.selected();
        let own = selected.and_then(|row| session.installation(&row.key));
        let active_attempt = match active {
            Some(JobRequest::Assess { key, .. }) => session
                .installation(key)
                .and_then(|state| state.latest_attempt.as_ref()),
            _ => None,
        };
        let record = if library {
            active_attempt
        } else {
            own.and_then(|state| state.latest_attempt.as_ref())
        };
        let discovery = matches!(active, Some(JobRequest::Discover { .. }));
        let running = record.is_some_and(|attempt| attempt.outcome.is_none());
        let busy_banner = if discovery {
            "Library discovery is in progress. Wait for it to finish before starting an assessment."
                .into()
        } else if let Some(attempt) = active_attempt {
            if library || selected.is_none_or(|row| row.key != attempt.owner_key) {
                format!(
                    "Assessment in progress for {} · {}\nWait for this attempt to finish before starting another.",
                    attempt.installation.title, attempt.owner_key
                )
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let progress = session.progress();
        let owner_label = record.map_or_else(String::new, |attempt| attempt.installation.label());
        let heading = if discovery && library {
            progress.map_or("Starting discovery…", AttemptProgress::stage_label)
        } else if running {
            progress.map_or("Starting assessment…", AttemptProgress::stage_label)
        } else {
            record.map_or("", AttemptRecord::heading)
        }
        .to_owned();
        let explanation = record
            .filter(|_| !running)
            .map_or("", AttemptRecord::explanation)
            .to_owned();
        let report = record.and_then(AttemptRecord::report);
        let recheck_result = own
            .filter(|_| !library)
            .and_then(InstallationSession::recheck_result)
            .map(|(status, message)| (status, message.to_owned()));
        let hide_explanation_for_complete = report.is_some_and(|r| {
            r.finalizable() && r.analysis_status() != gsa_core::model::AnalysisStatus::Partial
        });
        let guard = report.map_or("", |report| report.guard);
        let inconsistent_report = report.is_some_and(|report| !report.consistent());
        let metadata = record.map_or_else(String::new, attempt_metadata);
        let payload_notice = if record.is_some_and(|attempt| {
            matches!(attempt.outcome, Some(AttemptOutcome::ServiceFailure(_)))
        }) {
            if own.is_some_and(InstallationSession::can_view_previous) {
                "No report available for this attempt — Your previous result is still available."
            } else {
                "No report available for this attempt"
            }
        } else {
            ""
        };
        let elapsed = if (discovery && library) || running {
            progress.map(AttemptProgress::elapsed_label)
        } else {
            record.map(|attempt| attempt.elapsed.clone())
        }
        .unwrap_or_default();
        let show_attempt = active_attempt.is_some()
            && (library
                || own.is_none_or(|state| state.viewed_result.is_some())
                || selected.is_none_or(|row| {
                    active_attempt.is_some_and(|attempt| row.key != attempt.owner_key)
                }));
        let show_previous = !library && own.is_some_and(InstallationSession::can_view_previous);
        let show_evidence = !library && own.is_some_and(InstallationSession::can_view_evidence);
        let show_new_result = !library && own.is_some_and(InstallationSession::can_view_new);
        let has_content = record.is_some() || active.is_some();
        let clean_completed_consistent = report.is_some_and(|r| {
            r.finalizable()
                && r.analysis_status() == gsa_core::model::AnalysisStatus::Completed
                && r.consistent()
        });
        Self {
            has_content,
            discovery,
            busy_banner,
            owner_label,
            running,
            heading,
            explanation,
            hide_explanation_for_complete,
            recheck_result,
            guard,
            inconsistent_report,
            metadata,
            payload_notice,
            elapsed,
            record_is_some: record.is_some(),
            show_attempt,
            show_previous,
            show_evidence,
            show_new_result,
            clean_completed_consistent,
        }
    }
}

fn text(label: &gtk::Label, text: &str) {
    if label.label() != text {
        label.set_label(text);
    }
    label.set_visible(!text.is_empty());
}
fn banner(widget: &adw::Banner, text: &str) {
    if widget.title() != text {
        widget.set_title(text);
    }
    widget.set_revealed(!text.is_empty());
}
pub(super) fn attempt_metadata(attempt: &AttemptRecord) -> String {
    let started = attempt
        .started_wall
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_secs()).ok())
        .and_then(|seconds| glib::DateTime::from_unix_local(seconds).ok())
        .and_then(|time| time.format("%H:%M:%S").ok())
        .map_or_else(|| "Unknown local time".into(), |time| time.to_string());
    let duration = attempt.duration.map_or_else(
        || {
            attempt
                .elapsed
                .strip_prefix("Elapsed ")
                .unwrap_or("00:00")
                .to_owned()
        },
        duration_text,
    );
    format!(
        "Attempt {} · Started {started} · Duration {duration}",
        attempt.number
    )
}
fn duration_text(duration: std::time::Duration) -> String {
    let seconds = duration.as_secs();
    if seconds >= 3600 {
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

/// Rebuild only when summary text changed; never rebuild reading widgets on ticks.
pub(super) fn summary_text(state: Option<&InstallationSession>) -> String {
    let Some(state) = state else {
        return "Ready to assess\nRead the available setup evidence without changing game, launcher or system settings. Choose Assess to begin.".into();
    };
    let Some(viewed) = &state.viewed_result else {
        if state.can_view_new() {
            return "A new result is available. Choose View new result to read its evidence and limits.".into();
        }
        if state.can_view_evidence() {
            return "Choose View attempt evidence to read the safely retained evidence from this attempt. Advice from this attempt is withheld.".into();
        }
        return if state
            .latest_attempt
            .as_ref()
            .is_some_and(|a| a.outcome.is_some())
        {
            format!(
                "No report available for this attempt{}",
                if state.can_view_previous() {
                    "\nYour previous result is still available."
                } else {
                    ""
                }
            )
        } else {
            String::new()
        };
    };
    let attempt = viewed.attempt();
    let Some(report) = attempt.report() else {
        return [
            attempt.installation.label(),
            attempt_metadata(attempt),
            "Report payload unavailable.".into(),
        ]
        .join("\n");
    };
    let mut parts = Vec::new();
    match viewed {
        ViewedResult::Finalized(_)
            if state
                .latest_attempt
                .as_ref()
                .is_some_and(|latest| latest.token != attempt.token) =>
        {
            parts.push(format!("Previous result — Attempt {}", attempt.number));
            parts.push("This result is from an earlier attempt in this session; it is not the result of the latest attempt.".into());
        }
        ViewedResult::AttemptEvidence(_) => {
            parts.push(format!(
                "Evidence from interrupted attempt — Attempt {}",
                attempt.number
            ));
            parts.push("Only safely retained evidence from this attempt is shown. Advice from this attempt is withheld.".into());
        }
        _ => {}
    }
    parts.extend([
        attempt.installation.label(),
        attempt_metadata(attempt),
        report.status.into(),
        report.explanation.clone(),
        report.guard.into(),
    ]);
    if let Some(recovery) = report.recovery {
        parts.push(recovery.into());
    }
    if let Some(detail) = report.insight_detail() {
        parts.push(detail);
    }
    parts.push(format!(
        "\nCollected setup\n{} settings · {} file checks · {} recorded collection gaps",
        report
            .settings
            .iter()
            .filter(|s| !s.is_diagnostic())
            .count(),
        report.binaries.len(),
        report.groups.iter().map(|g| g.gaps.len()).sum::<usize>() + report.report_wide.len(),
    ));
    if !report.components.is_empty() {
        parts.push("\nGraphics components · Selected runner".into());
        parts.extend(
            report
                .components
                .iter()
                .map(|c| format!("{}: {} · {}", c.name, c.value, c.file_identity)),
        );
        parts.push("Version labels are runner build records; DLL matches are separate checks of installed files. Use during gameplay is not verified. Open Diagnostics & Evidence and choose a Graphics components tile for revisions and sources.".into());
    }
    parts.join("\n")
}
/// Workspace variant of [`summary_text`]: a finalized summary repeats what the
/// compact status strip and its Details dialog already show, so only the
/// "previous result" / "interrupted attempt" context lines are kept.
pub(super) fn workspace_summary_text(state: Option<&InstallationSession>) -> String {
    let text = summary_text(state);
    if text.starts_with("Ready to assess") {
        return String::new();
    }
    if !text.contains("Guard:") {
        return text;
    }
    if text.starts_with("Previous result") || text.starts_with("Evidence from interrupted") {
        return text.lines().take(2).collect::<Vec<_>>().join("\n");
    }
    String::new()
}

pub(super) fn render_summary(box_: &gtk::Box, text: &str) {
    clear(box_);
    if text.is_empty() {
        box_.set_visible(false);
        return;
    }
    box_.set_visible(true);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("card");
    card.add_css_class("gsa-summary-card");
    if !text.contains("Guard:") {
        for (n, line) in text.lines().enumerate() {
            card.append(&label(line, if n == 0 { "title-4" } else { "body" }));
        }
        box_.append(&card);
        return;
    }
    if text.starts_with("Previous result") || text.starts_with("Evidence from interrupted") {
        for line in text.lines().take(2) {
            card.append(&label(line, "body"));
        }
    }
    let details = super::expander("Assessment details");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    super::detail_view::append_text(
        &content,
        &format!(
            "{text}\n\nResults are not saved automatically. Use Save assessment to keep a local copy."
        ),
        "assessment",
    );
    details.set_child(Some(&content));
    card.append(&details);
    let session_note = label("This session only", "caption");
    session_note.add_css_class("dim-label");
    card.append(&session_note);
    box_.append(&card);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CollectionDetails {
    pub installation_label: Option<String>,
    pub attempt_metadata: Option<String>,
    pub status: String,
    pub explanation: String,
    pub guard: Option<String>,
    pub recovery: Option<String>,
    pub insight_detail: Option<String>,
    pub consistent: Option<bool>,
    pub recheck: Option<(RecheckStatus, String)>,
    pub summary_text: String,
}

impl CollectionDetails {
    pub fn formatted_text(&self) -> String {
        if self.summary_text.contains("Guard:") {
            let mut text = self.summary_text.clone();
            if let Some((_, label)) = &self.recheck {
                text.push_str(&format!("\n\nRecheck: {label}"));
            }
            text.push_str(
                "\n\nResults are not saved automatically. Use Save assessment to keep a local copy.",
            );
            return text;
        }
        let mut parts = Vec::new();
        if let Some(label) = &self.installation_label {
            parts.push(label.clone());
        }
        if let Some(metadata) = &self.attempt_metadata {
            parts.push(metadata.clone());
        }
        parts.push(self.status.clone());
        if !self.explanation.is_empty() {
            parts.push(self.explanation.clone());
        }
        if let Some(guard) = &self.guard {
            parts.push(guard.clone());
        }
        if let Some(rec) = &self.recovery
            && rec != &self.explanation
        {
            parts.push(rec.clone());
        }
        if let Some(detail) = &self.insight_detail {
            parts.push(detail.clone());
        }
        if !self.summary_text.is_empty() && self.attempt_metadata.is_some() {
            parts.push(self.summary_text.clone());
        }
        parts.join("\n")
    }
}

pub(super) fn collection_details(session: &WorkspaceSession) -> CollectionDetails {
    let selected = session.selected();
    let state = selected.and_then(|row| session.installation(&row.key));
    let record = state.and_then(|s| {
        s.viewed_result
            .as_ref()
            .map(|v| v.attempt().as_ref())
            .or(s.latest_attempt.as_ref())
    });
    let report = record.and_then(AttemptRecord::report);
    let running = record.is_some_and(|attempt| attempt.outcome.is_none());
    let discovery = matches!(session.active(), Some(JobRequest::Discover { .. }));
    let status = if running {
        session
            .progress()
            .map_or("Starting assessment…", AttemptProgress::stage_label)
            .to_owned()
    } else if discovery && record.is_none() {
        session
            .progress()
            .map_or("Starting discovery…", AttemptProgress::stage_label)
            .to_owned()
    } else if let Some(report) = report {
        report.status.to_owned()
    } else {
        record
            .map_or("Ready to assess", AttemptRecord::heading)
            .to_owned()
    };
    let explanation = if running {
        String::new()
    } else if let Some(report) = report {
        report.recovery.unwrap_or(&report.explanation).to_owned()
    } else {
        record
            .map_or(
                "Read the available setup evidence without changing game, launcher or system settings. Choose Assess to begin.",
                AttemptRecord::explanation,
            )
            .to_owned()
    };
    CollectionDetails {
        installation_label: record
            .map(|attempt| attempt.installation.label())
            .or_else(|| selected.map(InstallationView::label)),
        attempt_metadata: record.map(attempt_metadata),
        status,
        explanation,
        guard: report.map(|r| r.guard.to_owned()),
        recovery: report.and_then(|r| r.recovery.map(str::to_owned)),
        insight_detail: report.and_then(|r| r.insight_detail()),
        consistent: report.map(|r| r.consistent()),
        recheck: state.and_then(InstallationSession::recheck_result),
        summary_text: summary_text(state),
    }
}

#[cfg(test)]
mod tests;
