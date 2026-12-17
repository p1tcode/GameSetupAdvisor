//! Source-scoped setup decisions and comparable cases. Pure evaluation of a capture.
mod catalog;
pub mod cyberpunk;
pub mod defaults;
mod dsl;
#[cfg(test)]
mod dsl_tests;
mod facts;
pub mod game_api;
pub mod graphics;
pub mod proactive;
mod resolution;
pub mod steam_wrappers;
pub use graphics::key_for_rule as graphics_key;
pub use gsa_core::advice_model::{
    Action, Comparison, Context, Declaration, Finding, Match, Operation, RelatedCase, Report,
    Review, Source, Status, Value, advice_text as text, is_advice_key as is_key,
    parse_advice_declaration as parse,
};

#[doc(hidden)]
pub use catalog::{Catalog, Evaluator, Rule};
use gsa_collect::{
    collection::{AutomaticReport, LaunchPlatform},
    guard::GuardState,
};
use gsa_core::model::{ComponentFamily, EvidenceStrength, GpuVendor, SettingValue};

const RUNNER: &str = "26827b131c93a1ef9e29f27e0260f1051fccbff5";

fn scoped_runner(r: &AutomaticReport) -> bool {
    r.launch.facts.runner_script.as_ref().is_some_and(|s| {
        s.family == ComponentFamily::CachyosProton
            && s.revision.as_ref().is_some_and(|v| v.as_str() == RUNNER)
    })
}
fn saved(r: &AutomaticReport, key: &str) -> Option<i32> {
    match r
        .configuration
        .game_declarations
        .get(&format!("cs2.saved.{key}"))
    {
        Some(SettingValue::Integer(n)) => Some(*n),
        _ => None,
    }
}
fn rank(s: EvidenceStrength) -> u8 {
    match s {
        EvidenceStrength::A => 0,
        EvidenceStrength::B => 1,
        EvidenceStrength::C => 2,
        EvidenceStrength::D => 3,
    }
}
fn action(
    operation: Operation,
    target: &str,
    value: Option<Value>,
    instruction: &str,
    conditions: &[&str],
    rollback: Option<&str>,
) -> Action {
    Action {
        operation,
        target: target.into(),
        value,
        instruction: instruction.into(),
        conditions: conditions.iter().map(|s| (*s).into()).collect(),
        rollback: rollback.map(str::to_owned),
    }
}
fn is_shared_origin(origin: Option<gsa_collect::collection::pacing::Origin>) -> bool {
    use gsa_collect::collection::pacing::Origin;
    matches!(
        origin,
        Some(
            Origin::GsaGlobal
                | Origin::LutrisSystem
                | Origin::LutrisRunner
                | Origin::HeroicGlobal
                | Origin::FaugusEnvironment
        )
    )
}

#[doc(hidden)]
pub fn native_keys(r: &AutomaticReport, context: &Context) -> Vec<String> {
    let mut keys: Vec<String> = gsa_launch::env_registry::windows_only_keys()
        .filter(|k| {
            let k_str = *k;
            let in_fgmod = r
                .configuration
                .tools
                .contains_key(&format!("goverlay.fgmod.export.{k_str}"));
            let in_per_game_graphics = r.configuration.graphics.iter().any(|d| {
                d.key.name() == k_str
                    && !matches!(
                        d.selection,
                        gsa_collect::collection::pacing::Selection::Disabled
                            | gsa_collect::collection::pacing::Selection::Bypassed
                    )
                    && !is_shared_origin(d.origin)
            });
            let in_per_game_proton = r.configuration.proton.iter().any(|d| {
                d.key.name() == k_str
                    && !matches!(
                        d.selection,
                        gsa_collect::collection::pacing::Selection::Disabled
                            | gsa_collect::collection::pacing::Selection::Bypassed
                    )
                    && !is_shared_origin(d.origin)
            });
            let in_per_game_context = context.environment.get(k_str).is_some_and(|d| {
                !matches!(
                    d.source.as_str(),
                    "gsa.global"
                        | "lutris.system"
                        | "lutris.runner"
                        | "heroic.global"
                        | "faugus.global"
                        | "faugus.environment"
                )
            });
            in_fgmod || in_per_game_graphics || in_per_game_proton || in_per_game_context
        })
        .map(str::to_owned)
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

pub(crate) fn finding_base(
    rule: &Rule,
    _r: &AutomaticReport,
    _context: &Context,
    catalog: &Catalog,
) -> Finding {
    let evidence_strength = catalog
        .sources
        .iter()
        .filter(|s| rule.sources.contains(&s.id))
        .map(|s| s.strength)
        .max_by_key(|s| rank(*s))
        .unwrap_or(EvidenceStrength::A);
    Finding {
        rule_id: rule.id.clone(),
        rule_version: rule.version,
        title: rule.title.clone(),
        status: Status::Draft,
        review: rule.review.clone(),
        evidence_strength,
        basis: vec![],
        rationale: rule.rationale.clone(),
        limitations: rule.limitations.clone(),
        missing: vec![],
        sources: rule.sources.clone(),
        related_cases: vec![],
        action: None,
        proposed_action: None,
    }
}

fn evaluate_many(
    r: &AutomaticReport,
    context: &Context,
    rule: &Rule,
    facts: &facts::FactView<'_>,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    if rule.evaluator == Evaluator::Dsl && rule.custom_evaluator.is_none() {
        return dsl::evaluate_dsl_rule(rule, facts, catalog)
            .into_iter()
            .collect();
    }
    if rule.evaluator == Evaluator::Proactive {
        return proactive::evaluate_many(&rule.id, r, context, rule, facts, catalog);
    }
    evaluate(r, context, rule, facts, catalog)
        .into_iter()
        .collect()
}

fn evaluate(
    r: &AutomaticReport,
    context: &Context,
    rule: &Rule,
    facts: &facts::FactView<'_>,
    catalog: &Catalog,
) -> Option<(Finding, Option<Action>)> {
    let app = context.steam_app_id;
    let native = r.native_scope();
    let windows = r
        .runner
        .execution
        .as_ref()
        .is_some_and(|e| e.platform == LaunchPlatform::Windows);
    let mut f = finding_base(rule, r, context, catalog);
    let proposed = match rule.evaluator {
        Evaluator::Dsl | Evaluator::Proactive => return None,
        Evaluator::SteamWrapper => {
            Some(steam_wrappers::Edit::from_capture(r, &rule.id)?.action(&mut f))
        }
        Evaluator::CyberpunkFrameGeneration => Some(cyberpunk::evaluate(r, facts, &mut f)?),
        Evaluator::ProtonDefault => {
            let check = defaults::Check::from_rule(&rule.id)?;
            Some(check.evaluate(r, context, &mut f)?)
        }
        Evaluator::Cs2Latency => {
            if app != Some(730) || !native {
                return None;
            }
            // Do not emit a permanent NeedsEvidence card on AMD/Intel-only hosts where
            // NVIDIA Reflex Low Latency cannot apply.
            if !r.system.gpus.is_empty()
                && !r.system.gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia)
            {
                return None;
            }
            let mode = saved(r, "setting.r_low_latency");
            let device = saved(r, "deviceid");
            let nvidia = saved(r, "vendorid") == Some(0x10de)
                && device.is_some_and(|id| {
                    r.system.gpus.iter().any(|g| {
                        g.vendor == GpuVendor::Nvidia && g.pci_device == format!("{id:04x}")
                    })
                });
            if !nvidia {
                f.missing
                    .push("Saved NVIDIA device selection matching an installed device.".into());
            }
            if !matches!(mode, Some(0..=2)) {
                f.missing
                    .push("Supported CS2 saved low-latency mode (video format 16).".into());
            }
            match mode {
                Some(mode @ 0..=2) if f.missing.is_empty() => {
                    f.basis.push(format!("Native Linux CS2; saved r_low_latency={mode}; saved NVIDIA device matches installed PCI device."));
                    let instruction = match mode {
                        0 => {
                            "Set Low Latency = Enabled (1) in CS2's Advanced Video menu as the responsiveness baseline, if the conditions below match."
                        }
                        1 => {
                            "Keep Low Latency = Enabled (1) as the baseline. Consider Boost only if lowest latency matters more than power and maximum FPS."
                        }
                        _ => {
                            "Your saved mode is Enabled + Boost (2). For the balanced baseline, set Enabled (1); keep Boost if you deliberately prioritize lowest latency over power and maximum FPS."
                        }
                    };
                    Some(action(
                        if mode == 1 {
                            Operation::Keep
                        } else {
                            Operation::Set
                        },
                        "cs2.r_low_latency",
                        Some(Value::Integer(1)),
                        instruction,
                        &[
                            "Use this only if the native Linux game's menu exposes Low Latency for the intended NVIDIA GPU.",
                            "Check the setting in-game; a saved file alone does not establish that the driver honors it.",
                        ],
                        Some("Restore the previous in-game Low Latency mode to undo the change."),
                    ))
                }
                _ => None,
            }
        }
        Evaluator::NativeProtonDeclarations => {
            if !native {
                return None;
            }
            let keys = native_keys(r, context);
            if keys.is_empty() {
                return None;
            }
            let location = facts
                .edit_location()
                .unwrap_or("this game's per-game launch options");
            for key in &keys {
                if let Some(d) = context.environment.get(key) {
                    f.basis
                        .push(format!("{key}: launcher declaration from {}.", d.source));
                } else {
                    f.basis.push(format!(
                        "{key}: Windows/Proton declaration found on a native Linux title."
                    ));
                }
                if r.configuration
                    .tools
                    .contains_key(&format!("goverlay.fgmod.export.{key}"))
                {
                    f.basis.push(format!(
                        "{key}: declaration in selected Goverlay fgmod script."
                    ));
                }
            }
            let list = keys.join(", ");
            Some(action(
                Operation::RemoveDeclaration,
                "cs2.per_game_proton_declarations",
                Some(Value::Tokens(keys)),
                &format!(
                    "Remove Windows and Proton-only variables ({list}) from {location}. Native Linux games do not run under Proton."
                ),
                &[
                    "Only edit this game's own launch profile—leave shared global scripts intact if Windows games also use them.",
                ],
                Some(
                    "Restore the removed variables if you switch this game to run the Windows build via Proton.",
                ),
            ))
        }
        Evaluator::LegacyNvapi => {
            if !windows {
                return None;
            }
            let launcher = context
                .environment
                .get("PROTON_ENABLE_NVAPI")
                .filter(|d| !matches!(d.value, Value::Integer(0)));
            let script = r
                .configuration
                .tools
                .get("goverlay.fgmod.export.PROTON_ENABLE_NVAPI");
            if launcher.is_none() && script.is_none() {
                return None;
            }
            if !scoped_runner(r) {
                let is_cachyos = facts.is_cachyos_runner
                    || r.launch
                        .facts
                        .runner_script
                        .as_ref()
                        .is_some_and(|s| s.family == ComponentFamily::CachyosProton);
                if is_cachyos {
                    f.missing
                        .push("Exact supported CachyOS runner entry-script identity.".into());
                }
                None
            } else {
                f.basis.push("Exact CachyOS entry-script match; legacy PROTON_ENABLE_NVAPI declaration collected.".into());
                Some(action(
                    Operation::RemoveDeclaration,
                    "PROTON_ENABLE_NVAPI",
                    None,
                    "Stop relying on PROTON_ENABLE_NVAPI to enable NVAPI in this runner. Remove it from this game's profile if it only targets Proton; leave the runner's supported NVAPI policy in charge.",
                    &[
                        "Confirm that an external wrapper does not independently consume this legacy variable.",
                    ],
                    Some(
                        "Restore the declaration if your wrapper requires it; it still does not control NVAPI in the identified Proton entry script.",
                    ),
                ))
            }
        }
        Evaluator::Sm2UploadTrial => {
            if !windows
                || (app != Some(2183900)
                    && !gsa_collect::collection::tools::match_report_game(r)
                        .is_some_and(|g| g.id == "space_marine_2"))
            {
                return None;
            }
            f.related_cases = catalog
                .cases
                .iter()
                .filter(|c| c.steam_app_id == 2183900)
                .map(|c| compare_case(c, r))
                .collect();
            f.basis
                .push("Steam identifies Space Marine 2; Windows compatibility selected.".into());
            if let Some(d) = context.environment.get("VKD3D_CONFIG") {
                f.basis.push(format!(
                    "VKD3D_CONFIG declaration collected from {}.",
                    d.source
                ));
            }
            f.missing.push("A documented issue and remedy applicable to the collected game, runner and driver versions. The older reports alone do not establish this.".into());
            // Keep the historical case comparisons, but do not turn uncertainty
            // into a user benchmark or an automatically proposed token change.
            None
        }
        Evaluator::MesaShaderCache | Evaluator::MesaSoftwareRendering => {
            let key = if matches!(rule.evaluator, Evaluator::MesaShaderCache) {
                gsa_collect::collection::graphics_config::Key::MesaCache
            } else {
                gsa_collect::collection::graphics_config::Key::Software
            };
            let setting = facts.graphics_setting(key)?;
            // An absent or already-false override is not a new recommendation.
            if setting.value.as_deref() != Some("true") || setting.disabled {
                return None;
            }
            graphics::restore(r, setting, &mut f)
        }
        Evaluator::Vkd3dShaderCache => {
            let setting =
                facts.graphics_setting(gsa_collect::collection::graphics_config::Key::Vkd3dCache);
            Some(graphics::vkd3d_cache(r, setting, context, &mut f)?)
        }
        Evaluator::Vkd3dDescriptorHeap => {
            let setting =
                facts.graphics_setting(gsa_collect::collection::graphics_config::Key::Vkd3dConfig);
            let result = graphics::vkd3d_descriptor_heap(r, facts, setting, context, &mut f);
            if result.is_none() && f.missing.is_empty() {
                return None;
            }
            result
        }
        Evaluator::Sm2FrameGenerationPacing => {
            if app != Some(2183900) || !windows {
                return None;
            }
            Some(graphics::sm2_frame_generation_pacing(r, &mut f)?)
        }
        Evaluator::BodycamDlssFrameGeneration => {
            if !windows
                || (app != Some(2406770)
                    && !gsa_collect::collection::tools::match_report_game(r)
                        .is_some_and(|g| g.id == "bodycam"))
                || (!r.system.gpus.is_empty() && !facts.has_nvidia_proprietary)
            {
                return None;
            }
            if r.configuration
                .game_declarations
                .get("bodycam.saved.allow_dlssg_swapchain")
                != Some(&SettingValue::Boolean(true))
            {
                return None;
            }
            f.basis.push(
                "Bodycam's saved Engine.ini sets AllowDLSSGSwapchain=1 under [SystemSettings], indicating NVIDIA DLSS Frame Generation is enabled."
                    .into(),
            );
            let mut crash_notes = Vec::new();
            if let Some(crash) = r
                .inspection
                .d3d12_crash_evidence
                .as_ref()
                .filter(|c| c.d3d12core_crash_count > 0)
            {
                crash_notes.push(format!(
                    "{} Unreal Engine d3d12core crash dump(s)",
                    crash.d3d12core_crash_count
                ));
            }
            if r.configuration
                .game_declarations
                .get("bodycam.saved.rhi_thread_crashes")
                == Some(&SettingValue::Boolean(true))
            {
                crash_notes.push("UE5 RHIThread access-violation crash dump(s)".into());
            }
            if !crash_notes.is_empty() {
                f.basis.push(format!(
                    "Observed {} in Bodycam's prefix crash folder, consistent with Bodycam's Streamline DLSS Frame Generation crash under Proton/VKD3D-Proton.",
                    crash_notes.join(" and ")
                ));
            }
            Some(action(
                Operation::Set,
                "AllowDLSSGSwapchain",
                Some(Value::Boolean(false)),
                "In Bodycam's Graphics settings, turn Frame Generation Off (you can keep regular NVIDIA DLSS / DLAA enabled). If the game crashes before reaching the menu, remove AllowDLSSGSwapchain=1 from [SystemSettings] in AppData/Local/Bodycam/Saved/Config/Windows/Engine.ini inside this game's Proton prefix.",
                &[
                    "Only affects Bodycam's NVIDIA DLSS Frame Generation (Streamline sl.dlss_g); regular DLSS upscaling and DLAA remain available.",
                    "Keep Frame Generation enabled only if a newer Bodycam, Streamline, or VKD3D-Proton update runs stably on your setup.",
                ],
                Some(
                    "Re-enable NVIDIA DLSS Frame Generation in Bodycam's Graphics settings to undo this change.",
                ),
            ))
        }
        Evaluator::Wined3dLowLatency => Some(graphics::wined3d_low_latency(r, &mut f)?),
        Evaluator::VulkanDriverFilter => {
            let setting = facts
                .graphics_setting(gsa_collect::collection::graphics_config::Key::VulkanDisable)?;
            Some(graphics::vulkan_driver_filter(r, setting, &mut f)?)
        }
        Evaluator::StaleDriPrime | Evaluator::StaleMesaDevice => {
            let key = if matches!(rule.evaluator, Evaluator::StaleDriPrime) {
                gsa_collect::collection::graphics_config::Key::DriPrime
            } else {
                gsa_collect::collection::graphics_config::Key::MesaDevice
            };
            let setting = facts.graphics_setting(key)?;
            Some(graphics::stale_selector(r, facts, setting, &mut f)?)
        }
        Evaluator::CpuPriorityOverlap => {
            use gsa_collect::collection::controllers;
            if !controllers::gamemode::removable_request(r) {
                return None;
            }
            let (renice, values) = controllers::priority_comparison(r)?;
            if values.iter().all(|n| i16::from(*n) == -i16::from(renice)) {
                return None;
            }
            f.basis.push(format!("Steam launch options request gamemoderun; saved GameMode renice={renice} requests nice=-{renice}. Exact rule-name matches against installed game files request nice={}. ananicy-cpp's process name was observed and saved rule/niceness gates are enabled.", values.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")));
            Some(action(
                Operation::RemoveDeclaration,
                "gamemoderun",
                None,
                "If ananicy-cpp is your intended priority manager for this game, remove the gamemoderun wrapper from this game's Steam Properties → Launch Options. Keep %command% and all other options. Do not disable ananicy-cpp system-wide.",
                &[
                    "The matching installed-file rule belongs to a process the game uses, and the daemon uses the collected /etc/ananicy.d rules with niceness and rule loading enabled.",
                    "GameMode's collected renice setting applies; no daemon working-directory or environment override changes it. A saved mismatch does not prove active contention.",
                    "Keep GameMode if its other CPU/GPU, I/O, screensaver or custom-hook behavior is required. Removing its wrapper gives up all changes made through that request; choose the controller deliberately.",
                    "Keep the wrapper if GAMEMODERUNEXEC supplies needed GPU offload or another required wrapper. That environment override is not collected here.",
                    "A game can request GameMode internally. Removing the launch wrapper only removes this explicit request and does not guarantee that every client is disabled.",
                ],
                Some(
                    "Save the original Steam launch options before editing. Restore gamemoderun in its original position to undo the change.",
                ),
            ))
        }
        Evaluator::CpuPowerOverlap | Evaluator::FalcondOverlap => {
            use gsa_collect::collection::controllers;
            if !controllers::gamemode::removable_request(r) {
                return None;
            }
            let falcond = matches!(rule.evaluator, Evaluator::FalcondOverlap);
            if falcond {
                let config = controllers::falcond::overlap(r)?;
                f.basis.push(format!("Steam launch options request gamemoderun. A falcond process name was observed; enable_performance_mode=true and {} installed-file profile match(es) explicitly request performance_mode=true. The profile and game-file inventories completed.",config.matches.len()));
                f.basis.extend(controllers::falcond::facts(r));
            } else {
                controllers::power::overlap(r)?;
                f.basis.push("Steam launch options request gamemoderun; the collected configuration explicitly sets desiredgov=performance. game-performance is also requested, its standard-path script matches the reviewed source, and a power-profiles-daemon process name was observed. Every collected CPU policy uses intel_pstate with an EPP interface.".into());
                f.basis.extend(controllers::power::facts(r));
            }
            let mut conditions = vec![
                "The observed daemon is the intended controller and uses the reviewed behavior and collected configuration; installed version, reload state, custom builds and overrides remain unverified.",
                "Keep GameMode if its other CPU/GPU, I/O, screensaver or custom-hook behavior is required. Removing gamemoderun gives up all behavior requested through that wrapper.",
                "Keep the wrapper if GAMEMODERUNEXEC supplies required GPU offload or another wrapper. Game-internal GameMode clients remain separate from this explicit launch request.",
            ];
            if falcond {
                conditions.push("A matching installed-file profile belongs to a process this game actually uses. The daemon uses the collected standard paths and selected mode; generic Proton fallback and idle daemon presence alone are excluded.");
            } else {
                conditions.push("game-performance resolves to the collected script and uses powerprofilesctl with power-profiles-daemon's Intel power-profile driver (performance profile).");
                conditions.push("GameMode's desiredgov=performance applies cleanly without conflicting power-profile rules.");
            }
            Some(action(
                Operation::RemoveDeclaration,
                "gamemoderun",
                None,
                if falcond {
                    "If falcond is intended to manage this game, remove gamemoderun from this game's Steam Properties → Launch Options. Keep %command% and all other options. Leave shared services and falcond profiles unchanged."
                } else {
                    "If game-performance and your power-profile service are intended to manage this game's CPU power policy, remove gamemoderun from this game's Steam Properties → Launch Options. Keep game-performance (or its enabled GOverlay control), %command% and all other options."
                },
                &conditions,
                Some(
                    "Save the original Steam launch options before editing. Restore gamemoderun in its original position to undo the change.",
                ),
            ))
        }
    };
    let proposed = proposed.map(|mut proposed| {
        if matches!(rule.evaluator, Evaluator::CpuPriorityOverlap | Evaluator::CpuPowerOverlap | Evaluator::FalcondOverlap) {
            use gsa_collect::collection::controllers::gamemode;
            if gamemode::per_game_switch_on(r) {
                f.basis.push("The selected per-game GOverlay profile also saves gamemode=1. This checkbox and the Steam gamemoderun entry describe the same request, not two CPU controllers.".into());
                f.basis.push(gamemode::SOURCE.into());
                proposed.instruction.push_str(" In that game's GOverlay profile, turn off GameMode (#gamemode; saved as gamemode=0) and save. Compare its generated command with Steam Launch Options so gamemoderun is removed there too, preserving %command% and unrelated options. Changing the checkbox alone does not edit an already saved Steam command.");
                proposed.conditions.push("The selected per-game profile is the one you edit, and installed GOverlay follows the reviewed command-generation behavior. Keep the Tweaks gate and unrelated controls unchanged; turning Tweaks off does not remove gamemoderun from Steam.".into());
                proposed.rollback = Some("Before editing, save the original Steam launch options and GOverlay GameMode checkbox state. To undo, restore gamemode=1 through that per-game checkbox and restore the original Steam launch options, including gamemoderun in its original position.".into());
            } else if !r.launch.goverlay_profiles.is_empty() {
                proposed.conditions.push("If GOverlay generates a new launch command later, check whether it adds gamemoderun again. Leave shared/global GOverlay profiles unchanged when editing this one game's Steam request.".into());
            }
        }
        proposed
    });
    Some((f, proposed))
}

fn compare_case(c: &catalog::Case, r: &AutomaticReport) -> RelatedCase {
    let row =
        |dimension: &str, reported: String, collected: Option<String>, comparison| Comparison {
            dimension: dimension.into(),
            reported,
            collected,
            comparison,
        };
    let runner = String::from(r.launch.facts.runner.version.clone());
    let different_family = r.launch.facts.runner.family != ComponentFamily::Unknown
        && r.launch.facts.runner.family != c.runner_family;
    let devices: Vec<_> = r
        .system
        .gpus
        .iter()
        .filter(|g| g.vendor == c.gpu_vendor)
        .collect();
    let driver = if let [device] = devices.as_slice() {
        device.driver_version.clone()
    } else {
        None
    };
    let driver_match = match &driver {
        Some(v) if v == &c.driver => Match::Matches,
        Some(_) if c.driver.bytes().all(|b| b.is_ascii_digit() || b == b'.') => Match::Differs,
        _ => Match::Unknown,
    };
    RelatedCase {
        id: c.id.clone(),
        source: c.source.clone(),
        outcome: c.outcome.clone(),
        comparisons: vec![
            row(
                "steam_app_id",
                c.steam_app_id.to_string(),
                Some(c.steam_app_id.to_string()),
                Match::Matches,
            ),
            row(
                "game_version",
                c.game_version.clone(),
                r.game
                    .build
                    .as_ref()
                    .map(|b| format!("Steam build {b}; patch mapping unavailable")),
                Match::Unknown,
            ),
            row(
                "runner",
                c.runner.clone(),
                Some(runner),
                if different_family {
                    Match::Differs
                } else {
                    Match::Unknown
                },
            ),
            row(
                "gpu",
                c.gpu.clone(),
                Some(
                    r.system
                        .gpus
                        .iter()
                        .map(|g| format!("{:?} PCI {} (installed)", g.vendor, g.pci_device))
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                Match::Unknown,
            ),
            row(
                "installed_driver_for_reported_vendor",
                c.driver.clone(),
                driver,
                driver_match,
            ),
            row(
                "bottleneck_or_symptom",
                c.bottleneck.clone(),
                None,
                Match::Unknown,
            ),
        ],
    }
}

#[doc(hidden)]
pub fn assess_with(r: &AutomaticReport, catalog: &Catalog, preview: bool) -> Report {
    let mut findings = Vec::new();
    if let Some(context) = &r.assessment.advice_context {
        let facts = facts::FactView::build(r, context);
        for rule in &catalog.rules {
            if !rule.supports_launcher(r.integration.launcher) {
                continue;
            }
            for (mut f, candidate) in evaluate_many(r, context, rule, &facts, catalog) {
                if r.guard.state != GuardState::Completed {
                    f.status = Status::CollectionIncomplete;
                    f.missing.push("Completed collection guard.".into());
                } else if !f.missing.is_empty() {
                    f.status = Status::NeedsEvidence;
                } else if rule.review.is_none() {
                    if preview {
                        f.proposed_action = candidate;
                    }
                } else if let Some(action) = candidate {
                    f.status = if action.conditions.is_empty() {
                        Status::Recommended
                    } else {
                        Status::Conditional
                    };
                    f.action = Some(action);
                }
                findings.push(f);
            }
        }
        resolution::resolve_conflicts(&mut findings, catalog);
    }
    findings.sort_by(|a, b| a.rule_id.cmp(&b.rule_id));
    Report {
        catalog_version: catalog.version.clone(),
        catalog_sha256: Catalog::hash(),
        preview,
        findings,
        sources: catalog.sources.clone(),
    }
}

pub fn assess(r: &AutomaticReport, preview: bool) -> Result<Report, &'static str> {
    Ok(assess_with(r, Catalog::builtin_cached()?, preview))
}

/// Recreate review proposals from captured facts, never from captured action text.
/// An older catalog needs an explicit reassessment rather than a silent UI upgrade.
#[doc(hidden)]
pub fn review_preview(r: &AutomaticReport) -> Option<Report> {
    let captured = r.assessment.advice.as_ref()?;
    let catalog = Catalog::builtin_cached().ok()?;
    if captured.catalog_sha256 != Catalog::hash() || captured.catalog_version != catalog.version {
        return None;
    }
    Some(assess_with(r, catalog, true))
}

/// Single-pass helper returning the optional review preview, catalog sources, and
/// trusted public prose set from at most one `assess_with` evaluation.
#[doc(hidden)]
pub fn projection_metadata(
    report: &AutomaticReport,
    want_preview: bool,
) -> (
    Option<Report>,
    Vec<Source>,
    std::collections::HashSet<String>,
) {
    let Ok(catalog) = Catalog::builtin_cached() else {
        return (None, Vec::new(), std::collections::HashSet::new());
    };
    let mut prose: std::collections::HashSet<String> = catalog
        .rules
        .iter()
        .flat_map(|rule| std::iter::once(rule.rationale.clone()).chain(rule.limitations.clone()))
        .collect();
    let preview_eligible = want_preview
        && report.assessment.advice.as_ref().is_some_and(|captured| {
            captured.catalog_sha256 == Catalog::hash()
                && captured.catalog_version == catalog.version
        });
    let preview = if report.assessment.advice_context.is_some() || preview_eligible {
        let assessed = assess_with(report, catalog, preview_eligible);
        for finding in &assessed.findings {
            prose.insert(finding.rationale.clone());
            prose.extend(finding.basis.iter().cloned());
            prose.extend(finding.limitations.iter().cloned());
            if let Some(action) = &finding.action {
                prose.insert(action.instruction.clone());
                prose.extend(action.conditions.iter().cloned());
                prose.extend(action.rollback.iter().cloned());
            }
        }
        preview_eligible.then_some(assessed)
    } else {
        None
    };
    (preview, catalog.sources.clone(), prose)
}

pub fn display_metadata(report: &AutomaticReport) -> (Vec<Source>, Vec<String>) {
    let (_, sources, prose) = projection_metadata(report, false);
    (sources, prose.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::ReportBuilder;
    use gsa_collect::collection::Launcher;

    #[test]
    fn display_metadata_respects_review_launcher_and_guard_gates() {
        // 1. Reviewed + Steam-supported + Completed guard includes action instruction.
        let mut reviewed = ReportBuilder::windows_steam(999_999).build();
        reviewed.configuration.tools.insert(
            "goverlay.fgmod.export.PROTON_ENABLE_NVAPI".into(),
            SettingValue::Integer(1),
        );
        let (_, prose_ok) = display_metadata(&reviewed);
        let legacy_instr = "Stop relying on PROTON_ENABLE_NVAPI to enable NVAPI in this runner.";
        assert!(
            prose_ok.iter().any(|p| p.contains(legacy_instr)),
            "expected reviewed Steam rule prose when guard is Completed"
        );

        // 2. Non-completed guard excludes action instruction.
        let mut incomplete = reviewed.clone();
        incomplete.guard.state = GuardState::Aborted;
        let (_, prose_aborted) = display_metadata(&incomplete);
        assert!(
            !prose_aborted.iter().any(|p| p.contains(legacy_instr)),
            "non-completed guard must not expose action prose"
        );

        // 3. Unsupported launcher excludes rule completely.
        let mut lutris = reviewed;
        lutris.integration.launcher = Launcher::Lutris;
        let (_, prose_lutris) = display_metadata(&lutris);
        assert!(
            !prose_lutris.iter().any(|p| p.contains(legacy_instr)),
            "unsupported launcher must not expose action prose"
        );

        // 4. Unreviewed draft rule (cs2.in_game_low_latency) excludes proposed action prose.
        let mut cs2 = crate::test_fixtures::advice_report_fixture(730, true);
        cs2.system.gpus.push(gsa_collect::collection::Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2704".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: None,
        });
        cs2.configuration
            .game_declarations
            .insert("cs2.saved.vendorid".into(), SettingValue::Integer(0x10de));
        cs2.configuration
            .game_declarations
            .insert("cs2.saved.deviceid".into(), SettingValue::Integer(0x2704));
        cs2.configuration.game_declarations.insert(
            "cs2.saved.setting.r_low_latency".into(),
            SettingValue::Integer(0),
        );

        let preview = assess(&cs2, true).unwrap();
        let cs2_finding = preview
            .findings
            .iter()
            .find(|f| f.rule_id == "cs2.in_game_low_latency")
            .unwrap();
        let draft_instr = cs2_finding
            .proposed_action
            .as_ref()
            .unwrap()
            .instruction
            .clone();
        let (_, prose_cs2) = display_metadata(&cs2);
        assert!(
            !prose_cs2.iter().any(|p| p == &draft_instr),
            "unreviewed draft action instruction must not enter display_metadata allowlist"
        );
    }
}
