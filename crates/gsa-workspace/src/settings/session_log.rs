use super::types::*;
use super::*;

pub(super) fn project_session_log(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
    rows: &mut Vec<SettingView>,
) {
    use collection::session_log;
    let mut add = |key: &str,
                   title: String,
                   current: String,
                   suggested: &str,
                   observed: bool,
                   facts: Vec<String>| {
        rows.push(SettingView {
            kind: CardKind::SessionLog,
            control: None,
            area: SetupArea::Graphics,
            title: title.clone(),
            current,
            suggested: if finalizable(report) {
                suggested
            } else {
                "Withheld"
            }
            .into(),
            state: if !finalizable(report) {
                FindingState::Withheld
            } else if observed {
                FindingState::Historical
            } else {
                FindingState::ImportFailed
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            detail: EvidenceRow {
                id: format!("{}:{}:session-log:{key}", installation.key, token.0),
                title,
                facts,
            },
        });
    };
    if let Some(log) = &report.inspection.session_log {
        if !finalizable(report)
            || !log.valid()
            || report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|c| c.steam_app_id)
                != Some(log.app_id)
        {
            add("import", "Earlier session · Log evidence".into(), "Unverified".into(), "Import a matching log", false, vec!["Log evidence is unavailable for this assessment. Import a log for the selected game after collection can complete.".into()]);
            return;
        }
        let mut facts = session_log::facts(log);
        facts.push(format!(
            "{}. Equal labels do not establish identical binaries, game builds or settings.",
            session_log::runner_comparison(log, &report.launch.facts.runner)
        ));
        add(
            "import",
            "Earlier session · Proton log".into(),
            "App ID matches".into(),
            "Current setup unverified",
            true,
            facts.clone(),
        );
        for (index, component) in log.components.iter().enumerate() {
            add(
                &format!("component-{index}"),
                format!("Earlier session · {}", component.component.label()),
                component.label.clone(),
                if component.component == session_log::ComponentKind::Proton {
                    session_log::runner_comparison(log, &report.launch.facts.runner)
                } else {
                    "Binary identity unverified"
                },
                true,
                facts.clone(),
            );
        }
        add(
            "modules",
            "Earlier session · Graphics DLL loads".into(),
            session_log::module_value(log),
            "Loaded bytes unverified",
            true,
            facts.clone(),
        );
        add(
            "waitable",
            "Earlier session · Waitable swapchains".into(),
            session_log::waitable_value(log),
            if log.waitable.is_some() {
                "Historical counter only"
            } else if log
                .runtime
                .as_ref()
                .is_some_and(|r| r.swapchain.waitable_handle_seen)
            {
                "Handle setup reported; use unknown"
            } else {
                "Logging coverage unknown"
            },
            true,
            facts.clone(),
        );
        add(
            "reflex",
            "Earlier session · Reflex calls".into(),
            session_log::reflex_value(log).into(),
            "Pacing execution unverified",
            true,
            facts.clone(),
        );
        add(
            "pacing-path",
            "Earlier session · Pacing path".into(),
            session_log::path_value(log).into(),
            if log.runtime.is_none() {
                "Not retained by this import"
            } else if log.runtime.as_ref().is_some_and(|r| r.path_observed()) {
                "Historical statement only"
            } else {
                "Path coverage unknown"
            },
            true,
            facts,
        );
    } else if let Some(gap) = report
        .evidence
        .coverage
        .iter()
        .find(|g| g.source == "session_log.import")
    {
        let (reason, next_step) = session_log::import_problem(gap.issue);
        add("import", "Earlier session · Log import".into(), reason.into(), next_step, false, vec![format!("Import issue: {}", code(&gap.issue)), format!("{reason}. {next_step}."), "No session results were imported. Choose one completed local Proton log for this Steam App ID. The full file is streamed with bounded memory and a two-minute import budget. Mixed sessions, malformed files and files changing during collection are rejected. No settings were changed.".into()]);
    }
}
