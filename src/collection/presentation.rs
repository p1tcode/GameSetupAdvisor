//! Human-readable automatic reports; the JSON vocabulary remains stable.
use super::model::*;
use crate::{
    model::*,
    reports::{code, reason_text},
};
use std::{collections::BTreeMap, fmt::Write};

fn words(value: &impl serde::Serialize) -> String {
    code(value).replace('_', " ")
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
        _ => crate::reports::value(value),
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
    if values.is_empty() {
        out.push_str("  No declarations collected.\n");
    }
    for (key, val) in values {
        let _ = writeln!(out, "  {key}: {}", value(&Some(val.clone())));
    }
}
pub fn text(report: &AutomaticReport) -> String {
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
    out.push_str("\nBasis: guarded automatic collection; private paths hidden.\nIncluded files and configured declarations do not establish runtime use.\nUnspecified = no value collected; unknown = a value or fact could not be established. Neither implies a default.\n");
    if let Some(advice) = &report.advice {
        out.push_str(&crate::advice::text(advice));
    }
    if report
        .settings
        .iter()
        .any(|s| s.recommendation != crate::model::Recommendation::InsufficientBasis)
    {
        out.push_str("\nRecommendations for the saved setup:\n");
        for setting in &report.settings {
            crate::reports::action_text(&mut out, setting, "  ");
        }
    }
    let _ = writeln!(
        out,
        "\nLaunch-chain syntax: {}\nWrappers (outer to inner): {}",
        words(&report.launch_chain.status),
        list(
            report.launch_chain.wrappers.iter().map(words),
            "none identified"
        )
    );
    if let Some(execution) = &report.execution {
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
        if native && report.launch_chain.status != ChainStatus::Supported {
            out.push_str("Assessment scope follows the launcher's Linux declaration; the unresolved launch chain may change actual behavior.\n");
        }
    } else {
        out.push_str("Launcher-selected platform: not recorded in this capture\n");
    }
    if report
        .launch_chain
        .wrappers
        .contains(&Wrapper::GoverlayFgmod)
    {
        out.push_str("Goverlay fgmod: selected script exports are collected as declarations; shell effects are not evaluated.\n");
    }
    if report.launch_chain.wrappers.contains(&Wrapper::DlssSwapper) {
        out.push_str("dlss-swapper: requested by launch options. The referenced CachyOS helper sets Proton NGX / DXVK-NVAPI DLSS overrides.\n");
    }
    if report
        .launch_chain
        .wrappers
        .contains(&Wrapper::GamePerformance)
    {
        out.push_str("game-performance: requested by launch options. The referenced CachyOS helper requests a performance power profile while the command runs.\n");
    }
    if report
        .launch_chain
        .wrappers
        .iter()
        .any(|w| matches!(w, Wrapper::DlssSwapper | Wrapper::GamePerformance))
    {
        out.push_str("Helper names identify launcher requests, not resolved executables or successful runtime effects (C013).\n");
    }
    let saved = |key: &str| match report.game_declarations.get(key) {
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
    if let Some(selection) = &report.runner_selection {
        let already_shown = report.execution.as_ref().is_some_and(|execution| {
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
                selection.name,
                selection.source,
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
            words(&report.facts.runner.family),
            String::from(report.facts.runner.version.clone())
        );
        if let Some(script) = &report.facts.runner_script {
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
        if let Some(component) = &report.facts.bundled_low_latency {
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
        if let Some(fact) = &report.facts.features.saved_frame_generation_enabled {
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
    let _ = writeln!(
        out,
        "\nSystem: kernel {}; session {}",
        report.system.kernel.as_deref().unwrap_or("unknown"),
        report.system.session.as_deref().unwrap_or("unknown")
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
    out.push_str("\nSettings:\n");
    if native {
        out.push_str("  The current settings catalog targets Windows compatibility. Proton/VKD3D rules and DXVK-NVAPI release advice are outside this launcher-selected native-Linux assessment scope.\n");
    }
    for setting in report.settings.iter().filter(|_| !native) {
        let _ = writeln!(
            out,
            "  {}: {} | origin: {}\n    Assessment: {}; recommendation: {}\n    Rule: {} v{} ({}) | sources: {}",
            words(&setting.setting),
            value(&setting.configured.value),
            words(&setting.configured.origin),
            words(&setting.assessment),
            words(&setting.recommendation),
            setting.rule_id,
            setting.rule_version,
            words(&setting.review_status),
            setting.sources.join(", ")
        );
        for reason in &setting.reasons {
            let _ = writeln!(out, "    - {}", reason_text(*reason));
        }
        crate::reports::resolution_text(&mut out, setting, "    ");
    }
    out.push_str("\nSetting provenance:\n");
    for (key, source) in &report.setting_sources {
        let _ = writeln!(out, "  {}: {source}", code(key));
    }
    if report.setting_sources.is_empty() {
        out.push_str("  No setting sources collected.\n");
    }
    declarations(
        &mut out,
        "Tool declarations (effectiveness unknown)",
        &report.configured_tools,
    );
    declarations(
        &mut out,
        "Game config declarations (active profile unknown)",
        &report.game_declarations,
    );
    let usable = report
        .binaries
        .iter()
        .filter(|b| b.result.evidence.is_some() && b.result.issue.is_none())
        .count();
    if !native {
        let nvapi = &report.nvapi;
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
            report.binaries.len()
        );
    }
    for binary in &report.binaries {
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
    coverage(&mut out, &report.coverage);
    out.push_str("\nSources:\n");
    let unreal_probed = report
        .observations
        .iter()
        .any(|o| o.source.starts_with("unreal."))
        || report
            .coverage
            .iter()
            .any(|g| g.source.starts_with("unreal."));
    for source in report.sources.iter().filter(|s| {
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
