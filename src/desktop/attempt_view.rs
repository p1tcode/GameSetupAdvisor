//! Orthogonal attempt/status and result navigation. No collection or raw reports.
use super::{clear, label};
use crate::workspace::*;
use adw::prelude::*;
use gtk::{
    accessible::{Property, State},
    glib,
};
use std::{rc::Rc, time::UNIX_EPOCH};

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
    busy: gtk::Label,
    owner: gtk::Label,
    heading: gtk::Label,
    explanation: gtk::Label,
    guard: gtk::Label,
    diagnostic: gtk::Label,
    payload_notice: gtk::Label,
    metadata: gtk::Label,
    elapsed: gtk::Label,
    spinner: gtk::Spinner,
    attempt: gtk::Button,
    previous: gtk::Button,
    evidence: gtk::Button,
    new_result: gtk::Button,
}
impl AttemptView {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_widget_name("attempt-status");
        let busy = label("", "body");
        let owner = label("", "metadata");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let spinner = gtk::Spinner::new();
        let heading = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        heading.add_css_class("heading");
        row.append(&spinner);
        row.append(&heading);
        let explanation = label("", "body");
        let guard = label("", "metadata");
        let diagnostic = label("", "body");
        let payload_notice = label("", "body");
        let metadata = label("", "metadata");
        let elapsed = label("", "metadata");
        root.append(&busy);
        root.append(&owner);
        root.append(&row);
        for widget in [
            &explanation,
            &guard,
            &diagnostic,
            &payload_notice,
            &metadata,
            &elapsed,
        ] {
            root.append(widget);
        }
        let attempt = gtk::Button::with_label("View attempt");
        let previous = gtk::Button::with_label("View previous result");
        let evidence = gtk::Button::with_label("View attempt evidence");
        let new_result = gtk::Button::with_label("View new result");
        // Vertical navigation stays reachable with long labels/enlarged text.
        for button in [&attempt, &previous, &evidence, &new_result] {
            button.set_halign(gtk::Align::Start);
            root.append(button);
        }
        Self {
            root,
            busy,
            owner,
            heading,
            explanation,
            guard,
            diagnostic,
            payload_notice,
            metadata,
            elapsed,
            spinner,
            attempt,
            previous,
            evidence,
            new_result,
        }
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
        text(&self.busy, &busy);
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
        text(&self.guard, report.map_or("", |report| report.guard));
        text(
            &self.diagnostic,
            if report.is_some_and(|report| !report.consistent()) {
                "The returned assessment and guard statuses are inconsistent. This attempt is not a finalized result. Advice from this attempt is withheld."
            } else {
                ""
            },
        );
        text(
            &self.metadata,
            &record.map_or_else(String::new, attempt_metadata),
        );
        text(
            &self.payload_notice,
            if record.is_some_and(|attempt| {
                matches!(attempt.outcome, Some(AttemptOutcome::ServiceFailure(_)))
            }) {
                if own.is_some_and(InstallationSession::can_view_previous) {
                    "No report available for this attempt\nYour previous result is still available."
                } else {
                    "No report available for this attempt"
                }
            } else {
                ""
            },
        );
        // Ordinary text outside the status node; ticks are not live announcements.
        let elapsed = if (discovery && library) || running {
            progress.map(AttemptProgress::elapsed_label)
        } else {
            record.map(|attempt| attempt.elapsed.clone())
        };
        text(&self.elapsed, elapsed.as_deref().unwrap_or(""));
        let spinning = running || (discovery && library);
        self.spinner.set_visible(spinning);
        self.spinner.set_spinning(spinning);
        self.spinner.update_state(&[State::Busy(spinning)]);
        self.attempt.set_visible(
            active_attempt.is_some()
                && (library
                    || own.is_none_or(|state| state.viewed_result.is_some())
                    || selected.is_none_or(|row| {
                        active_attempt.is_some_and(|attempt| row.key != attempt.owner_key)
                    })),
        );
        self.previous
            .set_visible(!library && own.is_some_and(InstallationSession::can_view_previous));
        self.evidence
            .set_visible(!library && own.is_some_and(InstallationSession::can_view_evidence));
        self.new_result
            .set_visible(!library && own.is_some_and(InstallationSession::can_view_new));
        self.root.set_visible(record.is_some() || active.is_some());
    }
}

fn text(label: &gtk::Label, text: &str) {
    if label.label() != text {
        label.set_label(text);
    }
    label.set_visible(!text.is_empty());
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
        report.explanation.into(),
        report.guard.into(),
    ]);
    if report.guard_state() == crate::guard::GuardState::Completed {
        parts.push("Monitoring completion does not establish complete assessment coverage.".into());
    }
    parts.push("This view shows existing assessment data only. Whole-setup assessment is not yet available.".into());
    parts.join("\n")
}
pub(super) fn render_summary(box_: &gtk::Box, text: &str) {
    clear(box_);
    for (n, line) in text.lines().enumerate() {
        box_.append(&label(line, if n == 0 { "heading" } else { "body" }));
    }
    box_.append(&label("This session only", "metadata"));
    box_.append(&label(
        "Results are not saved automatically and will be cleared when the application closes.",
        "metadata",
    ));
}
