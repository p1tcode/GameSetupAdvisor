use super::*;
use gsa_collect::collection::{
    graphics_config::{Key, Setting},
    pacing::Origin,
};
use gsa_core::model::{EnvironmentKey, GraphicsApi};

pub(super) fn is_gpu_selector_or_visibility_key(key: Key) -> bool {
    matches!(
        key,
        Key::DriPrime
            | Key::MesaDevice
            | Key::GlxVendor
            | Key::NvidiaOffload
            | Key::VulkanFiles
            | Key::VulkanLegacyFiles
            | Key::VulkanAddFiles
            | Key::VulkanDisable
            | Key::VulkanSelect
    )
}

pub fn key_for_rule(rule: &str) -> Option<Key> {
    match rule {
        "graphics.mesa_shader_cache" => Some(Key::MesaCache),
        "graphics.vkd3d_shader_cache" => Some(Key::Vkd3dCache),
        "graphics.vkd3d_descriptor_heap" => Some(Key::Vkd3dConfig),
        "graphics.mesa_software_rendering" => Some(Key::Software),
        "graphics.stale_dri_prime" => Some(Key::DriPrime),
        "graphics.stale_mesa_device" => Some(Key::MesaDevice),
        "graphics.vulkan_driver_filter" => Some(Key::VulkanDisable),
        _ => None,
    }
}

pub(super) fn vulkan_driver_filter(
    report: &AutomaticReport,
    setting: &Setting,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::{InstallationKind, pacing::Selection};
    let disables_all_drivers = setting.value.as_deref().is_some_and(|raw| {
        raw.split(',')
            .map(str::trim)
            .any(|tok| matches!(tok, "*" | "*.json"))
    });
    if !setting.resolved || setting.disabled || setting.repeated || !per_game(report, setting)
        || !disables_all_drivers
        || report.integration.installation != InstallationKind::Native
        || report.system.gpus.is_empty()
        // Even an unknown select expression may re-enable a deliberate subset.
        || report.configuration.graphics.iter().any(|d| {
            d.key == Key::VulkanSelect
                && !matches!(d.selection, Selection::Disabled | Selection::Bypassed)
        })
    {
        return None;
    }
    let origin = setting.origin?;
    let raw_val = setting.value.as_deref().unwrap_or("*");
    finding.basis.push(format!("Saved VK_LOADER_DRIVERS_DISABLE={raw_val} from {} requests excluding every discovered driver. No select-filter exception was collected. This is a documented configuration request; the application's loader and actual Vulkan availability are not established.", origin.label()));
    let (instruction, rollback) = if origin == Origin::GsaGame {
        (
            format!(
                "Remove only VK_LOADER_DRIVERS_DISABLE='{raw_val}' from this game's GSA launch profile if disabling every Vulkan driver was unintended. Preserve other launch options, driver lists and filters; do not delete driver files."
            ),
            format!(
                "Unset or remove VK_LOADER_DRIVERS_DISABLE from this game's GSA launch profile, or restore VK_LOADER_DRIVERS_DISABLE='{raw_val}' to undo this change."
            ),
        )
    } else if matches!(origin, Origin::SteamLaunchOptions | Origin::GoverlayConfig) {
        (
            format!(
                "Remove only VK_LOADER_DRIVERS_DISABLE='{raw_val}' from this game's selected configuration source if disabling every Vulkan driver was unintended. Preserve other launch options, driver lists and filters; do not delete driver files. In GOverlay, remove the assignment from the selected per-game profile."
            ),
            format!(
                "Save the original per-game setting. To undo in Steam, restore VK_LOADER_DRIVERS_DISABLE='{raw_val}' with the wildcard quoted. In GOverlay, restore VK_LOADER_DRIVERS_DISABLE with the value {raw_val} in the same per-game profile. Leave all other controls unchanged."
            ),
        )
    } else {
        (
            format!(
                "Remove only VK_LOADER_DRIVERS_DISABLE='{raw_val}' from {} if disabling every Vulkan driver was unintended. Preserve other launch options, driver lists and filters; do not delete driver files.",
                origin.label()
            ),
            format!(
                "Restore VK_LOADER_DRIVERS_DISABLE='{raw_val}' in {} to undo this change. Leave all other controls unchanged.",
                origin.label()
            ),
        )
    };
    Some(action(
        Operation::RemoveDeclaration,
        "VK_LOADER_DRIVERS_DISABLE",
        None,
        &instruction,
        &[
            "The game is intended to use Vulkan through a loader built with Vulkan headers 1.3.234 or later. This includes relevant translation paths but is not established by an installed GPU alone.",
            "The application uses normal driver discovery, not exclusive direct-driver loading or loader settings that bypass these environment controls. The active loader implementation is unverified.",
            "Keep deliberate debugging, isolation and compatibility filters. An inherited or later VK_LOADER_DRIVERS_SELECT can provide exceptions; check those before changing this per-game request.",
            "This removes the explicit all-driver exclusion, without selecting a replacement GPU or proving that Vulkan will work. No game launch, diagnostic run or benchmark is required by GSA.",
        ],
        Some(&rollback),
    ))
}

pub(super) fn per_game(report: &AutomaticReport, setting: &Setting) -> bool {
    use gsa_collect::collection::{Launcher, environment, launcher_config};
    match report.integration.launcher {
        Launcher::Steam => {
            environment::resolved(report)
                && matches!(
                    setting.origin,
                    Some(Origin::SteamLaunchOptions | Origin::GoverlayConfig | Origin::GsaGame)
                )
                && (setting.origin != Some(Origin::GoverlayConfig)
                    || matches!(report.launch.goverlay_profiles.as_slice(), [profile] if profile.scope == environment::GoverlayScope::PerGame && profile.selected.tweaks_enabled))
        }
        Launcher::Lutris => {
            matches!(setting.origin, Some(Origin::LutrisGame | Origin::GsaGame))
                && launcher_config::indexed_lutris_profile(report)
        }
        Launcher::Heroic => {
            matches!(setting.origin, Some(Origin::HeroicGame | Origin::GsaGame))
                && launcher_config::saved_order_known(report)
        }
        Launcher::Faugus => {
            launcher_config::saved_order_known(report)
                && (setting.origin == Some(Origin::GsaGame)
                    || (setting.origin == Some(Origin::FaugusArguments)
                        // Faugus global envar.json overrides per-game launch arguments;
                        // never suggest editing per-game args if the same key is set globally.
                        && !report.configuration.graphics.iter().any(|d| {
                            d.key == setting.key && d.origin == Some(Origin::FaugusEnvironment)
                        })))
        }
        Launcher::Bottles | Launcher::Itch => setting.origin == Some(Origin::GsaGame),
        Launcher::Manual => false,
    }
}

pub(super) fn stale_selector(
    report: &AutomaticReport,
    facts: &facts::FactView<'_>,
    setting: &Setting,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::{InstallationKind, graphics_config};
    let per_game_source =
        if report.integration.launcher == gsa_collect::collection::Launcher::Lutris {
            if setting.origin == Some(Origin::GsaGame) {
                finding.sources.retain(|id| id != "K024");
                per_game(report, setting)
            } else {
                setting.origin == Some(Origin::LutrisGame)
                    && gsa_collect::collection::launcher_config::indexed_lutris_profile(report)
            }
        } else {
            finding.sources.retain(|id| id != "K024");
            per_game(report, setting)
        };
    if !setting.resolved
        || setting.disabled
        || setting.repeated
        || !per_game_source
        || report.integration.installation != InstallationKind::Native
    {
        return None;
    }
    let value = setting.value.as_deref()?;
    let target = graphics_config::pci_target(report, setting.key, value)?;
    if !target.inventory_complete || target.matches != 0 {
        return None;
    }
    // Removing one selector should not silently expose an earlier assignment or
    // alter another collected device-selection/visibility policy.
    if facts.graphics_settings().iter().any(|other| {
        other.key != setting.key && !other.disabled && is_gpu_selector_or_visibility_key(other.key)
    }) {
        return None;
    }
    let origin = setting.origin?;
    finding.basis.push(format!("Saved {}={value} has no matching vendor/device ID in the completed PCI inventory. Edit location: {}. This is a hardware/configuration mismatch, not proof of application failure.", setting.key.name(), origin.label()));
    let edit_location = if report.integration.launcher == gsa_collect::collection::Launcher::Lutris
        && origin == Origin::LutrisGame
    {
        "Lutris → Configure this game → System options → Environment variables"
    } else {
        origin.label()
    };
    Some(action(
        Operation::RemoveDeclaration,
        setting.key.name(),
        None,
        &format!(
            "Remove {}={value} from {edit_location} if it refers to a graphics card you no longer use. Preserve all other options. This lets the applicable driver or selection layer use its normal device policy; it does not choose a replacement GPU for you.",
            setting.key.name()
        ),
        &[
            "The selected device is obsolete for this setup, not an external GPU you intend to reconnect or a deliberate temporary configuration.",
            "The game uses the Mesa driver or Mesa Vulkan selection layer that reads this option. Host PCI inventory does not establish container/device access or the game's active GPU.",
            "Keep the original setting if another wrapper or inherited environment needs it. Only one collected per-game selector is changed; shared profiles and multiple collected GPU selectors are excluded.",
        ],
        Some(&format!(
            "Restore {}={value} in the same per-game source to undo. Keep a copy before editing.",
            setting.key.name()
        )),
    ))
}

pub(super) fn restore(
    report: &AutomaticReport,
    setting: &Setting,
    finding: &mut Finding,
) -> Option<Action> {
    if !setting.resolved {
        finding
            .missing
            .push("Resolved literal launch configuration and assignment order.".into());
    }
    if !report.system.gpus.iter().any(|gpu| {
        matches!(
            gpu.driver.as_deref(),
            Some("amdgpu" | "radeon" | "i915" | "xe" | "nouveau")
        )
    }) {
        finding.missing.push("A collected GPU with a Mesa-compatible kernel driver. The user-space renderer remains a condition, not an inferred fact.".into());
    }
    if !per_game(report, setting) {
        finding.missing.push("An isolated per-game edit location. Do not change a shared global profile for this game.".into());
    }
    finding.basis.push(format!("Saved {}=true; source: {}. This is a configured request, not proof of the game's active renderer.", setting.key.name(), setting.origin.map_or("unknown", Origin::id)));
    if !finding.missing.is_empty() {
        return None;
    }
    let cache = setting.key == Key::MesaCache;
    let instruction = if cache {
        "Set MESA_SHADER_CACHE_DISABLE=false in this game's selected configuration source to allow Mesa's disk shader cache, if disabling it was not intentional. Preserve other launch options."
    } else {
        "Set LIBGL_ALWAYS_SOFTWARE=false in this game's selected configuration source to stop explicitly requesting Mesa OpenGL software rendering, if hardware rendering is intended. Preserve other launch options."
    };
    let conditions = if cache {
        vec![
            "The game uses Mesa; a kernel driver alone does not identify its user-space renderer.",
            "The cache was not deliberately disabled for debugging, storage policy or a documented workaround.",
            "Edit only this game's profile, after any earlier assignment. Preserve shared profiles; do not delete caches.",
        ]
    } else {
        vec![
            "The relevant game path uses Mesa OpenGL, not only Vulkan. GLX/EGL and Direct3D translation must not be assumed from a launch flag.",
            "Software rendering was not deliberately selected for remote use, debugging or a hardware-driver workaround.",
            "Edit only this game's profile, after any earlier assignment. Preserve shared profiles.",
        ]
    };
    let mut proposed = action(
        Operation::Set,
        setting.key.name(),
        Some(Value::Boolean(false)),
        instruction,
        &conditions,
        Some(if cache {
            "Restore MESA_SHADER_CACHE_DISABLE=true in the same source to undo this change."
        } else {
            "Restore LIBGL_ALWAYS_SOFTWARE=true in the same source to undo this change."
        }),
    );
    if let Some(origin) = setting.origin {
        proposed.conditions.insert(0, format!("Last collected assignment: {}. Change that per-game source; an earlier assignment may be overwritten.", origin.label()));
    }
    Some(proposed)
}

pub(super) fn d3d12_requirement(
    report: &AutomaticReport,
    _context: &Context,
) -> Option<(&'static str, &'static str)> {
    gsa_collect::collection::tools::documented_d3d12_game(report)
}

fn documented_standard_path(
    report: &AutomaticReport,
    context: &Context,
) -> Option<(&'static str, &'static str)> {
    use gsa_collect::collection::{Wrapper, environment, renderer};
    let game = d3d12_requirement(report, context)?;
    if !context.proton_options_checked
        || report.runner.execution.as_ref()?.platform != LaunchPlatform::Windows
        || !report.runner.selection.as_ref()?.installation_found
        || report
            .launch
            .chain
            .wrappers
            .contains(&Wrapper::GoverlayFgmod)
        || report
            .configuration
            .proton
            .iter()
            .any(|d| d.issue.is_some())
        || super::defaults::Check::Renderer.conflicts(report, context)
        || ![EnvironmentKey::UseWined3d, EnvironmentKey::Vkd3dLowLatency]
            .into_iter()
            .all(|key| environment::unset_in_selected_sources(report, key))
        || !renderer::standard_vkd3d_files_match(report)
    {
        return None;
    }
    Some(game)
}

pub(super) fn vkd3d_cache(
    report: &AutomaticReport,
    setting: Option<&Setting>,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    // An unknown cache policy or pipeline_library_app_cache can include a deliberate application-managed pipeline library.
    if matches!(report.launch.facts.features.graphics_api.value, Some(GraphicsApi::D3d11 | GraphicsApi::Vulkan))
        || context.environment.get("VKD3D_CONFIG").is_some_and(|d|
            !matches!(&d.value, Value::Tokens(tokens) if tokens.iter().all(|t| gsa_collect::collection::graphics_config::is_vkd3d_token(t) && t != "pipeline_library_app_cache")))
        || report.configuration.graphics.iter().any(|d| d.issue.is_some())
    { return None; }
    let documented = documented_standard_path(report, context);
    finding.sources.retain(|id| {
        !matches!(id.as_str(), "K019" | "K020" | "K021")
            || documented.is_some_and(|(_, source)| id == source)
    });
    if let Some((game, _)) = documented {
        finding.sources.retain(|id| id != "K010");
        finding.basis.push(format!("{game} lists Direct3D 12 for Windows. The selected launch settings leave the standard D3D12 path available. The installed entry script and all four standard VKD3D-Proton DLLs match the reviewed release."));
    }
    let Some(setting) = setting else {
        documented?;
        finding.basis.push(
            "The checked launch settings contain no VKD3D_SHADER_CACHE_PATH override.".into(),
        );
        return Some(action(
            Operation::Keep,
            "VKD3D_SHADER_CACHE_PATH",
            None,
            "Leave VKD3D_SHADER_CACHE_PATH unset. The identified component normally saves compiled shaders for reuse on later launches.",
            &[],
            None,
        ));
    };
    let alternate =
        gsa_collect::collection::low_latency::setup(report, EnvironmentKey::Vkd3dLowLatency)
            .is_some_and(|setup| setup.verified_alternate_request);
    let standard = gsa_collect::collection::renderer::verified_standard_vkd3d_request(report);
    if !setting.resolved
        || setting.disabled
        || setting.repeated
        || !per_game(report, setting)
        || setting.value.as_deref() != Some("0")
        || !(alternate || standard || documented.is_some())
    {
        return None;
    }
    let origin = setting.origin?;
    finding.basis.push(format!("VKD3D_SHADER_CACHE_PATH=0 was collected from {}. The {} path is eligible and all four component DLLs match. Actual game use remains a condition.", origin.label(), if alternate { "enabled alternate-component" } else if standard { "explicit standard-component (PROTON_VKD3D_LOWLATENCY=0)" } else { "documented default" }));
    Some(action(
        Operation::RemoveDeclaration,
        "VKD3D_SHADER_CACHE_PATH",
        None,
        "Remove only VKD3D_SHADER_CACHE_PATH=0 from this game's selected configuration source if disabling VKD3D's own shader cache was unintended. Preserve all other options. This removes the explicit disable request; do not replace it with 1, which is a directory name rather than an enable switch.",
        &[
            "The game uses the selected, identified VKD3D D3D12 component. Included files and a saved request do not establish the loaded renderer.",
            "Disabling this cache was not a deliberate game workaround, debugging/storage policy or application-managed pipeline-library choice. Keep the override when those reasons still apply.",
            "Default caching may use additional disk space. Removing this override does not delete caches, choose a custom directory, override inherited configuration or guarantee less stutter.",
        ],
        Some(
            "Restore VKD3D_SHADER_CACHE_PATH=0 in the same per-game source to undo. Keep the original launch options before editing.",
        ),
    ))
}

fn single_enabled_game_source(
    report: &AutomaticReport,
    key: EnvironmentKey,
) -> Option<gsa_collect::collection::environment::Source> {
    use gsa_collect::collection::{InstallationKind, environment};
    let declarations = environment::declarations(report, key);
    let [(source, value)] = declarations.as_slice() else {
        return None;
    };
    let source_name = match source {
        environment::Source::SteamLaunchOptions => "steam.launch_options",
        environment::Source::GoverlayConfig => "goverlay.selected_config",
        _ => return None,
    };
    if report.integration.installation != InstallationKind::Native
        || **value != SettingValue::Boolean(true)
        || report.launch.setting_sources.get(&key).map(String::as_str) != Some(source_name)
        || matches!(
            report.launch.facts.features.graphics_api.value,
            Some(GraphicsApi::D3d11 | GraphicsApi::Vulkan)
        )
        || (*source == environment::Source::GoverlayConfig
            && (!matches!(report.launch.goverlay_profiles.as_slice(), [profile]
            if profile.scope == environment::GoverlayScope::PerGame && profile.selected.tweaks_enabled)
                || report
                    .launch
                    .chain
                    .wrappers
                    .iter()
                    .filter(|w| **w == gsa_collect::collection::Wrapper::Goverlay)
                    .count()
                    != 1))
    {
        return None;
    }
    Some(*source)
}

pub(super) fn sm2_frame_generation_pacing(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::environment::Source;
    use gsa_core::model::{FactKind, Origin};
    let key = EnvironmentKey::Vkd3dLowLatency;
    let saved = report
        .launch
        .facts
        .features
        .saved_frame_generation_enabled
        .as_ref()?;
    if !scoped_runner(report)
        || saved.value != Some(true)
        || saved.origin != Origin::GameConfig
        || saved.kind != FactKind::Configured
        || report
            .configuration
            .game_declarations
            .get("space_marine_2.saved.frame_generation_enabled")
            != Some(&SettingValue::Boolean(true))
        || report
            .launch
            .facts
            .bundled_low_latency
            .as_ref()?
            .revision
            .as_ref()?
            .as_str()
            != "f4e0518cdd35fee0629e25367422bcbc17cbc122"
        || !gsa_collect::collection::low_latency::setup(report, key)?.verified_alternate_request
    {
        return None;
    }
    let source = single_enabled_game_source(report, key)?;
    if source == Source::GoverlayConfig
        && report
            .launch
            .goverlay_profiles
            .first()?
            .selected
            .values
            .get(&key)
            != Some(&SettingValue::Boolean(true))
    {
        return None;
    }
    let edit = match source {
        Source::GoverlayConfig => {
            "Open the per-game bgmod.conf beside the GOverlay bgmod wrapper in this game's Steam launch options. In [Env], change the existing PROTON_VKD3D_LOWLATENCY=1 to PROTON_VKD3D_LOWLATENCY=0. Leave the separate DXVK switch alone."
        }
        Source::SteamLaunchOptions => {
            "In Steam, open this game's Properties → General → Launch Options. Replace PROTON_VKD3D_LOWLATENCY=1 with PROTON_VKD3D_LOWLATENCY=0 in the existing command."
        }
        _ => return None,
    };
    finding.basis.push(format!("Space Marine 2 has frame generation enabled in its saved game settings. {} requests the alternate D3D12 component. The runner script and four DLLs match the revision whose author documents frame generation as unsupported.", source.label()));
    Some(action(
        Operation::Set,
        "PROTON_VKD3D_LOWLATENCY",
        Some(Value::Integer(0)),
        edit,
        &[
            "Use this change if you want to keep frame generation enabled in Space Marine 2. If you prefer the alternate pacing mode, turn frame generation off in the game instead.",
        ],
        Some(
            "To return to the alternate pacing mode, restore PROTON_VKD3D_LOWLATENCY=1 in the same location and review the in-game frame generation option.",
        ),
    ))
}

pub(super) fn wined3d_low_latency(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    let key = EnvironmentKey::UseWined3d;
    let source = single_enabled_game_source(report, key)?;
    let setup =
        gsa_collect::collection::low_latency::setup(report, EnvironmentKey::Vkd3dLowLatency)?;
    if !setup.matched_alternate_bundle
        || setup.wined3d_blocker != Some(key)
        || report
            .launch
            .facts
            .environment
            .get(&EnvironmentKey::Vkd3dLowLatency)
            .and_then(|f| f.value.as_ref())
            != Some(&SettingValue::Boolean(true))
    {
        return None;
    }
    finding.basis.push(format!("PROTON_USE_WINED3D=1 from {} and PROTON_VKD3D_LOWLATENCY=1 conflict: WineD3D disables VKD3D-Proton, so enabling low latency for VKD3D has no effect while WineD3D is turned on.", source.label()));
    Some(action(
        Operation::Set,
        "PROTON_USE_WINED3D",
        Some(Value::Integer(0)),
        &format!(
            "If the selected low-latency D3D12 component is intended for this game, set PROTON_USE_WINED3D=0 in {}. Preserve PROTON_VKD3D_LOWLATENCY=1, %command% and unrelated options. Use the numeric 0; the runner treats nonempty text such as false as enabled.",
            source.label()
        ),
        &[
            "The game uses Direct3D 12 and you intend the selected VKD3D path. This only resolves the saved renderer requests; it does not recommend low latency for every game or frame-generation configuration.",
            "Keep WineD3D if it is a deliberate compatibility workaround or the intended Vulkan driver does not meet the game's/component's requirements. In that case, keep the renderer choice and review the unused low-latency request instead.",
            "Only the selected per-game source is changed. Shared profiles, repeated assignments, other runner revisions and unresolved launch chains are excluded. Inherited values, custom DLL overrides and later wrappers remain unverified.",
            "No loaded renderer, working integration or performance improvement is established. Do not change a renderer solely because a log message is absent.",
        ],
        Some(
            "Save the original per-game configuration before editing. Restore PROTON_USE_WINED3D=1 in the same source to undo; leave other settings unchanged.",
        ),
    ))
}

fn uses_gsa_run(report: &AutomaticReport) -> bool {
    report
        .launch
        .chain
        .wrappers
        .contains(&gsa_collect::collection::Wrapper::GsaRun)
}

fn edit_location_label(report: &AutomaticReport, origin: Option<Origin>) -> Option<&'static str> {
    use gsa_collect::collection::Launcher;
    if let Some(origin) = origin {
        return Some(match origin {
            Origin::SteamLaunchOptions => "Steam Properties → General → Launch Options",
            Origin::GoverlayConfig => "the selected per-game GOverlay profile (bgmod.conf [Env])",
            Origin::GsaGlobal => "your GSA global launch profile",
            Origin::GsaGame => "this game's GSA launch profile",
            Origin::LutrisGame => {
                "Lutris → Configure this game → System options → Environment variables"
            }
            Origin::HeroicGame => "Heroic → Game settings → Advanced → Environment variables",
            Origin::FaugusArguments => "Faugus → Edit game → Launch arguments",
            _ => return None,
        });
    }
    if uses_gsa_run(report) && report.integration.launcher != Launcher::Manual {
        return Some("GSA launch profile");
    }
    match report.integration.launcher {
        Launcher::Steam => Some("Steam Properties → General → Launch Options"),
        Launcher::Lutris => {
            Some("Lutris → Configure this game → System options → Environment variables")
        }
        Launcher::Heroic => Some("Heroic → Game settings → Advanced → Environment variables"),
        Launcher::Faugus => Some("Faugus → Edit game → Launch arguments"),
        Launcher::Bottles => Some("Bottles → Bottle Preferences → Environment Variables"),
        Launcher::Itch | Launcher::Manual => None,
    }
}

fn can_add_descriptor_heap(
    report: &AutomaticReport,
    setting: Option<&Setting>,
) -> Option<&'static str> {
    use gsa_collect::collection::{InstallationKind, Launcher, environment, launcher_config};
    if report.integration.installation != InstallationKind::Native {
        return None;
    }
    if let Some(existing) = setting {
        if !existing.resolved
            || existing.disabled
            || existing.repeated
            || !per_game(report, existing)
        {
            return None;
        }
        if uses_gsa_run(report) {
            return Some(match existing.origin {
                Some(Origin::GsaGame) => "this game's GSA launch profile",
                _ => "GSA launch profile",
            });
        }
        return edit_location_label(report, existing.origin);
    }
    match report.integration.launcher {
        Launcher::Steam => {
            if environment::resolved(report) && environment::selected_steam_sources_read(report) {
                edit_location_label(report, None)
            } else {
                None
            }
        }
        Launcher::Lutris => {
            if launcher_config::indexed_lutris_profile(report) {
                edit_location_label(report, None)
            } else {
                None
            }
        }
        Launcher::Heroic | Launcher::Bottles => {
            if launcher_config::saved_order_known(report) {
                edit_location_label(report, None)
            } else {
                None
            }
        }
        Launcher::Faugus => {
            let blocked_by_global =
                report.configuration.graphics.iter().any(|d| {
                    d.key == Key::Vkd3dConfig && d.origin == Some(Origin::FaugusEnvironment)
                });
            if !blocked_by_global && launcher_config::saved_order_known(report) {
                edit_location_label(report, None)
            } else {
                None
            }
        }
        Launcher::Itch | Launcher::Manual => None,
    }
}

fn remove_descriptor_heap_action(
    location: &str,
    other_tokens: &[String],
    reason_prefix: &str,
    extra_conditions: &[&str],
) -> Action {
    if other_tokens.is_empty() {
        let instruction = format!(
            "{reason_prefix} Remove VKD3D_CONFIG=descriptor_heap from {location}. Preserve all other options."
        );
        let rollback =
            format!("Restore VKD3D_CONFIG=descriptor_heap in {location} to undo this change.");
        action(
            Operation::RemoveDeclaration,
            "VKD3D_CONFIG",
            None,
            &instruction,
            extra_conditions,
            Some(&rollback),
        )
    } else {
        let remaining = other_tokens.join(",");
        let mut original = other_tokens.to_vec();
        original.push("descriptor_heap".into());
        original.sort();
        let original_str = original.join(",");
        let instruction = format!(
            "{reason_prefix} Update VKD3D_CONFIG in {location} from {original_str} to {remaining} so your other VKD3D flags stay intact."
        );
        let rollback =
            format!("Restore VKD3D_CONFIG={original_str} in {location} to undo this change.");
        action(
            Operation::Set,
            "VKD3D_CONFIG",
            Some(Value::Tokens(other_tokens.to_vec())),
            &instruction,
            extra_conditions,
            Some(&rollback),
        )
    }
}

fn set_no_descriptor_heap_action(
    report: &AutomaticReport,
    active_setting: Option<&Setting>,
    location: &str,
    other_tokens: &[String],
    reason_prefix: &str,
    extra_conditions: &[&str],
) -> Action {
    use gsa_collect::collection::Launcher;
    let mut next_tokens: Vec<String> = other_tokens
        .iter()
        .filter(|t| t.as_str() != "no_descriptor_heap")
        .cloned()
        .collect();
    next_tokens.push("no_descriptor_heap".into());
    next_tokens.sort();
    next_tokens.dedup();
    let next_str = next_tokens.join(",");

    let (instruction, rollback) = if uses_gsa_run(report) {
        (
            format!(
                "{reason_prefix} Set VKD3D_CONFIG={next_str} in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
            ),
            format!("Unset or remove VKD3D_CONFIG from {location}."),
        )
    } else if other_tokens.is_empty() {
        let instr = if report.integration.launcher == Launcher::Steam && active_setting.is_none() {
            format!(
                "{reason_prefix} Add VKD3D_CONFIG=no_descriptor_heap before %command% in {location} (for example, VKD3D_CONFIG=no_descriptor_heap %command%). Preserve any existing wrappers and options."
            )
        } else {
            format!(
                "{reason_prefix} Add VKD3D_CONFIG=no_descriptor_heap in {location}. Preserve all other options."
            )
        };
        let undo =
            format!("Remove VKD3D_CONFIG=no_descriptor_heap from {location} to undo this change.");
        (instr, undo)
    } else {
        let prev_str = other_tokens.join(",");
        let instr = format!(
            "{reason_prefix} Update VKD3D_CONFIG in {location} from {prev_str} to {next_str} so your other VKD3D flags stay intact."
        );
        let undo = format!("Restore VKD3D_CONFIG={prev_str} in {location} to undo this change.");
        (instr, undo)
    };

    action(
        Operation::Set,
        "VKD3D_CONFIG",
        Some(Value::Tokens(next_tokens)),
        &instruction,
        extra_conditions,
        Some(&rollback),
    )
}

fn format_crash_basis(crash: &gsa_collect::collection::D3d12CrashEvidence) -> String {
    let mut parts = Vec::new();
    if let Some(ver) = &crash.engine_version {
        parts.push(format!("Unreal Engine {ver}"));
    }
    if let Some(err) = &crash.error_kind {
        parts.push(err.clone());
    }
    let detail = if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join(", "))
    };
    let noun = if crash.d3d12core_crash_count == 1 {
        "crash dump"
    } else {
        "crash dumps"
    };
    format!(
        "Observed {} prefix {noun} faulting inside d3d12core{detail}.",
        crash.d3d12core_crash_count
    )
}

pub(super) fn vkd3d_descriptor_heap(
    report: &AutomaticReport,
    facts: &facts::FactView<'_>,
    setting: Option<&Setting>,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    use super::game_api::{D3d12Evidence, classify_d3d12, matching_exception};
    use gsa_collect::collection::{
        InstallationKind, Launcher,
        capabilities::{
            ComponentSupport, DriverSupport, descriptor_heap_vulkan_support,
            vkd3d_descriptor_heap_default_on, vkd3d_descriptor_heap_support,
        },
        launcher_config::EnvironmentOrder,
        renderer::{Wined3d, wined3d},
    };

    if report.integration.launcher == Launcher::Manual
        || report
            .configuration
            .graphics
            .iter()
            .any(|d| d.issue.is_some())
    {
        return None;
    }

    // If VKD3D_CONFIG is configured with unknown tokens, never propose rewriting it.
    let active_setting = setting.filter(|s| !s.disabled);
    if active_setting.is_some_and(|s| s.value.is_none()) {
        return None;
    }
    let current_tokens: Vec<String> = active_setting
        .and_then(|s| s.value.as_deref())
        .map(|v| {
            v.split(',')
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let has_descriptor_heap = current_tokens.iter().any(|t| t == "descriptor_heap");
    let has_no_descriptor_heap = current_tokens.iter().any(|t| t == "no_descriptor_heap");
    let other_tokens: Vec<String> = current_tokens
        .iter()
        .filter(|t| t.as_str() != "descriptor_heap")
        .cloned()
        .collect();

    let d3d12 = classify_d3d12(report, context);
    let runner_default = report
        .runner
        .app_defaults
        .as_ref()
        .filter(|d| d.vkd3d_config_tokens.iter().any(|t| t == "descriptor_heap"));
    let default_on = vkd3d_descriptor_heap_default_on(report);
    let crash = report
        .inspection
        .d3d12_crash_evidence
        .as_ref()
        .filter(|c| c.d3d12core_crash_count > 0);

    let is_d3d12 = matches!(
        d3d12,
        D3d12Evidence::Documented { .. } | D3d12Evidence::StaticPeD3d12 { .. }
    );
    if !has_descriptor_heap
        && !has_no_descriptor_heap
        && !is_d3d12
        && runner_default.is_none()
        && crash.is_none()
    {
        return None;
    }

    let can_edit_existing = active_setting
        .filter(|s| {
            report.integration.installation == InstallationKind::Native
                && s.resolved
                && !s.repeated
                && per_game(report, s)
        })
        .and_then(|s| edit_location_label(report, s.origin));

    // 0. Contradictory descriptor_heap and no_descriptor_heap flags -> remove descriptor_heap.
    if has_descriptor_heap && has_no_descriptor_heap {
        finding.basis.push(
            "VKD3D_CONFIG specifies both descriptor_heap and no_descriptor_heap at the same time."
                .into(),
        );
        let Some(location) = can_edit_existing else {
            finding.missing.push(
                "A single resolved per-game VKD3D_CONFIG assignment to resolve conflicting descriptor_heap flags."
                    .into(),
            );
            return None;
        };
        return Some(remove_descriptor_heap_action(
            location,
            &other_tokens,
            "Remove the conflicting descriptor_heap token so no_descriptor_heap takes effect cleanly.",
            &[
                "Keep no_descriptor_heap if you intentionally want VKD3D-Proton's standard descriptor path.",
            ],
        ));
    }

    // 1. Confirmed non-D3D12 game with descriptor_heap explicitly set -> cleanup.
    if has_descriptor_heap && let D3d12Evidence::ConfirmedNonD3d12 { reason } = &d3d12 {
        finding.basis.push(format!(
            "VKD3D_CONFIG includes descriptor_heap, which applies only to Direct3D 12 via VKD3D-Proton. {reason}"
        ));
        let Some(location) = can_edit_existing else {
            finding.missing.push(
                "A single resolved per-game VKD3D_CONFIG assignment on a native launcher installation."
                    .into(),
            );
            return None;
        };
        return Some(remove_descriptor_heap_action(
            location,
            &other_tokens,
            "This game does not appear to use Direct3D 12.",
            &[
                "Confirm the game does not expose an optional DirectX 12 mode you intend to use.",
                "Removing an unused flag is configuration cleanup and does not change non-D3D12 renderers.",
            ],
        ));
    }

    // 2. WineD3D override bypasses VKD3D-Proton altogether.
    let proton_wined3d = facts.proton_settings().iter().any(|s| {
        !s.disabled
            && matches!(
                s.key,
                gsa_collect::collection::proton_config::Key::UseWined3d
                    | gsa_collect::collection::proton_config::Key::UseWined3d11
            )
            && s.value
                .as_deref()
                .is_some_and(|v| !v.is_empty() && v != "0")
    });
    let lutris_dxvk_off = report
        .launch
        .launcher_configuration
        .as_ref()
        .and_then(|c| c.wine.as_ref())
        .and_then(|w| w.dxvk.as_ref())
        .and_then(|s| s.value)
        == Some(false);
    if matches!(wined3d(report), Wined3d::Requested(_)) || proton_wined3d || lutris_dxvk_off {
        if has_descriptor_heap {
            finding.basis.push(
                "Saved configuration requests both VKD3D_CONFIG=descriptor_heap and WineD3D."
                    .into(),
            );
            finding.missing.push(
                "An active VKD3D-Proton renderer path; saved WineD3D or disabled DXVK bypasses VKD3D-Proton."
                    .into(),
            );
        }
        return None;
    }

    let vkd3d_support = vkd3d_descriptor_heap_support(report);
    let driver_support = descriptor_heap_vulkan_support(report);

    // 3. Documented regression exception takes precedence over general capability approval.
    if let Some(exc) = matching_exception("vkd3d.descriptor_heap", report, context) {
        finding.basis.push(format!(
            "Documented exception ({}) applies to this title: {}",
            exc.id, exc.rationale
        ));
        if has_descriptor_heap {
            let Some(location) = can_edit_existing else {
                finding.missing.push(
                    "A single resolved per-game VKD3D_CONFIG assignment to disable descriptor_heap."
                        .into(),
                );
                return None;
            };
            if runner_default.is_some() || default_on {
                return Some(set_no_descriptor_heap_action(
                    report,
                    active_setting,
                    location,
                    &other_tokens,
                    "A documented compatibility exception advises against descriptor_heap for this game, and this runner enables it by default.",
                    &[
                        "Keep descriptor_heap only if you have verified the issue is resolved on your current game and driver build.",
                    ],
                ));
            }
            return Some(remove_descriptor_heap_action(
                location,
                &other_tokens,
                "A documented compatibility exception advises against descriptor_heap for this game.",
                &[
                    "Keep descriptor_heap only if you have verified the issue is resolved on your current game and driver build.",
                ],
            ));
        }
        if !has_no_descriptor_heap && (runner_default.is_some() || default_on) {
            let Some(location) = can_add_descriptor_heap(report, active_setting) else {
                finding.missing.push(
                    "A single resolved per-game configuration target on a native launcher installation to set VKD3D_CONFIG=no_descriptor_heap."
                        .into(),
                );
                return None;
            };
            return Some(set_no_descriptor_heap_action(
                report,
                active_setting,
                location,
                &other_tokens,
                "A documented compatibility exception advises against descriptor_heap for this game, and this runner enables it by default.",
                &["Setting no_descriptor_heap restores VKD3D-Proton's standard descriptor path."],
            ));
        }
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            if has_no_descriptor_heap {
                "Keep VKD3D_CONFIG=no_descriptor_heap due to a documented compatibility exception for this title."
            } else {
                "Leave descriptor_heap unset due to a documented compatibility exception for this title."
            },
            &[],
            None,
        ));
    }

    // 4. Recent prefix d3d12core crash evidence while descriptor_heap is active.
    if let Some(crash) = crash {
        if has_descriptor_heap {
            finding.basis.push(format_crash_basis(crash));
            finding.basis.push(
                "VKD3D_CONFIG=descriptor_heap is currently enabled; VKD3D-Proton's descriptor-heap path can trigger d3d12core crashes in some DirectX 12 titles and drivers."
                    .into(),
            );
            let Some(location) = can_edit_existing else {
                finding.missing.push(
                    "A single resolved per-game VKD3D_CONFIG assignment to disable descriptor_heap."
                        .into(),
                );
                return None;
            };
            if runner_default.is_some() || default_on {
                return Some(set_no_descriptor_heap_action(
                    report,
                    active_setting,
                    location,
                    &other_tokens,
                    "DirectX 12 crashes inside d3d12core were detected while descriptor_heap is active and enabled by default in this runner.",
                    &[
                        "If crashes persist with VKD3D_CONFIG=no_descriptor_heap, check GPU drivers or game-specific Proton logs.",
                    ],
                ));
            }
            return Some(remove_descriptor_heap_action(
                location,
                &other_tokens,
                "DirectX 12 crashes inside d3d12core were detected while VKD3D_CONFIG=descriptor_heap is enabled.",
                &[
                    "Removing descriptor_heap returns VKD3D-Proton to its standard DirectX 12 descriptor path.",
                    "If you also run a VKD3D-Proton 3.2+ build where descriptor_heap is enabled by default, set VKD3D_CONFIG=no_descriptor_heap instead.",
                ],
            ));
        }
        if !has_no_descriptor_heap && (runner_default.is_some() || default_on) {
            finding.basis.push(format_crash_basis(crash));
            if let Some(defaults) = runner_default {
                finding.basis.push(format!(
                    "The selected runner ({}) enables descriptor_heap by default for this game.",
                    defaults.source
                ));
            } else {
                finding.basis.push(
                    "The selected runner ships VKD3D-Proton 3.2 or newer, which may enable descriptor_heap by default."
                        .into(),
                );
            }
            let Some(location) = can_add_descriptor_heap(report, active_setting) else {
                finding.missing.push(
                    "A single resolved per-game configuration target on a native launcher installation to set VKD3D_CONFIG=no_descriptor_heap."
                        .into(),
                );
                return None;
            };
            let mut conditions = vec![
                "Setting no_descriptor_heap disables VK_EXT_descriptor_heap and restores VKD3D-Proton's standard descriptor path.",
                "If crashes persist with no_descriptor_heap, revert using the undo steps and inspect Proton/game logs.",
            ];
            if report.integration.launcher == Launcher::Heroic
                && report
                    .launch
                    .launcher_configuration
                    .as_ref()
                    .is_some_and(|c| c.environment_order == EnvironmentOrder::HeroicGlobalList)
            {
                conditions.push(
                    "Heroic's per-game environment list replaces its global environment list rather than merging it; copy any needed global variables when adding this per-game entry.",
                );
            }
            return Some(set_no_descriptor_heap_action(
                report,
                active_setting,
                location,
                &other_tokens,
                "DirectX 12 crashes inside d3d12core were detected while descriptor_heap is enabled by default.",
                &conditions,
            ));
        }
        if has_no_descriptor_heap {
            finding.basis.push(format_crash_basis(crash));
            return Some(action(
                Operation::Keep,
                "VKD3D_CONFIG",
                None,
                "Keep VKD3D_CONFIG=no_descriptor_heap to bypass VKD3D-Proton's descriptor-heap path after observed d3d12core crashes.",
                &[],
                None,
            ));
        }
        // Crash dumps observed while descriptor_heap is already unset (and not default-on):
        // do not re-recommend descriptor_heap.
        finding.basis.push(format_crash_basis(crash));
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Leave descriptor_heap unset because recent DirectX 12 crashes inside d3d12core were observed in this prefix.",
            &[],
            None,
        ));
    }

    // Explicit opt-out without crashes: acknowledge and preserve user's choice.
    if has_no_descriptor_heap && !has_descriptor_heap {
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Keep VKD3D_CONFIG=no_descriptor_heap to keep VKD3D-Proton on its standard descriptor path.",
            &[],
            None,
        ));
    }

    // 5. Host Vulkan driver verified lacking VK_EXT_descriptor_heap.
    if let DriverSupport::Unsupported {
        devices_checked,
        isolated_by_selector,
    } = driver_support
    {
        let scope = if isolated_by_selector {
            "The PCI-selected Vulkan GPU does not expose VK_EXT_descriptor_heap."
        } else if devices_checked == 1 {
            "The probed hardware Vulkan GPU does not expose VK_EXT_descriptor_heap."
        } else {
            "None of the probed hardware Vulkan GPUs expose VK_EXT_descriptor_heap."
        };
        finding.basis.push(scope.into());
        if has_descriptor_heap {
            let Some(location) = can_edit_existing else {
                finding.missing.push(
                    "A single resolved per-game VKD3D_CONFIG assignment to remove unsupported descriptor_heap."
                        .into(),
                );
                return None;
            };
            return Some(remove_descriptor_heap_action(
                location,
                &other_tokens,
                "Your probed Vulkan driver does not expose VK_EXT_descriptor_heap, so VKD3D-Proton cannot use descriptor_heap.",
                &[
                    "Host vulkaninfo reflects your default host Vulkan drivers; keep the flag only if this game runs with a newer driver inside a separate container.",
                    "Updating your GPU driver (Mesa RADV or NVIDIA) to a build exposing VK_EXT_descriptor_heap may enable support later.",
                ],
            ));
        }
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Leave descriptor_heap unset. The probed host Vulkan driver does not expose VK_EXT_descriptor_heap.",
            &[],
            None,
        ));
    }

    // 6. Selected runner's VKD3D-Proton version predates descriptor_heap support.
    if let ComponentSupport::Unsupported { label } = &vkd3d_support {
        finding.basis.push(format!(
            "Selected runner reports VKD3D-Proton {label}, which predates VK_EXT_descriptor_heap support (introduced in vkd3d-proton 3.1)."
        ));
        if has_descriptor_heap {
            let Some(location) = can_edit_existing else {
                finding.missing.push(
                    "A single resolved per-game VKD3D_CONFIG assignment to remove unsupported descriptor_heap."
                        .into(),
                );
                return None;
            };
            return Some(remove_descriptor_heap_action(
                location,
                &other_tokens,
                "The selected runner's VKD3D-Proton version does not support descriptor_heap.",
                &[
                    "Switch to a Proton build shipping vkd3d-proton 3.1 or newer if you want to use descriptor_heap.",
                    "Keep the flag only if you replace the prefix VKD3D DLLs manually.",
                ],
            ));
        }
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Leave descriptor_heap unset with this runner. Its reported VKD3D-Proton version predates descriptor_heap support.",
            &[],
            None,
        ));
    }

    // 7. Selected runner already sets descriptor_heap for this Steam App ID by default.
    if let Some(defaults) = runner_default {
        finding.basis.push(format!(
            "The selected runner ({}) statically configures descriptor_heap for this game by default.",
            defaults.source
        ));
        if has_descriptor_heap {
            if let Some(location) = can_edit_existing {
                return Some(remove_descriptor_heap_action(
                    location,
                    &other_tokens,
                    "Optional cleanup: your selected Proton runner already applies descriptor_heap for this game.",
                    &[
                        "Keep your explicit VKD3D_CONFIG override if you plan to switch to a different Proton build without this default.",
                    ],
                ));
            }
            return Some(action(
                Operation::Keep,
                "VKD3D_CONFIG",
                None,
                "descriptor_heap is configured and also present in the selected runner's built-in defaults for this game.",
                &[],
                None,
            ));
        }
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Leave VKD3D_CONFIG unset for descriptor_heap. Your selected Proton runner already enables it for this game.",
            &[],
            None,
        ));
    }

    // 7b. VKD3D-Proton 3.2+ enables VK_EXT_descriptor_heap by default and removed the
    //     explicit `descriptor_heap` opt-in token (only `no_descriptor_heap` remains).
    if default_on {
        finding.basis.push(
            "Selected runner ships VKD3D-Proton 3.2 or newer, which enables VK_EXT_descriptor_heap automatically whenever the Vulkan driver supports it and no longer requires the descriptor_heap token."
                .into(),
        );
        if has_descriptor_heap {
            if let Some(location) = can_edit_existing {
                return Some(remove_descriptor_heap_action(
                    location,
                    &other_tokens,
                    "Optional cleanup: VKD3D-Proton 3.2+ enables descriptor_heap automatically and removed the explicit descriptor_heap opt-in token.",
                    &[
                        "Keep VKD3D_CONFIG=descriptor_heap only if you plan to switch back to a VKD3D-Proton 3.1 build.",
                    ],
                ));
            }
            return Some(action(
                Operation::Keep,
                "VKD3D_CONFIG",
                None,
                "VKD3D-Proton 3.2+ enables descriptor_heap automatically without needing VKD3D_CONFIG=descriptor_heap.",
                &[],
                None,
            ));
        }
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Leave VKD3D_CONFIG unset for descriptor_heap. VKD3D-Proton 3.2+ enables VK_EXT_descriptor_heap automatically when your Vulkan driver supports it.",
            &[],
            None,
        ));
    }

    // 8. If neither Vulkan capability probing nor VKD3D-Proton capability metadata was
    // collected (for example in older snapshots or offline captures without probes),
    // leave the neutral observed VKD3D_CONFIG display intact rather than emitting noise.
    if report.system.vulkan_devices.is_empty() && vkd3d_support == ComponentSupport::Unknown {
        return None;
    }

    // 9. Verify all three proofs (D3D12 game, supported VKD3D-Proton, VK_EXT_descriptor_heap)
    // before recommending enabling or keeping descriptor_heap.

    let mut all_proofs = true;
    match &d3d12 {
        D3d12Evidence::Documented { game, .. } => {
            finding
                .basis
                .push(format!("{game} documents Direct3D 12 for Windows."));
        }
        D3d12Evidence::StaticPeD3d12 {
            multi_api,
            executable_imports,
            bundled_dll,
        } => {
            let source_desc = match (*executable_imports, *bundled_dll) {
                (true, true) => "Direct3D 12 imports and a bundled Direct3D 12 DLL",
                (true, false) => "Direct3D 12 imports (d3d12.dll or D3D12CreateDevice)",
                (false, true) => "a bundled Direct3D 12 library in the game directory",
                (false, false) => "Direct3D 12 game evidence",
            };
            let multi_note = if *multi_api {
                " Direct3D 11 or Vulkan imports were also observed; descriptor_heap applies only in Direct3D 12 mode."
            } else {
                ""
            };
            finding.basis.push(format!(
                "Game binary inspection of this game's files observed {source_desc}.{multi_note}"
            ));
        }
        D3d12Evidence::Unknown | D3d12Evidence::ConfirmedNonD3d12 { .. } => {
            all_proofs = false;
            finding.missing.push(
                "Direct3D 12 API evidence from the game's static binaries or documented requirements."
                    .into(),
            );
        }
    }

    match &vkd3d_support {
        ComponentSupport::VerifiedSupported { revision } => {
            finding.basis.push(format!(
                "Installed VKD3D-Proton DLLs match verified supporting revision {} for descriptor_heap.",
                &revision[..12.min(revision.len())]
            ));
        }
        ComponentSupport::MetadataSupported { label } => {
            finding.basis.push(format!(
                "Selected runner's packaged VKD3D-Proton metadata reports {label}, which supports descriptor_heap."
            ));
        }
        ComponentSupport::Unknown | ComponentSupport::Unsupported { .. } => {
            all_proofs = false;
            finding.missing.push(
                "Supported VKD3D-Proton build identity (vkd3d-proton 3.1 or a known supporting revision)."
                    .into(),
            );
        }
    }

    match &driver_support {
        DriverSupport::Supported {
            devices_checked,
            isolated_by_selector,
        } => {
            let note = if *isolated_by_selector {
                "Probed host Vulkan driver for the selected PCI GPU exposes VK_EXT_descriptor_heap."
                    .into()
            } else if *devices_checked == 1 {
                "Probed host hardware Vulkan GPU exposes VK_EXT_descriptor_heap.".into()
            } else {
                format!(
                    "All {devices_checked} probed host hardware Vulkan GPUs expose VK_EXT_descriptor_heap."
                )
            };
            finding.basis.push(note);
        }
        DriverSupport::Ambiguous { supporting, total } => {
            all_proofs = false;
            finding.missing.push(format!(
                "Unambiguous GPU selection: {supporting} of {total} probed hardware Vulkan GPUs expose VK_EXT_descriptor_heap. Set DRI_PRIME or MESA_VK_DEVICE_SELECT to target one adapter."
            ));
        }
        DriverSupport::Unknown | DriverSupport::Unsupported { .. } => {
            all_proofs = false;
            finding.missing.push(
                "Unprivileged host Vulkan capability probe (install vulkan-tools for vulkaninfo to verify VK_EXT_descriptor_heap)."
                    .into(),
            );
        }
    }

    if !all_proofs {
        return None;
    }

    if has_descriptor_heap {
        return Some(action(
            Operation::Keep,
            "VKD3D_CONFIG",
            None,
            "Keep VKD3D_CONFIG=descriptor_heap. Your game uses Direct3D 12 and both your Vulkan driver and selected VKD3D-Proton build support VK_EXT_descriptor_heap. Remove it or set no_descriptor_heap if you experience DirectX 12 crashes or glitches.",
            &[],
            None,
        ));
    }

    let Some(location) = can_add_descriptor_heap(report, active_setting) else {
        finding.missing.push(
            "A single resolved per-game configuration target on a native launcher installation."
                .into(),
        );
        return None;
    };

    let mut next_tokens = other_tokens.clone();
    next_tokens.push("descriptor_heap".into());
    next_tokens.sort();
    next_tokens.dedup();
    let next_str = next_tokens.join(",");

    let (instruction, rollback) = if uses_gsa_run(report) {
        (
            format!(
                "Set VKD3D_CONFIG={next_str} in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
            ),
            format!(
                "Unset or remove VKD3D_CONFIG from {location} (or set VKD3D_CONFIG=no_descriptor_heap)."
            ),
        )
    } else if other_tokens.is_empty() {
        let instr = if report.integration.launcher == Launcher::Steam && active_setting.is_none() {
            format!(
                "Add VKD3D_CONFIG=descriptor_heap before %command% in {location} (for example, VKD3D_CONFIG=descriptor_heap %command%). Preserve any existing wrappers and options."
            )
        } else {
            format!("Add VKD3D_CONFIG=descriptor_heap in {location}. Preserve all other options.")
        };
        let undo = format!(
            "Remove VKD3D_CONFIG=descriptor_heap from {location} (or set VKD3D_CONFIG=no_descriptor_heap) to undo this change."
        );
        (instr, undo)
    } else {
        let prev_str = other_tokens.join(",");
        let instr = format!(
            "Update VKD3D_CONFIG in {location} from {prev_str} to {next_str} so your existing VKD3D flags are preserved."
        );
        let undo = format!("Restore VKD3D_CONFIG={prev_str} in {location} to undo this change.");
        (instr, undo)
    };

    let mut conditions = vec![
        "Runtime compatibility with descriptor_heap can vary by game and driver. If you experience DirectX 12 crashes, visual glitches or regressions, remove it or set VKD3D_CONFIG=no_descriptor_heap.",
        "Host vulkaninfo reflects your default host Vulkan driver. Custom container runtimes or overridden VK_DRIVER_FILES may expose different extensions.",
    ];
    if matches!(
        d3d12,
        D3d12Evidence::StaticPeD3d12 {
            multi_api: true,
            ..
        }
    ) {
        conditions.push(
            "This game also imports Direct3D 11 or Vulkan. descriptor_heap applies only when the game is configured to run in DirectX 12 mode.",
        );
    }
    if matches!(vkd3d_support, ComponentSupport::MetadataSupported { .. }) {
        conditions.push(
            "VKD3D-Proton support was determined from the runner's packaged version metadata rather than cryptographic DLL hashes.",
        );
    }
    if report.integration.launcher == Launcher::Heroic
        && report
            .launch
            .launcher_configuration
            .as_ref()
            .is_some_and(|c| c.environment_order == EnvironmentOrder::HeroicGlobalList)
    {
        conditions.push(
            "Heroic's per-game environment list replaces its global environment list rather than merging it; copy any needed global variables when adding this per-game entry.",
        );
    }

    Some(action(
        Operation::Set,
        "VKD3D_CONFIG",
        Some(Value::Tokens(next_tokens)),
        &instruction,
        &conditions,
        Some(&rollback),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_collect::collection::{
        Area, Binary, ChainStatus, Method, Observation, Wrapper,
        graphics::{Checkout, Component, Metadata, Tag},
        graphics_config,
        pacing::Selection,
        vulkan_probe::{VulkanDevice, VulkanDriverId, VulkanExtension},
    };
    use gsa_collect::inspection::{
        Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Symbol, Unknown,
    };
    use gsa_core::model::{FactKind, GpuVendor};
    use gsa_core::versions::Revision;
    use std::collections::BTreeSet;

    #[test]
    fn vkd3d_descriptor_heap_uses_gsa_run_prose_when_gsa_run_is_active() {
        let mut r = crate::test_fixtures::advice_report_fixture(999_999, false);
        r.launch.chain.status = ChainStatus::Supported;
        r.launch.chain.wrappers = vec![Wrapper::GsaRun];
        r.evidence.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.inspection.binaries = vec![Binary {
            area: Area::Game,
            role: "executable".into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32Plus,
                    architecture: Architecture::X86_64,
                    kind: EvidenceKind::Included,
                    import_count: 1,
                    export_count: 0,
                    imported_libraries: [Library::D3d12].into_iter().collect::<BTreeSet<_>>(),
                    imported_symbols: [Symbol::D3d12CreateDevice]
                        .into_iter()
                        .collect::<BTreeSet<_>>(),
                    exported_symbols: BTreeSet::new(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        }];
        r.runner.components = vec![Metadata {
            component: Component::Vkd3dProton,
            revision: Revision::try_from("a".repeat(40)).unwrap(),
            tag: Some(Tag {
                major: 3,
                minor: 1,
                patch: None,
                commits_after_tag: None,
            }),
            checkout: Checkout::Recorded,
        }];
        r.system.vulkan_devices = vec![VulkanDevice {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            api_version: "1.4.357".into(),
            driver_id: VulkanDriverId::NvidiaProprietary,
            driver_version: Some("620.73.4.0".into()),
            extensions: vec![VulkanExtension::ExtDescriptorHeap],
        }];

        // 1. Unset VKD3D_CONFIG on supported D3D12 game with gsa-run active -> Set descriptor_heap
        let assessed = crate::advice::assess(&r, false).unwrap();
        let f_set = assessed
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        let act_set = f_set.action.as_ref().unwrap();
        assert_eq!(act_set.operation, Operation::Set);
        assert_eq!(
            act_set.value,
            Some(Value::Tokens(vec!["descriptor_heap".into()]))
        );
        assert!(act_set.instruction.contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(act_set.instruction.contains("Tweaks tab → Apply"));
        assert!(!act_set.instruction.contains("before %command%"));

        // 1b. Prefix d3d12core crash while VKD3D_CONFIG is unset (on vkd3d 3.1) -> Keep unset (never re-suggest)
        r.inspection.d3d12_crash_evidence = Some(gsa_collect::collection::D3d12CrashEvidence {
            d3d12core_crash_count: 2,
            error_kind: Some("EXCEPTION_ACCESS_VIOLATION".into()),
            engine_version: Some("5.5.4".into()),
            source: "unreal_crash_context".into(),
        });
        let assessed_unset_crash = crate::advice::assess(&r, false).unwrap();
        let f_unset_crash = assessed_unset_crash
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        assert_eq!(
            f_unset_crash.action.as_ref().unwrap().operation,
            Operation::Keep
        );
        assert!(
            f_unset_crash
                .action
                .as_ref()
                .unwrap()
                .instruction
                .contains("Leave descriptor_heap unset")
        );

        // 2. Prefix d3d12core crash while VKD3D_CONFIG=descriptor_heap is active -> RemoveDeclaration
        graphics_config::record(
            &mut r.configuration.graphics,
            "VKD3D_CONFIG",
            "descriptor_heap",
            "gsa.game",
            Selection::Configured,
        );
        let assessed_crash = crate::advice::assess(&r, false).unwrap();
        let f_crash = assessed_crash
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        let act_crash = f_crash.action.as_ref().unwrap();
        assert_eq!(act_crash.operation, Operation::RemoveDeclaration);
        assert!(act_crash.instruction.contains("d3d12core"));
        assert!(act_crash.instruction.contains("GSA launch profile"));

        // 3. Prefix d3d12core crash on vkd3d-proton 3.2+ (default-on) with gsa-run active -> Set no_descriptor_heap
        r.configuration.graphics.clear();
        r.runner.components[0].tag.as_mut().unwrap().minor = 2;
        let assessed_32 = crate::advice::assess(&r, false).unwrap();
        let f_32 = assessed_32
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        let act_32 = f_32.action.as_ref().unwrap();
        assert_eq!(act_32.operation, Operation::Set);
        assert_eq!(
            act_32.value,
            Some(Value::Tokens(vec!["no_descriptor_heap".into()]))
        );
        assert!(
            act_32
                .instruction
                .contains("VKD3D_CONFIG=no_descriptor_heap")
        );
        assert!(act_32.instruction.contains("Tweaks tab → Apply"));
        assert!(!act_32.instruction.contains("before %command%"));

        // 4. Existing sibling token in gsa.game with gsa-run active preserves sibling token
        graphics_config::record(
            &mut r.configuration.graphics,
            "VKD3D_CONFIG",
            "dxr",
            "gsa.game",
            Selection::Configured,
        );
        let assessed_dxr = crate::advice::assess(&r, false).unwrap();
        let f_dxr = assessed_dxr
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        let act_dxr = f_dxr.action.as_ref().unwrap();
        assert_eq!(
            act_dxr.value,
            Some(Value::Tokens(vec![
                "dxr".into(),
                "no_descriptor_heap".into()
            ]))
        );
        assert!(
            act_dxr.instruction.contains(
                "Set VKD3D_CONFIG=dxr,no_descriptor_heap in this game's GSA launch profile"
            )
        );

        // 5. Without gsa-run, Steam recommends adding VKD3D_CONFIG=no_descriptor_heap before %command%
        r.configuration.graphics.clear();
        r.launch.chain.wrappers.clear();
        let assessed_steam = crate::advice::assess(&r, false).unwrap();
        let f_steam = assessed_steam
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        assert!(
            f_steam
                .action
                .as_ref()
                .unwrap()
                .instruction
                .contains("VKD3D_CONFIG=no_descriptor_heap before %command%")
        );

        // 6. Contradictory descriptor_heap,no_descriptor_heap removes descriptor_heap
        r.inspection.d3d12_crash_evidence = None;
        graphics_config::record(
            &mut r.configuration.graphics,
            "VKD3D_CONFIG",
            "descriptor_heap,no_descriptor_heap",
            "steam.launch_options",
            Selection::Configured,
        );
        let assessed_conflict = crate::advice::assess(&r, false).unwrap();
        let f_conflict = assessed_conflict
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
            .unwrap();
        assert_eq!(
            f_conflict.action.as_ref().unwrap().value,
            Some(Value::Tokens(vec!["no_descriptor_heap".into()]))
        );
    }

    #[test]
    fn stale_selector_recognizes_gsa_game_origin_on_lutris() {
        use gsa_collect::collection::{
            Launcher, Method, Observation,
            launcher_config::{EnvironmentOrder, LauncherConfiguration},
            pacing::Origin,
        };
        use gsa_core::model::FactKind;

        let mut r = crate::test_fixtures::stale_selector_example();
        r.configuration.graphics[0].origin = Some(Origin::GsaGame);
        r.integration.launcher = Launcher::Lutris;
        r.runner.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
        r.launch.launcher_configuration = Some(LauncherConfiguration {
            wine: None,
            complete: true,
            launch_unresolved: false,
            controls: vec![],
            environment_order: EnvironmentOrder::LutrisCascade,
        });
        r.evidence.observations.push(Observation {
            source: "lutris.library_index".into(),
            method: Method::Index,
            kind: FactKind::Included,
            sha256: Some("4".repeat(64)),
        });
        r.evidence.observations.push(Observation {
            source: "lutris.game".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("5".repeat(64)),
        });
        let findings = crate::advice::assess(&r, false).unwrap().findings;
        let stale = findings
            .iter()
            .find(|f| f.rule_id == "graphics.stale_dri_prime")
            .expect("stale DRI_PRIME finding for Origin::GsaGame on Lutris");
        let action = stale.action.as_ref().expect("RemoveDeclaration action");
        assert_eq!(action.operation, Operation::RemoveDeclaration);
        assert_eq!(action.target, "DRI_PRIME");
        assert!(action.instruction.contains(Origin::GsaGame.label()));
    }
}
