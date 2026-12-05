//! Orthogonal attempt/status and result navigation. No collection or raw reports.
use super::{clear, label};
use crate::workspace::*;
use adw::prelude::*;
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
    pub fn render(&self, session: &WorkspaceSession, library: bool) {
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
        let busy = if discovery {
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
        banner(&self.busy, &busy);
        let progress = session.progress();
        text(
            &self.owner,
            &record.map_or_else(String::new, |attempt| attempt.installation.label()),
        );
        let heading = if discovery && library {
            progress.map_or("Starting discovery…", AttemptProgress::stage_label)
        } else if running {
            progress.map_or("Starting assessment…", AttemptProgress::stage_label)
        } else {
            record.map_or("", AttemptRecord::heading)
        };
        if self.heading.label() != heading {
            self.heading.update_property(&[Property::Label(heading)]);
        }
        text(&self.heading, heading);
        text(
            &self.explanation,
            record
                .filter(|_| !running)
                .map_or("", AttemptRecord::explanation),
        );
        let report = record.and_then(AttemptRecord::report);
        let result = own
            .filter(|_| !library)
            .and_then(InstallationSession::recheck_result);
        let has_recheck = result.is_some();
        for class in ["gsa-good", "gsa-medium", "gsa-neutral"] {
            self.recheck.remove_css_class(class);
        }
        if let Some((status, message)) = result {
            self.recheck.add_css_class(match status {
                RecheckStatus::Confirmed => "gsa-good",
                RecheckStatus::Different => "gsa-medium",
                RecheckStatus::Unverified => "gsa-neutral",
            });
            text(&self.recheck, &format!("{}\n{message}", status.label()));
        } else {
            text(&self.recheck, "");
        }
        if report.is_some_and(|r| {
            r.finalizable() && r.analysis_status() != crate::model::AnalysisStatus::Partial
        }) {
            self.explanation.set_visible(false);
        }
        text(&self.guard, report.map_or("", |report| report.guard));
        let diagnostic_text = if report.is_some_and(|report| !report.consistent()) {
            "The returned assessment and guard statuses are inconsistent. This attempt is not a finalized result. Advice from this attempt is withheld."
        } else {
            ""
        };
        banner(&self.diagnostic, diagnostic_text);
        text(
            &self.metadata,
            &record.map_or_else(String::new, attempt_metadata),
        );
        let payload_notice_text = if record.is_some_and(|attempt| {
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
        banner(&self.payload_notice, payload_notice_text);
        // Ordinary text outside the status node; ticks are not live announcements.
        let elapsed = if (discovery && library) || running {
            progress.map(AttemptProgress::elapsed_label)
        } else {
            record.map(|attempt| attempt.elapsed.clone())
        };
        text(&self.elapsed, elapsed.as_deref().unwrap_or(""));
        let spinning = running || (discovery && library);
        let finished = record.is_some() && !spinning;
        self.details.set_visible(!self.compact && finished);
        self.details_button.set_visible(self.compact && finished);
        self.spinner.set_visible(spinning);
        self.spinner.set_spinning(spinning);
        self.spinner.update_state(&[State::Busy(spinning)]);
        let show_attempt = active_attempt.is_some()
            && (library
                || own.is_none_or(|state| state.viewed_result.is_some())
                || selected.is_none_or(|row| {
                    active_attempt.is_some_and(|attempt| row.key != attempt.owner_key)
                }));
        let show_previous = !library && own.is_some_and(InstallationSession::can_view_previous);
        let show_evidence = !library && own.is_some_and(InstallationSession::can_view_evidence);
        let show_new_result = !library && own.is_some_and(InstallationSession::can_view_new);
        self.attempt.set_visible(show_attempt);
        self.previous.set_visible(show_previous);
        self.evidence.set_visible(show_evidence);
        self.new_result.set_visible(show_new_result);
        let has_content = record.is_some() || active.is_some();
        let clean_success = self.quiet_on_clean_success
            && !library
            && !spinning
            && busy.is_empty()
            && diagnostic_text.is_empty()
            && payload_notice_text.is_empty()
            && !has_recheck
            && !show_attempt
            && !show_previous
            && !show_evidence
            && !show_new_result
            && report.is_some_and(|r| {
                r.finalizable()
                    && r.analysis_status() == crate::model::AnalysisStatus::Completed
                    && r.consistent()
            });
        self.root.set_visible(has_content && !clean_success);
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
    let report = attempt.report().expect("viewed payload");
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
        parts.push("Version labels are runner build records; DLL matches are separate checks of installed files. Use during gameplay is not verified. Open Evidence and choose a Graphics components tile for revisions and sources.".into());
    }
    parts.join("\n")
}
/// Workspace variant of [`summary_text`]: a finalized summary repeats what the
/// compact status strip and its Details dialog already show, so only the
/// "previous result" / "interrupted attempt" context lines are kept.
pub(super) fn workspace_summary_text(state: Option<&InstallationSession>) -> String {
    let text = summary_text(state);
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
mod tests {
    use super::*;
    use crate::{
        collection::{
            DiscoveryEnvelope, DiscoveryReport, GameSummary, InstallationKind, Instance,
            IntegrationPolicy, Launcher,
        },
        guard::{GuardReason, GuardState, InsightDetail, InsightIssue, InsightStage},
        model::{AnalysisStatus, SchemaVersion, Tool},
    };

    const STEAM_KEY: &str = "steam-native-2183900-0123456789ab";
    const LUTRIS_KEY: &str = "lutris-native-0123456789ab";

    fn sample_discovery() -> DiscoveryReport {
        DiscoveryReport {
            schema_version: SchemaVersion::V1,
            envelope: DiscoveryEnvelope::Discovery,
            tool: Tool::Gamesetupadvisor,
            tool_version: "synthetic".into(),
            games: vec![
                GameSummary {
                    key: STEAM_KEY.into(),
                    title: "Space Marine 2".into(),
                    instance: "steam-native".into(),
                    build: Some("18004210".into()),
                },
                GameSummary {
                    key: LUTRIS_KEY.into(),
                    title: "Lutris Sample".into(),
                    instance: "lutris-native".into(),
                    build: None,
                },
            ],
            support_tools: Vec::new(),
            instances: vec![
                Instance {
                    id: "steam-native".into(),
                    launcher: Launcher::Steam,
                    installation: InstallationKind::Native,
                    policy: IntegrationPolicy::Enabled,
                    detected: true,
                    format: "steam-vdf".into(),
                },
                Instance {
                    id: "lutris-native".into(),
                    launcher: Launcher::Lutris,
                    installation: InstallationKind::Native,
                    policy: IntegrationPolicy::Enabled,
                    detected: true,
                    format: "lutris-json".into(),
                },
            ],
            coverage: Vec::new(),
        }
    }

    fn loaded_session() -> WorkspaceSession {
        let mut session = WorkspaceSession::default();
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&sample_discovery())),
        }));
        session.intent(SessionIntent::Activate(STEAM_KEY.into()));
        session
    }

    fn run_report_attempt(
        session: &mut WorkspaceSession,
        mut report: crate::collection::AutomaticReport,
        status: AnalysisStatus,
        guard_state: GuardState,
        guard_reason: Option<GuardReason>,
    ) {
        let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        report.status = status;
        report.guard.state = guard_state;
        report.guard.reason = guard_reason;
        let view = ReportView::project(report, token).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token,
            key,
            result: Ok(Box::new(view)),
        }));
    }

    fn steam_report_with_low_latency(
        val: &str,
        with_steam_obs: bool,
    ) -> crate::collection::AutomaticReport {
        let mut r = crate::desktop::tests::rich_steam_report();
        r.observations
            .retain(|o| o.source != "steam.launch_options");
        if with_steam_obs {
            r.observations.push(crate::collection::Observation {
                source: "steam.launch_options".into(),
                method: crate::collection::Method::Configuration,
                kind: crate::model::FactKind::Configured,
                sha256: Some("c".repeat(64)),
            });
        }
        r.proton_configuration.clear();
        crate::collection::proton_config::record(
            &mut r.proton_configuration,
            "PROTON_VKD3D_LOWLATENCY",
            val,
            "steam.launch_options",
            crate::collection::pacing::Selection::Configured,
        );
        r
    }

    #[test]
    fn collection_details_covers_ready_completed_interrupted_and_previous_states() {
        let mut session = loaded_session();

        // 1. Ready (no attempt yet) — no duplicate lines in formatted_text()
        let ready = collection_details(&session);
        assert_eq!(ready.status, "Ready to assess");
        assert!(ready.attempt_metadata.is_none());
        assert!(ready.guard.is_none());
        assert!(ready.installation_label.is_some());
        let ready_text = ready.formatted_text();
        assert_eq!(ready_text.matches("Ready to assess").count(), 1);
        assert_eq!(
            ready_text
                .matches("Read the available setup evidence")
                .count(),
            1
        );

        // 2. Finalized Completed attempt
        let report = steam_report_with_low_latency("1", true);
        run_report_attempt(
            &mut session,
            report,
            AnalysisStatus::Completed,
            GuardState::Completed,
            None,
        );
        let completed = collection_details(&session);
        assert!(completed.attempt_metadata.is_some());
        assert_eq!(completed.status, "Assessment finished");
        assert_eq!(
            completed.guard.as_deref(),
            Some("Guard: Monitoring completed")
        );
        assert_eq!(completed.consistent, Some(true));
        assert!(completed.summary_text.contains("Collected setup"));
        assert!(
            completed
                .formatted_text()
                .contains("Results are not saved automatically")
        );

        // 2b. Finalized Completed attempt with Recheck includes Recheck line before save notice
        let prev_token = session.report(STEAM_KEY).unwrap().token;
        let recheck_id = session
            .report(STEAM_KEY)
            .unwrap()
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap()
            .detail
            .id
            .clone();
        let JobRequest::Assess { token: r_tok, .. } = session
            .intent(SessionIntent::Recheck {
                token: prev_token,
                card: recheck_id,
            })
            .unwrap()
        else {
            panic!("expected Recheck");
        };
        let mut rechecked_report = steam_report_with_low_latency("0", true);
        rechecked_report.status = AnalysisStatus::Completed;
        rechecked_report.guard.state = GuardState::Completed;
        rechecked_report.guard.reason = None;
        let r_view = ReportView::project(rechecked_report, r_tok).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: r_tok,
            key: STEAM_KEY.into(),
            result: Ok(Box::new(r_view)),
        }));
        let rechecked = collection_details(&session);
        assert_eq!(
            rechecked.recheck.as_ref().map(|(s, _)| *s),
            Some(RecheckStatus::Confirmed)
        );
        let rechecked_text = rechecked.formatted_text();
        let recheck_pos = rechecked_text.find("Recheck: ").unwrap();
        let footer_pos = rechecked_text
            .find("Results are not saved automatically")
            .unwrap();
        assert!(recheck_pos < footer_pos);

        // 3. Interrupted Aborted attempt with InsightDetail -> recovery & insight_detail surfaced without duplication
        let mut aborted = crate::desktop::tests::rich_steam_report();
        aborted.guard.insight = Some(InsightDetail {
            stage: InsightStage::CommandLine,
            issue: InsightIssue::PermissionDenied,
            os_error: Some(13),
            process_state: None,
            process_flags: None,
            process_threads: None,
        });
        run_report_attempt(
            &mut session,
            aborted,
            AnalysisStatus::Aborted,
            GuardState::Aborted,
            Some(GuardReason::MissingInsight),
        );
        let interrupted = collection_details(&session);
        let rec = interrupted.recovery.as_deref().unwrap();
        assert!(interrupted.insight_detail.is_some());
        assert_eq!(interrupted.formatted_text().matches(rec).count(), 1);

        // 4. Inconsistent attempt (Completed + GuardState::Aborted)
        run_report_attempt(
            &mut session,
            crate::desktop::tests::rich_steam_report(),
            AnalysisStatus::Completed,
            GuardState::Aborted,
            Some(GuardReason::MissingInsight),
        );
        let inconsistent = collection_details(&session);
        assert_eq!(inconsistent.consistent, Some(false));

        // 5. ServiceFailure after finalized Completed -> viewed_result remains Previous result
        run_report_attempt(
            &mut session,
            crate::desktop::tests::rich_steam_report(),
            AnalysisStatus::Completed,
            GuardState::Completed,
            None,
        );
        let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        assert!(session.apply(JobEvent::Finished {
            token,
            key,
            result: Err(ServiceError::Failed),
        }));
        session.intent(SessionIntent::ViewPreviousResult);
        let previous = collection_details(&session);
        assert!(previous.summary_text.contains("Previous result — Attempt"));
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn quiet_on_clean_success_collapses_only_clean_completed_and_preserves_all_non_clean_states() {
        crate::desktop::tests::on_gtk_thread(|| {
            let mut attempt_view = AttemptView::new();
            let window = adw::Window::builder()
                .default_width(820)
                .default_height(600)
                .content(&attempt_view.root)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            crate::desktop::tests::settle();

            let mut session = loaded_session();

            // 1. Default AttemptView::new() (quiet == false) keeps Completed visible
            run_report_attempt(
                &mut session,
                crate::desktop::tests::rich_steam_report(),
                AnalysisStatus::Completed,
                GuardState::Completed,
                None,
            );
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());

            // 2. quiet == true collapses clean finalized Completed (library == false)
            attempt_view.set_quiet_on_clean_success(true);
            attempt_view.render(&session, false);
            assert!(!attempt_view.root.is_visible());
            let details = attempt_view.collection_details(&session);
            assert_eq!(details.status, "Assessment finished");

            // 3. Pending (in-progress Assess) keeps visible
            let JobRequest::Assess {
                token: pending_tok,
                key: pending_key,
                ..
            } = session.intent(SessionIntent::Assess).unwrap()
            else {
                panic!("expected Assess");
            };
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());

            // 4. library == true keeps visible while active
            attempt_view.render(&session, true);
            assert!(attempt_view.root.is_visible());

            // 5. Foreign assessment running while selected game has Completed attempt (busy non-empty)
            let mut foreign_report = crate::desktop::tests::rich_steam_report();
            foreign_report.status = AnalysisStatus::Completed;
            foreign_report.guard.state = GuardState::Completed;
            foreign_report.guard.reason = None;
            let foreign_view = ReportView::project(foreign_report, pending_tok).unwrap();
            assert!(session.apply(JobEvent::Finished {
                token: pending_tok,
                key: pending_key.clone(),
                result: Ok(Box::new(foreign_view)),
            }));
            session.intent(SessionIntent::Activate(LUTRIS_KEY.into()));
            let JobRequest::Assess {
                token: lutris_tok,
                key: lutris_key,
                ..
            } = session.intent(SessionIntent::Assess).unwrap()
            else {
                panic!("expected Assess on Lutris");
            };
            session.intent(SessionIntent::Activate(STEAM_KEY.into()));
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
            assert!(attempt_view.busy.is_revealed());
            assert!(attempt_view.attempt.is_visible());
            assert!(session.apply(JobEvent::Finished {
                token: lutris_tok,
                key: lutris_key,
                result: Err(ServiceError::Failed),
            }));

            // 6. AnalysisStatus::Partial keeps visible even when quiet == true
            run_report_attempt(
                &mut session,
                crate::desktop::tests::rich_steam_report(),
                AnalysisStatus::Partial,
                GuardState::Completed,
                None,
            );
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());

            // 6b. Workspace compact mode swaps the inline expander for a Details button,
            // and the separate summary card no longer repeats the finalized summary.
            assert!(attempt_view.details.is_visible());
            assert!(!attempt_view.details_button.is_visible());
            let opened = std::rc::Rc::new(std::cell::Cell::new(0));
            let opened_slot = opened.clone();
            attempt_view.use_details_button(move || opened_slot.set(opened_slot.get() + 1));
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
            assert!(attempt_view.root.has_css_class("gsa-attempt-compact"));
            assert!(!attempt_view.details.is_visible());
            assert!(attempt_view.details_button.is_visible());
            assert!(attempt_view.elapsed.is_visible());
            attempt_view.details_button.emit_clicked();
            assert_eq!(opened.get(), 1);
            let full = summary_text(session.installation(STEAM_KEY));
            assert!(full.contains("Guard:"));
            assert_eq!(workspace_summary_text(session.installation(STEAM_KEY)), "");
            // Compact mode never shows the Details button while work is running.
            let JobRequest::Assess {
                token: running_tok,
                key: running_key,
                ..
            } = session.intent(SessionIntent::Assess).unwrap()
            else {
                panic!("expected Assess");
            };
            attempt_view.render(&session, false);
            assert!(!attempt_view.details_button.is_visible());
            let mut partial = crate::desktop::tests::rich_steam_report();
            partial.status = AnalysisStatus::Partial;
            partial.guard.state = GuardState::Completed;
            partial.guard.reason = None;
            assert!(session.apply(JobEvent::Finished {
                token: running_tok,
                key: running_key,
                result: Ok(Box::new(ReportView::project(partial, running_tok).unwrap())),
            }));
            attempt_view.render(&session, false);
            assert!(attempt_view.details_button.is_visible());

            // 7. Blocked, Aborted, Failed keep visible
            for (status, guard_state, guard_reason) in [
                (
                    AnalysisStatus::Blocked,
                    GuardState::Blocked,
                    Some(GuardReason::TargetRunning),
                ),
                (
                    AnalysisStatus::Aborted,
                    GuardState::Aborted,
                    Some(GuardReason::MissingInsight),
                ),
                (
                    AnalysisStatus::Failed,
                    GuardState::Failed,
                    Some(GuardReason::HostVisibility),
                ),
            ] {
                run_report_attempt(
                    &mut session,
                    crate::desktop::tests::rich_steam_report(),
                    status,
                    guard_state,
                    guard_reason,
                );
                attempt_view.render(&session, false);
                assert!(attempt_view.root.is_visible());
            }

            // 8. Inconsistent guard (Completed + GuardState::Aborted) keeps visible
            run_report_attempt(
                &mut session,
                crate::desktop::tests::rich_steam_report(),
                AnalysisStatus::Completed,
                GuardState::Aborted,
                Some(GuardReason::MissingInsight),
            );
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
            assert!(attempt_view.diagnostic.is_revealed());
            assert!(attempt_view.evidence.is_visible());

            // 9. All RecheckStatus variants (Different, Confirmed, Unverified) on finalized Completed keep visible
            for (recheck_val, with_obs, expected_status) in [
                ("1", true, RecheckStatus::Different),
                ("0", true, RecheckStatus::Confirmed),
                ("0", false, RecheckStatus::Unverified),
            ] {
                run_report_attempt(
                    &mut session,
                    steam_report_with_low_latency("1", true),
                    AnalysisStatus::Completed,
                    GuardState::Completed,
                    None,
                );
                attempt_view.render(&session, false);
                assert!(!attempt_view.root.is_visible());

                let prev_token = session.report(&pending_key).unwrap().token;
                let recheck_id = session
                    .report(&pending_key)
                    .unwrap()
                    .settings
                    .iter()
                    .find(|s| {
                        s.control
                            .as_ref()
                            .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
                    })
                    .unwrap()
                    .detail
                    .id
                    .clone();
                let JobRequest::Assess { token: r_tok, .. } = session
                    .intent(SessionIntent::Recheck {
                        token: prev_token,
                        card: recheck_id,
                    })
                    .unwrap()
                else {
                    panic!("expected Recheck");
                };
                let mut recheck_report = steam_report_with_low_latency(recheck_val, with_obs);
                recheck_report.status = AnalysisStatus::Completed;
                recheck_report.guard.state = GuardState::Completed;
                recheck_report.guard.reason = None;
                let r_view = ReportView::project(recheck_report, r_tok).unwrap();
                assert!(session.apply(JobEvent::Finished {
                    token: r_tok,
                    key: pending_key.clone(),
                    result: Ok(Box::new(r_view)),
                }));
                assert_eq!(
                    session
                        .installation(&pending_key)
                        .unwrap()
                        .recheck_result()
                        .map(|(s, _)| s),
                    Some(expected_status)
                );
                attempt_view.render(&session, false);
                assert!(attempt_view.root.is_visible());
                assert!(attempt_view.recheck.is_visible());
            }

            // 10. ServiceFailure + View previous result keeps visible
            let JobRequest::Assess {
                token: fail_tok, ..
            } = session.intent(SessionIntent::Assess).unwrap()
            else {
                panic!("expected Assess");
            };
            assert!(session.apply(JobEvent::Finished {
                token: fail_tok,
                key: pending_key.clone(),
                result: Err(ServiceError::Failed),
            }));
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
            assert!(attempt_view.payload_notice.is_revealed());
            assert!(attempt_view.previous.is_visible());

            // 11. View new result switcher keeps visible
            let JobRequest::Assess { token: new_tok, .. } =
                session.intent(SessionIntent::Assess).unwrap()
            else {
                panic!("expected Assess");
            };
            session.intent(SessionIntent::ViewPreviousResult);
            let mut completed_new = crate::desktop::tests::rich_steam_report();
            completed_new.status = AnalysisStatus::Completed;
            let new_view = ReportView::project(completed_new, new_tok).unwrap();
            assert!(session.apply(JobEvent::Finished {
                token: new_tok,
                key: pending_key,
                result: Ok(Box::new(new_view)),
            }));
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
            assert!(attempt_view.new_result.is_visible());

            window.close();
            crate::desktop::tests::settle();
        });
    }
}
