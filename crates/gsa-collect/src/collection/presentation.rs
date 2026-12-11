//! Human-readable automatic reports; the JSON vocabulary remains stable.
use super::model::*;
use gsa_core::model::*;
use gsa_core::reports::{code, reason_text};

#[derive(Clone, Debug, Default)]
pub struct LaunchOptionsText {
    pub steam_command: Option<String>,
    pub launcher_command: Option<String>,
    pub launcher_label: Option<String>,
    pub goverlay_env: Option<String>,
    pub changes: Vec<String>,
}

pub type CyberpunkCoverageHook<'a> = &'a dyn Fn(&AutomaticReport) -> String;
pub type LaunchOptionsHook<'a> = &'a dyn Fn(&AutomaticReport) -> Option<LaunchOptionsText>;

#[derive(Default)]
pub struct PresentationHooks<'a> {
    pub cyberpunk_coverage: Option<CyberpunkCoverageHook<'a>>,
    pub launch_options: Option<LaunchOptionsHook<'a>>,
}
use std::{collections::BTreeMap, fmt::Write};

fn words(value: &impl serde::Serialize) -> String {
    code(value).replace('_', " ")
}
fn public_text(value: &str) -> &str {
    if value.len() > 1024
        || value
            .chars()
            .any(|c| c.is_control() || "/\\@$<>".contains(c))
    {
        "This detail is unavailable."
    } else {
        value
    }
}
fn numeric_version(value: &str) -> &str {
    if value.len() <= 32
        && value.split('.').count() >= 2
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        value
    } else {
        "unknown"
    }
}
fn list(values: impl IntoIterator<Item = String>, empty: &str) -> String {
    let result = values.into_iter().collect::<Vec<_>>().join(", ");
    if result.is_empty() {
        empty.into()
    } else {
        result
    }
}
fn value(value: &Option<SettingValue>) -> String {
    match value {
        None => "unspecified".into(),
        Some(SettingValue::Unknown) => "unknown (unsupported value)".into(),
        Some(SettingValue::CompatFlags(flags)) => {
            list(flags.iter().map(code), "no recognized flags")
        }
        _ => gsa_core::reports::value(value),
    }
}
fn issue(issue: CollectionIssue) -> &'static str {
    match issue {
        CollectionIssue::Missing => "source not present",
        CollectionIssue::Unreadable => "source could not be read",
        CollectionIssue::UnsafePath => "path did not meet read-only boundary requirements",
        CollectionIssue::Changed => "source changed during collection",
        CollectionIssue::TooLarge => "source exceeds the size limit",
        CollectionIssue::Limit | CollectionIssue::SelectionLimit => "collection limit reached",
        CollectionIssue::UnsupportedFormat => "format is outside the supported parser subset",
        CollectionIssue::Cancelled => "collection cancelled by the process guard",
        CollectionIssue::Ambiguous => "conflicting or ambiguous sources",
        CollectionIssue::GameMismatch => "log belongs to a different game",
        CollectionIssue::UnexpectedLogHeader => "unexpected or repeated log header",
        CollectionIssue::UnknownVersion => "version could not be established",
        CollectionIssue::UnsupportedChain => "launch chain could not be fully interpreted",
        CollectionIssue::NotCollected => "not collected in the current scope",
        CollectionIssue::RuntimeUnknown => "actual runtime use is unknown",
        CollectionIssue::ComponentIdentityUnknown => "exact component family/revision is unknown",
        CollectionIssue::LauncherChainsUnverified => {
            "real launcher startup detection still needs validation"
        }
    }
}
fn coverage(out: &mut String, gaps: &[Gap]) {
    if gaps.is_empty() {
        return;
    }
    out.push_str("\nCoverage limits:\n");
    for gap in gaps {
        if gap.source == "session_log.import" {
            let (reason, next_step) = super::session_log::import_problem(gap.issue);
            let _ = writeln!(
                out,
                "  {}: {} — {reason}. {next_step}.",
                words(&gap.area),
                gap.source
            );
            continue;
        }
        let _ = writeln!(
            out,
            "  {}: {} — {}",
            words(&gap.area),
            gap.source,
            issue(gap.issue)
        );
    }
}
pub fn discovery_text(report: &DiscoveryReport) -> String {
    let mut out = format!(
        "Discovered games: {} (identity/index reads only)\n",
        report.games.len()
    );
    for game in &report.games {
        let _ = writeln!(out, "  {}  {} [{}]", game.key, game.title, game.instance);
    }
    if report.games.is_empty() {
        out.push_str(
            "  No games discovered. Manual registration is available with register --help.\n",
        );
    }
    let _ = writeln!(
        out,
        "\nSteam support tools excluded from game selection: {}",
        report.support_tools.len()
    );
    for tool in &report.support_tools {
        let _ = writeln!(out, "  {} [{}]", tool.title, tool.instance);
    }
    out.push_str("\nIntegrations:\n");
    for instance in &report.instances {
        let detection = if instance.policy == IntegrationPolicy::Disabled {
            "not checked"
        } else if instance.detected {
            "detected"
        } else {
            "not detected"
        };
        let _ = writeln!(
            out,
            "  {}: {}; {} | {}",
            instance.id,
            words(&instance.policy),
            detection,
            instance.format
        );
    }
    coverage(&mut out, &report.coverage);
    out.push_str("\nUse gsadvisor analyze GAME with a key above. No file selection is required.\n");
    out
}
fn declarations(out: &mut String, title: &str, values: &BTreeMap<String, SettingValue>) {
    let _ = writeln!(out, "\n{title}:");
    if values
        .keys()
        .all(|key| key.starts_with("launch.misplaced."))
    {
        out.push_str("  No declarations collected.\n");
    }
    for (key, val) in values {
        if key.starts_with("launch.misplaced.") {
            continue;
        }
        let _ = writeln!(out, "  {key}: {}", value(&Some(val.clone())));
    }
}
impl AutomaticReport {
    pub fn partial_summary(&self) -> Option<String> {
        if self.status != AnalysisStatus::Partial
            || self.guard.state != crate::guard::GuardState::Completed
            || self.guard.reason.is_some()
        {
            return None;
        }
        let profile = self.launch.launcher_configuration.as_ref();
        let platform = self.runner.execution.as_ref().map(|e| e.platform);
        let checked = if let Some(wine) =
            profile.filter(|p| p.complete).and_then(|p| p.wine.as_ref())
        {
            use super::lutris_wine::Layout;
            if matches!(wine.layout, Layout::Proton | Layout::Wine | Layout::Custom) {
                format!(
                    "Lutris profile read. {} found on disk.",
                    wine.selection(self)
                )
            } else {
                format!("Lutris profile read. {}.", wine.status())
            }
        } else if self.native_scope() {
            "The launcher selects the native Linux game.".into()
        } else if self
            .runner
            .selection
            .as_ref()
            .is_some_and(|s| s.installation_found)
        {
            "The selected runner was found on disk.".into()
        } else if profile.is_some_and(|p| p.complete) {
            "The saved launcher profile was read.".into()
        } else if super::environment::selected_steam_files_read(self) {
            "Steam launch settings were read.".into()
        } else {
            let files = self.inspection.binaries.len();
            let values = self.launch.setting_sources.len();
            format!(
                "Collection finished. GSA checked {files} file{} and read {values} saved environment value{}.",
                if files == 1 { "" } else { "s" },
                if values == 1 { "" } else { "s" }
            )
        };
        let gap = if self
            .evidence
            .coverage
            .iter()
            .any(|g| g.source == "selected_configuration")
        {
            "The selected launcher configuration could not be read completely."
        } else if profile.is_some_and(|p| p.launch_unresolved)
            || self
                .evidence
                .coverage
                .iter()
                .any(|g| g.source == "launch_chain")
        {
            "An additional launch command could change these settings."
        } else if platform == Some(LaunchPlatform::Windows) {
            "The graphics renderer used during play is unverified."
        } else if self
            .evidence
            .coverage
            .iter()
            .any(|g| g.source == "game_settings")
        {
            "Some in-game settings could not be read."
        } else if platform == Some(LaunchPlatform::Unknown) {
            "The launcher’s Windows or Linux selection is unverified."
        } else if self.evidence.coverage.is_empty() {
            "The available evidence covers only part of this setup."
        } else if self.evidence.coverage.len() == 1 {
            "One collection gap is listed in Evidence."
        } else {
            return Some(format!(
                "{checked} {} collection gaps are listed in Evidence.",
                self.evidence.coverage.len()
            ));
        };
        Some(format!("{checked} {gap}"))
    }
}

pub fn text(report: &AutomaticReport) -> String {
    text_with_hooks(report, &PresentationHooks::default())
}

pub fn text_with_hooks(report: &AutomaticReport, hooks: &PresentationHooks<'_>) -> String {
    let native = report.native_scope();
    let mut out = format!(
        "GameSetupAdvisor — {}\nGame: {}\nStatus: {} | guard: {}",
        report.game.title,
        report.game.key,
        words(&report.status),
        words(&report.guard.state)
    );
    if let Some(reason) = report.guard.reason {
        let _ = write!(out, " ({})", words(&reason));
    }
    if let Some(summary) = report.partial_summary() {
        let _ = write!(out, "\n{summary}");
    }
    if report.guard.reason == Some(crate::guard::GuardReason::MissingInsight)
        && let Some(detail) = report.guard.insight
    {
        let _ = write!(out, "\n{}", detail.text());
    }
    out.push_str("\nBasis: guarded automatic collection; private paths hidden.\nIncluded files and configured declarations do not establish runtime use.\nUnspecified = no value collected; unknown = a value or fact could not be established. Neither implies a default.\n");
    if report.guard.state == crate::guard::GuardState::Completed
        && report.guard.reason.is_none()
        && matches!(
            report.status,
            AnalysisStatus::Completed | AnalysisStatus::Partial
        )
    {
        if let Some(build) = super::current_build(report) {
            let _ = writeln!(
                out,
                "Current Steam build: {build} (manifest metadata; earlier-session build unverified)"
            );
        }
        if let Some(saved) = super::cyberpunk::saved(report) {
            let _ = writeln!(
                out,
                "Cyberpunk 2077 · Frame Generation: {} · {}",
                saved.display(),
                hooks
                    .cyberpunk_coverage
                    .map(|f| f(report))
                    .unwrap_or_else(|| "saved setting collected".to_owned())
            );
        }
        for metadata in &report.runner.components {
            let _ = writeln!(
                out,
                "\n{} · Selected runner: {} (runner metadata; loaded version unverified)",
                metadata.component.label(),
                metadata.value()
            );
            for fact in metadata.facts() {
                let _ = writeln!(out, "  {fact}");
            }
        }
        for component in [
            super::graphics::Component::Dxvk,
            super::graphics::Component::Vkd3dProton,
            super::graphics::Component::DxvkNvapi,
        ] {
            if report
                .runner
                .components
                .iter()
                .any(|m| m.component == component)
                || report
                    .inspection
                    .binaries
                    .iter()
                    .any(|b| b.area == Area::Runner)
            {
                let identity = super::graphics::artifacts::identify(report, component);
                let _ = writeln!(out, "\n{} · {}", component.label(), identity.summary);
                for fact in identity.facts {
                    let _ = writeln!(out, "  {fact}");
                }
            }
            if let Some(session) = super::graphics::session_component(report, component) {
                for fact in session.facts {
                    let _ = writeln!(out, "  {fact}");
                }
            }
        }
        for comparison in super::binary_comparison::compare(&report.inspection.binaries) {
            let _ = writeln!(
                out,
                "\nPrefix {} file {} ({}): {}",
                comparison.component, comparison.slot, comparison.architecture, comparison.result
            );
            for fact in comparison.facts {
                let _ = writeln!(out, "  {fact}");
            }
        }
        let limits = super::frame_limits::limits(report);
        let goal = super::frame_limits::Goal::from_report(report);
        if !limits.is_empty() || goal != super::frame_limits::Goal::Inspect {
            let _ = writeln!(
                out,
                "\nFrame-limit overview · {}",
                super::frame_limits::LIMITATION
            );
            let _ = writeln!(
                out,
                "  Your comparison goal: {}\n  {}",
                goal.label(),
                goal.explanation()
            );
            for limit in limits {
                let _ = writeln!(
                    out,
                    "  {} · {}: {} · {}\n    {}",
                    limit.title,
                    limit.setting,
                    limit.current,
                    limit.comparison(goal),
                    limit.guidance(goal)
                );
            }
        }
        if report.inspection.controllers.is_some() {
            let controllers = super::controllers::summarize(report);
            let _ = writeln!(
                out,
                "\nCPU policy controllers: {}\n  {}",
                controllers.current, controllers.check
            );
            for fact in controllers.facts {
                let _ = writeln!(out, "  {fact}");
            }
            for setting in super::controllers::settings(report)
                .into_iter()
                .chain(super::controllers::rule_settings(report))
                .chain(super::controllers::power::settings(report))
                .chain(super::controllers::falcond::settings(report))
            {
                let _ = writeln!(
                    out,
                    "  {}: {}={} · {}\n    {}\n    {}",
                    setting.title,
                    setting.option,
                    setting.value.as_deref().unwrap_or("not established"),
                    setting.source,
                    setting.note,
                    setting.description
                );
                for fact in setting.facts {
                    let _ = writeln!(out, "    {fact}");
                }
            }
        }
    }
    let graphics = super::graphics_config::settings(report);
    if !report.system.gpus.is_empty() || !graphics.is_empty() {
        out.push_str("\nGPU and rendering configuration:\n");
        for gpu in super::graphics_config::inventory(report) {
            let _ = writeln!(
                out,
                "  {} · {}\n    {}",
                gpu.title, gpu.driver, gpu.selection
            );
            for fact in gpu.facts {
                let _ = writeln!(out, "    {fact}");
            }
        }
        for setting in graphics {
            let _ = writeln!(
                out,
                "  {}={} · {} · {}",
                setting.key.name(),
                setting.value.as_deref().unwrap_or("unsupported value"),
                setting
                    .origin
                    .map_or("unknown source", super::pacing::Origin::label),
                setting.note
            );
            for fact in setting.facts {
                let _ = writeln!(out, "    {fact}");
            }
        }
    }
    if !report.launch.wrapper_files.is_empty() {
        out.push_str("\nLaunch wrapper files:\n");
        for file in &report.launch.wrapper_files {
            for fact in file.facts() {
                let _ = writeln!(out, "  {fact}");
            }
        }
    }
    if let Some(profile) = &report.launch.launcher_configuration {
        let _ = writeln!(
            out,
            "\nSaved launcher configuration: {}",
            profile.environment_order.label()
        );
        for fact in profile.facts() {
            let _ = writeln!(out, "  {fact}");
        }
        if let Some(wine) = &profile.wine {
            let _ = writeln!(
                out,
                "  {} · {} · {}",
                wine.selection(report),
                wine.source(report),
                wine.status()
            );
            for (key, saved) in [("dxvk", &wine.dxvk), ("vkd3d", &wine.vkd3d)] {
                if let Some(s) = saved {
                    let _ = writeln!(
                        out,
                        "  {} · {key}={}",
                        s.source.label(),
                        s.value
                            .map_or("unrecognized", |v| if v { "true" } else { "false" })
                    );
                } else if profile.complete {
                    let basis =
                        if key == "vkd3d" && wine.layout == super::lutris_wine::Layout::Proton {
                            "Proton manages its Direct3D 12 libraries"
                        } else {
                            "Lutris 0.5.22 defaults to on"
                        };
                    let _ = writeln!(out, "  {key} · No saved override · {basis}");
                }
            }
        }
        for control in &profile.controls {
            let _ = writeln!(
                out,
                "  {}: {}={} · saved request only",
                control.source.label(),
                control.key.field(report.integration.launcher),
                control
                    .value
                    .map_or("unrecognized value (withheld)", |v| if v {
                        "true"
                    } else {
                        "false"
                    })
            );
        }
    }
    let proton = super::proton_config::settings(report);
    if !proton.is_empty() {
        out.push_str("\nProton launch configuration:\n");
        for setting in proton {
            let _ = writeln!(
                out,
                "  {}={} · {}",
                setting.key.name(),
                setting
                    .value
                    .as_deref()
                    .unwrap_or("unrecognized value (withheld)"),
                setting.note
            );
            for fact in setting.facts {
                let _ = writeln!(out, "    {fact}");
            }
        }
    }
    if let Some(hygiene) = &report.inspection.mod_hygiene
        && hygiene.conflict_detected
    {
        let engines: Vec<_> = hygiene
            .anti_cheat_engines
            .iter()
            .map(AntiCheatHint::label)
            .collect();
        let _ = writeln!(
            out,
            "\nAnti-cheat mod conflict detected ({}):",
            if engines.is_empty() {
                "Anti-Cheat".to_owned()
            } else {
                engines.join(", ")
            }
        );
        for artifact in &hygiene.artifacts {
            let label = super::mod_hygiene::safe_relative_label(&artifact.relative_path)
                .unwrap_or("This detail is unavailable.");
            let _ = writeln!(
                out,
                "  {} ({}{})",
                label,
                words(&artifact.kind),
                if artifact.is_directory {
                    ", directory"
                } else {
                    ""
                }
            );
        }
        let _ = writeln!(
            out,
            "  Foreign proxy DLLs, ASI injectors, ReShade, or OptiScaler/fgmod alongside anti-cheat can trigger integrity errors or kicks. Remediate with: gsadvisor remediate {} --quarantine (or --disable).",
            report.game.key
        );
    }
    if let Some(crash) = &report.inspection.d3d12_crash_evidence
        && crash.d3d12core_crash_count > 0
    {
        let mut details = Vec::new();
        if let Some(ver) = &crash.engine_version {
            details.push(format!("Unreal Engine {ver}"));
        }
        if let Some(err) = &crash.error_kind {
            details.push(err.clone());
        }
        let suffix = if details.is_empty() {
            String::new()
        } else {
            format!(" ({})", details.join(", "))
        };
        let _ = writeln!(
            out,
            "\nDirectX 12 crash evidence: {} prefix crash dump(s) faulting inside d3d12core{suffix}.",
            crash.d3d12core_crash_count
        );
    }
    if let Some(advice) = &report.assessment.advice {
        out.push_str(&gsa_core::advice_model::advice_text(advice));
    }
    if report
        .assessment
        .settings
        .iter()
        .any(|s| s.recommendation != gsa_core::model::Recommendation::InsufficientBasis)
    {
        out.push_str("\nRecommendations for the saved setup:\n");
        for setting in &report.assessment.settings {
            gsa_core::reports::action_text(&mut out, setting, "  ");
        }
    }
    let _ = writeln!(
        out,
        "\nLaunch-chain syntax: {}\nWrappers (outer to inner): {}",
        words(&report.launch.chain.status),
        list(
            report.launch.chain.wrappers.iter().map(words),
            "none identified"
        )
    );
    if let Some(log) = &report.inspection.session_log {
        out.push_str("\nEarlier session · Imported Proton log:\n");
        if report.guard.state == crate::guard::GuardState::Completed
            && report.guard.reason.is_none()
            && matches!(
                report.status,
                AnalysisStatus::Completed | AnalysisStatus::Partial
            )
            && log.valid()
            && report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|c| c.steam_app_id)
                == Some(log.app_id)
        {
            let _ = writeln!(
                out,
                "  Waitable swapchains: {}\n  Reflex: {}\n  Graphics DLL loads: {}\n  Pacing path: {}",
                super::session_log::waitable_value(log),
                super::session_log::reflex_value(log),
                super::session_log::module_value(log),
                super::session_log::path_value(log)
            );
            let _ = writeln!(
                out,
                "  {} (labels only; loaded bytes and current setup unverified)",
                super::session_log::runner_comparison(log, &report.launch.facts.runner)
            );
            for fact in super::session_log::facts(log) {
                let _ = writeln!(out, "  {fact}");
            }
        } else {
            out.push_str(
                "  Unverified or withheld; import a matching log after assessment can complete.\n",
            );
        }
    }
    if let Some(assignments) = super::launch_assignment_issue(report) {
        let _ = writeln!(out, "Launch-option check: {}", super::ASSIGNMENT_REASON);
        if !assignments.is_empty() {
            let _ = writeln!(
                out,
                "Declarations after wrapper (not resolved environment): {}",
                assignments.join(", ")
            );
        }
        if matches!(
            report.status,
            gsa_core::model::AnalysisStatus::Completed | gsa_core::model::AnalysisStatus::Partial
        ) && report.guard.state == crate::guard::GuardState::Completed
            && report.guard.reason.is_none()
        {
            let _ = writeln!(out, "Supported syntax: {}", super::ASSIGNMENT_FIX);
        } else {
            out.push_str("Syntax guidance withheld; retry assessment.\n");
        }
    }
    for overlap in super::environment::overlaps(report) {
        let _ = writeln!(
            out,
            "\nConfiguration overlap: {} — {}",
            super::environment::name(overlap.key),
            match overlap.matching {
                Some(true) => "matching values",
                Some(false) => "different values",
                None => "unknown values",
            }
        );
        for declaration in &overlap.declarations {
            let _ = writeln!(out, "  {declaration}");
        }
        let _ = writeln!(
            out,
            "  Configured precedence: {}. Runtime use unverified.",
            overlap.configured.as_deref().unwrap_or("unresolved")
        );
        if matches!(
            report.status,
            AnalysisStatus::Completed | AnalysisStatus::Partial
        ) && report.guard.state == crate::guard::GuardState::Completed
            && report.guard.reason.is_none()
        {
            let _ = writeln!(out, "  {}", overlap.guidance);
        }
    }
    if let Some(execution) = &report.runner.execution {
        let _ = writeln!(
            out,
            "Launcher-selected platform: {} | source: {}\nCompatibility type: {}",
            words(&execution.platform),
            execution.source.as_deref().unwrap_or("unknown"),
            words(&execution.compatibility)
        );
        if let Some(runtime) = &execution.steam_runtime {
            let _ = writeln!(
                out,
                "Runtime: {} | {} | source: {} | installation: {}",
                runtime.runtime.name(),
                if execution.compatibility == CompatibilityKind::SteamLinuxRuntime {
                    "selected tool"
                } else {
                    "declared dependency"
                },
                runtime.source,
                if runtime.installation_found {
                    "found"
                } else {
                    "unresolved"
                }
            );
        }
        if native && report.launch.chain.status != ChainStatus::Supported {
            out.push_str("Assessment scope follows the launcher's Linux declaration; the unresolved launch chain may change actual behavior.\n");
        }
    } else {
        out.push_str("Launcher-selected platform: not recorded in this capture\n");
    }
    if report
        .launch
        .chain
        .wrappers
        .contains(&Wrapper::GoverlayFgmod)
    {
        out.push_str("Goverlay fgmod: selected script exports are collected as declarations; shell effects are not evaluated.\n");
    }
    if report.launch.chain.wrappers.contains(&Wrapper::DlssSwapper) {
        out.push_str("dlss-swapper: requested by launch options. The referenced CachyOS helper sets Proton NGX / DXVK-NVAPI DLSS overrides.\n");
    }
    if report
        .launch
        .chain
        .wrappers
        .contains(&Wrapper::GamePerformance)
    {
        out.push_str("game-performance: requested by launch options. The referenced CachyOS helper requests a performance power profile while the command runs.\n");
    }
    if report
        .launch
        .chain
        .wrappers
        .iter()
        .any(|w| matches!(w, Wrapper::DlssSwapper | Wrapper::GamePerformance))
    {
        out.push_str("Helper names identify launcher requests, not resolved executables or successful runtime effects (C013).\n");
    }
    if !report.configuration.pacing.is_empty() {
        out.push_str("\nFrame-pacing configuration (not measured FPS):\n");
        for layer in &report.configuration.pacing {
            let _ = writeln!(
                out,
                "  {}: {}{}",
                layer.source.label(),
                layer.selection.label(),
                layer
                    .issue
                    .map(|i| format!("; {}", words(&i)))
                    .unwrap_or_default()
            );
        }
        for setting in super::pacing::settings(&report.configuration.pacing) {
            let _ = writeln!(
                out,
                "  {}: {}{}",
                setting.option.title(),
                setting.current,
                if setting.uncertain {
                    " · needs evidence"
                } else {
                    " · configured"
                }
            );
            for fact in setting.facts {
                let _ = writeln!(out, "    {fact}");
            }
        }
    }
    for (index, invocation) in report.launch.chain.gamescope.iter().enumerate() {
        let _ = writeln!(
            out,
            "\nGamescope {} configured limits | source: {} | wrapper position: {}",
            index + 1,
            invocation.source_label(),
            invocation.wrapper_index.saturating_add(1)
        );
        for kind in GamescopeLimitKind::ALL {
            let _ = writeln!(
                out,
                "  {} ({}): {}",
                kind.label(),
                kind.argument(),
                kind.configured_value(invocation.last_limit(kind))
            );
            let declarations: Vec<_> = invocation
                .limits
                .iter()
                .filter(|limit| limit.kind == kind)
                .map(|limit| limit.value.to_string())
                .collect();
            if declarations.len() > 1 {
                let _ = writeln!(
                    out,
                    "    Arguments in order: {} (last declaration shown)",
                    declarations.join(" -> ")
                );
            }
        }
        let _ = writeln!(
            out,
            "  Mangoapp requested: {}",
            invocation.mangoapp_requested
        );
        out.push_str("  Configured only; version, runtime use and measured FPS are unknown (C015). Missing or zero arguments do not establish an uncapped game. Refresh-dependent limits are not exact FPS results.\n");
    }
    let saved = |key: &str| match report.configuration.game_declarations.get(key) {
        Some(SettingValue::Integer(n)) => Some(*n),
        _ => None,
    };
    if let (Some(width), Some(height)) = (
        saved("cs2.saved.setting.defaultres"),
        saved("cs2.saved.setting.defaultresheight"),
    ) {
        let _ = writeln!(out, "\nCS2 saved video configuration: {width} × {height}");
        if let Some(vsync) = saved("cs2.saved.setting.mat_vsync") {
            let _ = writeln!(out, "  VSync: {}", if vsync == 0 { "off" } else { "on" });
        }
        if let Some(latency) = saved("cs2.saved.setting.r_low_latency") {
            let label = match latency {
                0 => "off",
                1 => "on",
                2 => "on + NVIDIA Boost",
                _ => "unrecognized",
            };
            let _ = writeln!(
                out,
                "  Low latency: {label} (saved r_low_latency={latency}; C014)"
            );
        }
        out.push_str(
            "  Source: cs2.saved_video, format 16; saved declarations, not runtime measurements.\n",
        );
    }
    if let Some(selection) = &report.runner.selection {
        let already_shown = report.runner.execution.as_ref().is_some_and(|execution| {
            execution.compatibility == CompatibilityKind::SteamLinuxRuntime
                && execution.steam_runtime.as_ref().is_some_and(|runtime| {
                    selection.name == runtime.runtime.name()
                        && selection.source == runtime.source
                        && selection.installation_found == runtime.installation_found
                })
        });
        if !already_shown {
            let _ = writeln!(
                out,
                "Runner selection: {} | source: {} | installation: {}",
                public_text(&selection.name),
                public_text(&selection.source),
                if selection.name == "Native (no compatibility tool)" {
                    "not applicable"
                } else if selection.installation_found {
                    "found"
                } else {
                    "unresolved"
                }
            );
        }
    } else {
        out.push_str("Runner selection: unknown\n");
    }
    if !native {
        let _ = writeln!(
            out,
            "Runner metadata: family {}; version {}",
            words(&report.launch.facts.runner.family),
            String::from(report.launch.facts.runner.version.clone())
        );
        if let Some(script) = &report.launch.facts.runner_script {
            let _ = writeln!(
                out,
                "Runner entry script: exact source match {} (script only)",
                script
                    .revision
                    .as_ref()
                    .map(|r| r.as_str())
                    .unwrap_or("unknown")
            );
        }
        if let Some(component) = &report.launch.facts.bundled_low_latency {
            let _ = writeln!(
                out,
                "Bundled low-latency VKD3D: exact release-artifact set; source {} (included, not effective-copy identification)",
                component
                    .revision
                    .as_ref()
                    .map(|r| r.as_str())
                    .unwrap_or("unknown")
            );
        }
        if let Some(fact) = &report.launch.facts.features.saved_frame_generation_enabled {
            let _ = writeln!(
                out,
                "Saved frame generation: {} (game configuration)",
                match fact.value {
                    Some(true) => "enabled",
                    Some(false) => "disabled",
                    None => "not established",
                }
            );
        }
    }
    if !report.runner.local_protonfixes.is_empty() {
        out.push_str("\nLocal umu-protonfixes workarounds (read-only):\n");
        for fix in report
            .runner
            .local_protonfixes
            .iter()
            .filter(|f| super::protonfixes::is_allowed_source_kind(&f.source_kind) && f.app_id > 0)
            .take(16)
        {
            let summary = super::protonfixes::sanitize_summary(&fix.workarounds);
            let mut parts = Vec::new();
            if !summary.vkd3d_config_tokens.is_empty() {
                parts.push(format!(
                    "VKD3D_CONFIG=[{}]",
                    summary.vkd3d_config_tokens.join(",")
                ));
            }
            if !summary.env_vars.is_empty() {
                let vars = summary
                    .env_vars
                    .iter()
                    .map(|e| format!("{}={}", e.key, e.value))
                    .collect::<Vec<_>>()
                    .join(", ");
                parts.push(format!("env: {vars}"));
            }
            if !summary.protontricks.is_empty() {
                parts.push(format!("protontricks: {}", summary.protontricks.join(", ")));
            }
            if !summary.winedll_overrides.is_empty() {
                parts.push(format!("winedll: {}", summary.winedll_overrides.join(", ")));
            }
            if !summary.flags.is_empty() {
                parts.push(format!("flags: {}", summary.flags.join(", ")));
            }
            if parts.is_empty() {
                parts.push("gamefix script present".into());
            }
            let _ = writeln!(
                out,
                "  {} (AppID {}): {}",
                fix.source_kind,
                fix.app_id,
                parts.join(" | ")
            );
        }
    }
    let steam_app_id = report
        .assessment
        .advice_context
        .as_ref()
        .and_then(|c| c.steam_app_id)
        .filter(|&id| id > 0)
        .or_else(|| {
            (report.integration.launcher == Launcher::Steam)
                .then(|| {
                    report
                        .game
                        .key
                        .strip_prefix("steam-native-")
                        .or_else(|| report.game.key.strip_prefix("steam-flatpak-"))
                        .or_else(|| report.game.key.strip_prefix("steam-snap-"))
                        .and_then(|tail| tail.split_once('-'))
                        .and_then(|(id, _)| id.parse::<u32>().ok())
                        .filter(|&id| id > 0)
                })
                .flatten()
        });
    let safe_title = super::title(&report.game.title);
    let links = gsa_core::links::build_links(steam_app_id, &safe_title);
    let _ = writeln!(
        out,
        "\nWorkspace links:\n  {}: {}\n  {}: {}",
        links.protondb_label, links.protondb_url, links.pcgamingwiki_label, links.pcgamingwiki_url
    );
    if let Some(url) = &links.upstream_protonfixes_url {
        let _ = writeln!(out, "  Upstream umu-protonfixes: {url}");
    }
    let _ = writeln!(
        out,
        "\nSystem: kernel {}; session {}",
        report
            .system
            .kernel
            .as_deref()
            .map(numeric_version)
            .unwrap_or("unknown"),
        report
            .system
            .session
            .as_deref()
            .filter(|s| matches!(*s, "wayland" | "x11"))
            .unwrap_or("unknown")
    );
    for gpu in &report.system.gpus {
        let _ = writeln!(
            out,
            "  GPU: {} PCI {} | driver {} | version {}",
            words(&gpu.vendor),
            gpu.pci_device,
            gpu.driver.as_deref().unwrap_or("unknown"),
            gpu.driver_version.as_deref().unwrap_or("unknown")
        );
    }
    if report.system.gpus.is_empty() {
        out.push_str("  GPUs: unknown\n");
    }
    let _ = writeln!(
        out,
        "Vulkan manifest API declarations: {}",
        list(
            report.system.vulkan_manifest_api_versions.iter().cloned(),
            "unknown"
        )
    );
    for vk in &report.system.vulkan_devices {
        let exts = if vk.extensions.is_empty() {
            "none tracked".to_owned()
        } else {
            vk.extensions
                .iter()
                .map(|e| e.name())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let _ = writeln!(
            out,
            "  Vulkan probe: {} PCI {} | {} {} | API {} | extensions: {}",
            words(&vk.vendor),
            vk.pci_device,
            vk.driver_id.label(),
            vk.driver_version.as_deref().unwrap_or("unknown"),
            vk.api_version,
            exts
        );
    }
    if let Some(caps) = &report.system.host_capabilities {
        let distro = caps.distro.map_or_else(|| "unknown".into(), |d| words(&d));
        let _ = writeln!(
            out,
            "  Host capabilities: distro {distro} | ntsync {} | sched_ext {} | pipewire {} | game-performance {}",
            if caps.ntsync_device {
                "available"
            } else {
                "absent"
            },
            if caps.sched_ext_active {
                "enabled"
            } else {
                "inactive"
            },
            if caps.pipewire_present {
                "present"
            } else {
                "absent"
            },
            if caps.game_performance_installed {
                "installed"
            } else {
                "absent"
            }
        );
    }
    if let Some(launch) = hooks.launch_options.and_then(|f| f(report)) {
        out.push_str("\nSuggested launch options:\n");
        if let Some(cmd) = &launch.steam_command {
            let _ = writeln!(out, "  Steam: {cmd}");
        }
        if let Some(cmd) = &launch.launcher_command
            && launch.steam_command.as_deref() != Some(cmd.as_str())
        {
            let label = launch.launcher_label.as_deref().unwrap_or("Launcher");
            if cmd.contains('\n') {
                let _ = writeln!(out, "  {label}:");
                for line in cmd.lines() {
                    let _ = writeln!(out, "    {line}");
                }
            } else {
                let _ = writeln!(out, "  {label}: {cmd}");
            }
        }
        if let Some(env_block) = &launch.goverlay_env {
            out.push_str("  GOverlay [Env]:\n");
            for line in env_block.lines() {
                let _ = writeln!(out, "    {line}");
            }
        }
        if !launch.changes.is_empty() {
            out.push_str("  Changes:\n");
            for change in &launch.changes {
                let _ = writeln!(out, "    - {change}");
            }
        }
    }
    for key in [
        EnvironmentKey::Vkd3dLowLatency,
        EnvironmentKey::LowLatencyOffset,
    ] {
        if let Some(setup) = super::low_latency::setup(report, key) {
            let _ = writeln!(
                out,
                "\n{} · {}",
                super::environment::name(key),
                setup.summary
            );
            for fact in setup.facts {
                let _ = writeln!(out, "  {fact}");
            }
        }
    }
    out.push_str("\nSettings:\n");
    if native {
        out.push_str("  The current settings catalog targets Windows compatibility. Proton/VKD3D rules and DXVK-NVAPI release advice are outside this launcher-selected native-Linux assessment scope.\n");
    }
    for setting in report.assessment.settings.iter().filter(|_| !native) {
        let key = super::environment::setting_key(setting.setting);
        let unset = setting.configured.value.is_none()
            && super::environment::unset_in_selected_sources(report, key);
        let _ = writeln!(
            out,
            "  {}: {} | origin: {}\n    Assessment: {}; recommendation: {}\n    Rule: {} v{} ({}) | sources: {}",
            words(&setting.setting),
            if super::unresolved_launch_setting(report, setting) {
                "not resolved — check launch options".into()
            } else if unset {
                format!(
                    "{} in collected sources",
                    super::environment::unset_label(report, key)
                )
            } else {
                value(&setting.configured.value)
            },
            if unset {
                "selected configuration read".into()
            } else {
                words(&setting.configured.origin)
            },
            words(&setting.assessment),
            words(&setting.recommendation),
            setting.rule_id,
            setting.rule_version,
            words(&setting.review_status),
            setting.sources.join(", ")
        );
        let _ = writeln!(
            out,
            "    Check: {}\n    Option: {}",
            super::environment::check_label(setting),
            super::environment::name(key)
        );
        if unset {
            let _ = writeln!(out, "    {}", super::environment::unset_detail(report));
        }
        for reason in &setting.reasons {
            let _ = writeln!(out, "    - {}", reason_text(*reason));
        }
        gsa_core::reports::resolution_text(&mut out, setting, "    ");
    }
    for profile in &report.launch.goverlay_profiles {
        let _ = writeln!(
            out,
            "\nGOverlay selected profile: {} — {}",
            profile.scope.label(),
            profile.summary()
        );
        for fact in profile.facts(None) {
            let _ = writeln!(out, "  {fact}");
        }
    }
    out.push_str("\nSetting provenance:\n");
    for (key, source) in &report.launch.setting_sources {
        let _ = writeln!(out, "  {}: {source}", code(key));
    }
    if report.launch.setting_sources.is_empty() {
        out.push_str("  No setting sources collected.\n");
    }
    declarations(
        &mut out,
        "Tool declarations (effectiveness unknown)",
        &report.configuration.tools,
    );
    declarations(
        &mut out,
        "Game config declarations (active profile unknown)",
        &report.configuration.game_declarations,
    );
    let usable = report
        .inspection
        .binaries
        .iter()
        .filter(|b| b.result.evidence.is_some() && b.result.issue.is_none())
        .count();
    if !native {
        let nvapi = &report.configuration.nvapi;
        let _ = writeln!(
            out,
            "\nDXVK-NVAPI (offline reference {}; catalog {}):",
            nvapi.reference_release, nvapi.catalog_version
        );
        if nvapi.copies.is_empty() {
            out.push_str(
                "  No NVAPI candidates inspected; installation and version remain unknown.\n",
            );
        }
        for copy in &nvapi.copies {
            let _ = write!(out, "  {}/<file-{}>: ", words(&copy.area), copy.slot);
            if let Some(matched) = &copy.exact_release_artifact {
                let _ = writeln!(
                    out,
                    "DXVK-NVAPI {} | exact release-artifact hash, size and architecture | source: {}",
                    matched.version, matched.source
                );
            } else {
                out.push_str(
                    "component identity/version unknown; no usable exact release-artifact match\n",
                );
            }
        }
        out.push_str(
            "  Effective copy and runtime use: unknown; recommendation: insufficient basis.\n",
        );
        out.push_str("  DXVK-NVAPI forwards feature calls; its presence does not establish DLSS, Reflex or OMM use.\n");
        if nvapi.declarations.is_empty() {
            out.push_str("  NVAPI environment declarations: unspecified\n");
        }
        for (key, declaration) in &nvapi.declarations {
            let value = match declaration.value {
                super::NvapiValue::Integer(value) => value.to_string(),
                super::NvapiValue::Empty => "empty".into(),
                super::NvapiValue::Nonempty => "nonempty (value omitted)".into(),
                super::NvapiValue::Unknown => "unknown (value omitted)".into(),
            };
            let _ = writeln!(
                out,
                "  {key}: {value} | configured at {} | sources: {}",
                declaration.source,
                declaration.sources.join(", ")
            );
            if key == "DXVK_NVAPI_DRIVER_VERSION" {
                out.push_str("    Reported-driver override only; not installed-driver evidence.\n");
            } else if key == "DISABLE_DXVK_NVAPI_VKREFLEX" {
                out.push_str(
                    "    In the referenced layer, any nonempty value (including 0) disables it.\n",
                );
            }
        }
        out.push_str("  Release context (informational; prerequisite satisfaction unknown):\n");
        for feature in &nvapi.features {
            let _ = writeln!(
                out,
                "    {} | sources: {}",
                feature.description,
                feature.sources.join(", ")
            );
            for requirement in &feature.requirements {
                let _ = writeln!(out, "      - {requirement}");
            }
        }
    }
    if native {
        out.push_str("\nNative game binaries: ELF executables and game entry scripts are not inspected by this build. Selected wrapper declarations are reported above.\n");
    } else {
        let _ = writeln!(
            out,
            "\nStatic binaries: {usable} usable / {} attempted",
            report.inspection.binaries.len()
        );
    }
    for binary in &report.inspection.binaries {
        let _ = write!(
            out,
            "  {}/<file-{}> ({}): ",
            code(&binary.area),
            binary.result.slot,
            binary.role
        );
        if let Some(e) = &binary.result.evidence {
            let version = e
                .fixed_version
                .as_ref()
                .map(|v| {
                    v.file
                        .iter()
                        .map(u16::to_string)
                        .collect::<Vec<_>>()
                        .join(".")
                })
                .unwrap_or_else(|| "unknown".into());
            let _ = writeln!(
                out,
                "{}, {}; file version {}; imports {} / exports {}; references: {}",
                code(&e.format),
                code(&e.architecture),
                version,
                e.import_count,
                e.export_count,
                list(e.imported_libraries.iter().map(code), "none recognized")
            );
        } else if let Some(issue) = binary.result.issue {
            let _ = writeln!(out, "{}", crate::inspection::file_issue_text(issue));
        } else {
            out.push_str("No usable static result.\n");
        }
    }
    coverage(&mut out, &report.evidence.coverage);
    out.push_str("\nSources:\n");
    let unreal_probed = report
        .evidence
        .observations
        .iter()
        .any(|o| o.source.starts_with("unreal."))
        || report
            .evidence
            .coverage
            .iter()
            .any(|g| g.source.starts_with("unreal."));
    for source in report.knowledge.sources.iter().filter(|s| {
        (s.id != "C007" || unreal_probed)
            && (!native
                || matches!(
                    s.id.as_str(),
                    "C001" | "C006" | "C007" | "C008" | "C009" | "C010" | "C011"
                ))
    }) {
        let _ = writeln!(out, "  {}: {} @ {}", source.id, source.url, source.revision);
    }
    out
}
