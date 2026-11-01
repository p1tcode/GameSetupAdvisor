//! Literal launch-chain projection. No shell evaluation, PATH lookup or execution.
use super::{
    adapters::{self, Collector, Configuration},
    io::Host,
    model::*,
};
use crate::{
    launch,
    model::{Diagnostic, SettingValue},
};
use std::path::{Path, PathBuf};

enum Step {
    Environment(Vec<String>),
    Wrapper(Wrapper),
    Goverlay(PathBuf),
    Fgmod(PathBuf),
}
fn parse(text: &str, game_root: &Path) -> Option<Vec<Step>> {
    if text.len() > launch::MAX_INPUT {
        return None;
    }
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    let words = launch::tokens(text)?;
    // Steam appends options without %command% as game arguments. Even text
    // shaped like an assignment is not an environment override in that form.
    if !text.contains("%command%") {
        return Some(Vec::new());
    }
    if words.iter().filter(|(s, _)| s == "%command%").count() != 1 {
        return None;
    }
    let mut at = 0;
    let mut steps = Vec::new();
    let mut assignments_allowed = true;
    while at < words.len() {
        if steps.len() > 64 {
            return None;
        }
        let (word, plain) = &words[at];
        if word == "%command%" {
            if !plain {
                return None;
            }
            // Remaining tokens are literal game arguments, not shell assignments.
            return Some(steps);
        }
        if assignments_allowed && *plain && word.contains('=') {
            let (key, _) = word.split_once('=')?;
            if key.is_empty()
                || key.as_bytes()[0].is_ascii_digit()
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return None;
            }
            steps.push(Step::Environment(vec![word.clone()]));
            at += 1;
            continue;
        }
        let command = match word.as_str() {
            "/usr/bin/env" => "env",
            "/usr/bin/gamemoderun" => "gamemoderun",
            "/usr/bin/mangohud" => "mangohud",
            "/usr/bin/gamescope" => "gamescope",
            "/usr/bin/dlss-swapper" => "dlss-swapper",
            "/usr/bin/game-performance" => "game-performance",
            other => other,
        };
        assignments_allowed = false;
        at += 1;
        match command {
            "env" => {
                steps.push(Step::Wrapper(Wrapper::Env));
                assignments_allowed = true;
                if words.get(at).is_some_and(|(s, _)| s == "--") {
                    at += 1;
                }
            }
            "gamemoderun" => steps.push(Step::Wrapper(Wrapper::Gamemode)),
            "dlss-swapper" => steps.push(Step::Wrapper(Wrapper::DlssSwapper)),
            "game-performance" => steps.push(Step::Wrapper(Wrapper::GamePerformance)),
            "mangohud" => {
                steps.push(Step::Wrapper(Wrapper::Mangohud));
                if words.get(at).is_some_and(|(s, _)| s == "--dlsym") {
                    at += 1;
                }
            }
            "gamescope" => {
                steps.push(Step::Wrapper(Wrapper::Gamescope));
                loop {
                    let (option, _) = words.get(at)?;
                    at += 1;
                    if option == "--" {
                        break;
                    }
                    if [
                        "-f",
                        "-b",
                        "--fullscreen",
                        "--borderless",
                        "--hdr-enabled",
                        "--adaptive-sync",
                    ]
                    .contains(&option.as_str())
                    {
                        continue;
                    }
                    if [
                        "-w",
                        "-h",
                        "-W",
                        "-H",
                        "-r",
                        "--nested-width",
                        "--nested-height",
                        "--output-width",
                        "--output-height",
                        "--nested-refresh",
                    ]
                    .contains(&option.as_str())
                    {
                        let number = words.get(at)?.0.parse::<u32>().ok()?;
                        if number == 0 || number > 65536 {
                            return None;
                        }
                        at += 1;
                    } else {
                        return None;
                    }
                }
            }
            _ => {
                let path = if let Some(relative) = word.strip_prefix("./") {
                    game_root.join(relative)
                } else {
                    PathBuf::from(word)
                };
                if !crate::guard::physical_syntax(&path) {
                    return None;
                }
                steps.push(match path.file_name()?.to_str()? {
                    "bgmod" => Step::Goverlay(path),
                    "fgmod" => Step::Fgmod(path),
                    _ => return None,
                });
                if words.get(at).is_some_and(|(s, _)| s == "--") {
                    at += 1;
                }
            }
        }
        if steps.len() > 64 {
            return None;
        }
    }
    None
}
pub fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    text: &str,
    root: &Path,
    source: &str,
) {
    let Some(steps) = parse(text, root) else {
        config.chain.status = ChainStatus::Unsupported;
        config
            .profile
            .diagnostics
            .insert(Diagnostic::UnsupportedLaunchSyntax);
        gap(
            &mut c.gaps,
            Area::Launcher,
            if text.len() <= launch::MAX_INPUT
                && launch::tokens(text).is_some_and(|words| {
                    words
                        .iter()
                        .filter(|(s, plain)| s == "%command%" && *plain)
                        .count()
                        == 1
                })
            {
                "launch.unsupported_wrapper_or_arguments"
            } else {
                "launch.literal_syntax"
            },
            CollectionIssue::UnsupportedChain,
        );
        return;
    };
    config.chain.status = ChainStatus::Supported;
    for step in steps {
        match step {
            Step::Environment(values) => adapters::env(config, &values, source),
            Step::Wrapper(wrapper) => {
                config.chain.wrappers.push(wrapper);
                if matches!(wrapper, Wrapper::DlssSwapper | Wrapper::GamePerformance) {
                    config
                        .profile
                        .diagnostics
                        .insert(Diagnostic::WrapperEffectsUnverified);
                    gap(
                        &mut c.gaps,
                        Area::Tools,
                        if wrapper == Wrapper::DlssSwapper {
                            "dlss_swapper.command_resolution_and_effects"
                        } else {
                            "game_performance.command_resolution_and_effects"
                        },
                        CollectionIssue::NotCollected,
                    );
                }
            }
            Step::Fgmod(path) => {
                config.chain.wrappers.push(Wrapper::GoverlayFgmod);
                // Literal exports are declarations in a script, not an evaluated
                // environment. Preserve this distinction even when parsing succeeds.
                config
                    .profile
                    .diagnostics
                    .insert(Diagnostic::WrapperEffectsUnverified);
                if let Err(issue) = super::fgmod::collect(c, config, &path) {
                    gap(&mut c.gaps, Area::Tools, "goverlay.fgmod.script", issue);
                }
                gap(
                    &mut c.gaps,
                    Area::Tools,
                    "goverlay.fgmod.control_flow_and_runtime_effects",
                    CollectionIssue::NotCollected,
                );
            }
            Step::Goverlay(path) => {
                config.chain.wrappers.push(Wrapper::Goverlay);
                if let Err(issue) = goverlay(c, config, &path) {
                    config.chain.status = ChainStatus::Unsupported;
                    gap(&mut c.gaps, Area::Tools, "goverlay.selected_config", issue);
                    config
                        .profile
                        .diagnostics
                        .insert(Diagnostic::UnsupportedLaunchSyntax);
                }
            }
        }
    }
    for (wrapper, name) in [
        (Wrapper::Gamemode, "gamemode.launcher_requested"),
        (Wrapper::Mangohud, "mangohud.launcher_requested"),
        (Wrapper::Gamescope, "gamescope.launcher_requested"),
        (Wrapper::GoverlayFgmod, "goverlay.fgmod.launcher_requested"),
        (Wrapper::DlssSwapper, "dlss_swapper.launcher_requested"),
        (
            Wrapper::GamePerformance,
            "game_performance.launcher_requested",
        ),
    ] {
        if config.chain.wrappers.contains(&wrapper) {
            config
                .tools
                .insert(name.into(), SettingValue::Boolean(true));
        }
    }
}
fn goverlay<H: Host>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    executable: &Path,
) -> Result<(), CollectionIssue> {
    let directory = executable.parent().ok_or(CollectionIssue::UnsafePath)?;
    let directory = if directory
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("bgmod"))
    {
        directory
            .parent()
            .ok_or(CollectionIssue::UnsafePath)?
            .join("gameconfig/global")
    } else {
        directory.to_owned()
    };
    let directory = c.host.resolve_root(&directory)?;
    let bytes = c.bytes(
        &directory.join("bgmod.conf"),
        Area::Tools,
        "goverlay.selected_config",
    )?;
    let values = super::tools::ini(&bytes)?;
    let mut seen = std::collections::BTreeSet::new();
    for ((section, key), value) in &values {
        if !seen.insert((section.to_ascii_lowercase(), key.to_ascii_lowercase())) {
            return Err(CollectionIssue::Ambiguous);
        }
        if section.eq_ignore_ascii_case("Config")
            && key.to_ascii_uppercase().starts_with("GOVERLAY_")
            && value != "0"
            && value != "1"
        {
            return Err(CollectionIssue::UnsupportedFormat);
        }
    }
    let mut tweaks = false;
    for ((section, key), value) in &values {
        let key = key.to_ascii_uppercase();
        if section.eq_ignore_ascii_case("Config")
            && [
                "GOVERLAY_TWEAKS",
                "GOVERLAY_MANGOHUD",
                "GOVERLAY_OPTISCALER",
                "GOVERLAY_RESHADE",
                "GOVERLAY_LOSSLESS",
            ]
            .contains(&key.as_str())
        {
            config.tools.insert(
                format!("goverlay.{key}"),
                SettingValue::Boolean(value == "1"),
            );
            if key == "GOVERLAY_TWEAKS" {
                tweaks = value == "1";
            }
        }
    }
    let assignments: Vec<_> = values
        .iter()
        .filter(|((section, key), _)| {
            section.eq_ignore_ascii_case("Env")
                && (tweaks || key == "MANGOHUD_CONFIGFILE" || key == "DXIL_SPIRV_CONFIG")
        })
        // bgmod also stores wrapper controls in [Env]. Project only our literal
        // environment allowlist; unrelated controls are not shell assignments.
        .filter(|((_, key), _)| {
            matches!(
                key.as_str(),
                "PROTON_USE_WINED3D"
                    | "PROTON_VKD3D_LOWLATENCY"
                    | "VKD3D_LOW_LATENCY_OFFSET"
                    | "STEAM_COMPAT_CONFIG"
                    | "MANGOHUD_CONFIGFILE"
                    | "DXVK_CONFIG_FILE"
                    | "WINEPREFIX"
                    | "PROTONPATH"
            ) || super::nvapi::is_key(key)
                || crate::advice::is_key(key)
        })
        .map(|((_, key), value)| format!("{key}={value}"))
        .collect();
    adapters::env(config, &assignments, "goverlay.selected_config");
    config
        .tool_paths
        .insert("GSA_BGMOD_CONFIG".into(), directory.join("bgmod.conf"));
    gap(
        &mut c.gaps,
        Area::Tools,
        "goverlay.wrapper_build_and_runtime_rewrites",
        CollectionIssue::UnknownVersion,
    );
    Ok(())
}
