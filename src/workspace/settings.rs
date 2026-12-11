//! Structured display values. Presentation never upgrades a draft or an interrupted result.
use super::*;
use crate::{advice, model::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingState {
    Keep,
    Change,
    Conditional,
    Draft,
    Conflict,
    LaunchUnresolved,
    Overlap,
    Unknown,
    Observed,
    Historical,
    ImportFailed,
    Withheld,
}
impl FindingState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep",
            Self::Change => "Change suggested",
            Self::Conditional => "Conditional",
            Self::Draft => "Draft · not approved",
            Self::Conflict => "Advice conflict",
            Self::LaunchUnresolved => "Launch syntax unresolved",
            Self::Overlap => "Multiple declarations",
            Self::Unknown => "Needs evidence",
            Self::Observed => "Collected",
            Self::Historical => "Earlier session",
            Self::ImportFailed => "Import failed",
            Self::Withheld => "Advice withheld",
        }
    }
    pub fn actionable(self) -> bool {
        matches!(self, Self::Keep | Self::Change | Self::Conditional)
    }
}

/// Review order, not a prediction of performance gains or confidence.
/// High is reserved for established problems; uncertainty never qualifies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingPriority {
    High,
    Medium,
    Low,
    None,
}
impl FindingPriority {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High priority",
            Self::Medium => "Medium priority",
            Self::Low => "Low priority",
            Self::None => "Not ranked",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SuggestedChange {
    pub set_value: Option<String>,
    pub headline: String,
    pub reason: String,
    pub targets: Vec<String>,
    pub steps: Option<ManualSteps>,
}

#[derive(Clone, Debug)]
pub struct ManualSteps {
    pub instruction: String,
    pub conditions: Vec<String>,
    pub undo: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SettingView {
    pub area: SetupArea,
    pub title: String,
    pub current: String,
    pub suggested: String,
    pub state: FindingState,
    pub priority: FindingPriority,
    pub change: Option<SuggestedChange>,
    pub detail: EvidenceRow,
    pub preview: Option<DraftPreview>,
    /// Exact, allowlisted option syntax for the compact card. Never raw input.
    pub control: Option<ControlView>,
}

#[derive(Clone, Debug)]
pub struct DraftPreview {
    pub suggested: String,
    pub detail: EvidenceRow,
    pub change: SuggestedChange,
}

impl SettingView {
    pub fn current_caption(&self) -> &'static str {
        match self.state {
            FindingState::Historical => "Reported in log",
            FindingState::ImportFailed => "Import issue",
            _ => "Current",
        }
    }
    pub fn change(&self, preview: bool) -> Option<&SuggestedChange> {
        if preview && let Some(draft) = &self.preview {
            Some(&draft.change)
        } else {
            self.change.as_ref()
        }
    }

    pub fn headline(&self, preview: bool) -> &str {
        self.change(preview).map_or_else(
            || match self.state {
                FindingState::Keep => "Keep this setting",
                FindingState::Change => "Change this setting",
                FindingState::Conditional => "Check conditions before changing",
                FindingState::Conflict => "Recommendation unresolved",
                FindingState::Draft => "Advice awaiting review",
                FindingState::LaunchUnresolved => "Check launch syntax",
                FindingState::Overlap => "Compare configuration sources",
                FindingState::Unknown => "More evidence needed",
                FindingState::Withheld => "Retry assessment before changing",
                FindingState::Observed => "No change assessed",
                FindingState::Historical => "Reported in this log",
                FindingState::ImportFailed => "Log import failed",
            },
            |change| change.headline.as_str(),
        )
    }

    pub fn comparison(&self, preview: bool) -> (&str, &str) {
        if preview && let Some(draft) = &self.preview {
            ("Proposed · draft", &draft.suggested)
        } else if self.state == FindingState::LaunchUnresolved {
            ("Check", &self.suggested)
        } else if self.state == FindingState::Overlap {
            ("Configured precedence", &self.suggested)
        } else if self.state == FindingState::Observed {
            ("Assessment", &self.suggested)
        } else if self.state == FindingState::Historical {
            ("Verification", &self.suggested)
        } else if matches!(
            self.state,
            FindingState::ImportFailed | FindingState::Withheld
        ) {
            ("Next step", &self.suggested)
        } else {
            ("Recommended", &self.suggested)
        }
    }

    pub fn details(&self, preview: bool) -> &EvidenceRow {
        if preview && let Some(draft) = &self.preview {
            &draft.detail
        } else {
            &self.detail
        }
    }
}

fn compact_value(value: Option<&SettingValue>) -> String {
    match value {
        None => "Not collected".into(),
        Some(SettingValue::Unknown) => "Unknown".into(),
        Some(SettingValue::Boolean(true)) => "On".into(),
        Some(SettingValue::Boolean(false)) => "Off".into(),
        _ => setting_value(value),
    }
}

fn declaration_value(key: &str, value: &SettingValue) -> String {
    match (key, value) {
        ("cs2.saved.setting.r_low_latency", SettingValue::Integer(mode)) => match mode {
            0 => "Off (0)".into(),
            1 => "Enabled (1)".into(),
            2 => "Enabled + Boost (2)".into(),
            _ => "Unknown".into(),
        },
        _ => compact_value(Some(value)),
    }
}

pub(super) fn project(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
    groups: &[GroupView],
) -> Vec<SettingView> {
    let mut rows = super::overview::settings(report, installation, token);
    rows.extend(super::graphics::settings(report, installation, token));
    let graphics = collection::graphics_config::settings(report);
    let catalog = crate::catalog::Catalog::builtin().ok();
    project_session_log(report, installation, token, &mut rows);
    for (index, profile) in report.goverlay_profiles.iter().enumerate() {
        let title = "GOverlay · Selected profile".to_string();
        rows.push(SettingView {
            control: None,
            area: SetupArea::Launcher,
            title: title.clone(),
            current: profile.scope.label().into(),
            suggested: if finalizable(report) {
                profile.summary()
            } else {
                "Withheld".into()
            },
            state: if finalizable(report) {
                FindingState::Observed
            } else {
                FindingState::Withheld
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            detail: EvidenceRow {
                id: format!("{}:{}:goverlay-profile:{index}", installation.key, token.0),
                title,
                facts: profile.facts(None),
            },
        });
    }
    for overlap in collection::environment::overlaps(report) {
        let usable = finalizable(report);
        let title = format!(
            "{} · Configuration overlap",
            match overlap.key {
                EnvironmentKey::UseWined3d => "WineD3D",
                EnvironmentKey::Vkd3dLowLatency => "Low latency",
                EnvironmentKey::LowLatencyOffset => "Latency offset",
                EnvironmentKey::CompatConfig => "Proton compatibility flags",
            }
        );
        let suggested = if !usable {
            "Withheld".into()
        } else {
            overlap
                .configured
                .clone()
                .unwrap_or_else(|| "Unresolved".into())
        };
        let mut facts = overlap.declarations.clone();
        facts.push(format!(
            "Option: {}",
            collection::environment::name(overlap.key)
        ));
        let non_steam_launcher = report.launcher_configuration.is_some();
        if non_steam_launcher {
            facts.push("Only collected launcher configuration layers are compared. Different values are a configuration mismatch, not proof of a runtime conflict or a performance problem.".into());
            if let Some(cfg) = &report.launcher_configuration {
                facts.push(format!(
                    "{}\n{}",
                    cfg.environment_order.description(),
                    cfg.environment_order.reference()
                ));
            }
        } else {
            facts.push("Only collected Steam/GOverlay declarations are compared. Different values are a configuration mismatch, not proof of a runtime conflict or a performance problem.".into());
            facts.push("GOverlay's enabled saved exports follow prefix assignments; an explicit inner env assignment follows those exports. Precedence is shown only for a resolved chain matching the collected result.\nhttps://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr".into());
        }
        let mut control = super::cards::environment(
            report,
            collection::environment::name(overlap.key),
            overlap.configured.as_ref().and_then(|_| {
                report
                    .facts
                    .environment
                    .get(&overlap.key)
                    .and_then(|f| f.value.as_ref())
                    .and_then(super::cards::scalar)
            }),
            overlap
                .configured
                .as_ref()
                .and_then(|_| report.setting_sources.get(&overlap.key).map(String::as_str)),
        );
        if let Some(control) = &mut control {
            control.note = Some(match (non_steam_launcher, overlap.matching) {
                (true, Some(true)) => "Same value in multiple launcher configuration layers",
                (true, Some(false)) => "Launcher configuration layers contain different values",
                (false, Some(true)) => "Same value in Steam and GOverlay",
                (false, Some(false)) => "Steam and GOverlay contain different values",
                (_, None) => "Some saved values could not be understood",
            });
        }
        rows.push(SettingView {
            control,
            area: SetupArea::Launcher, title: title.clone(), current: overlap.declarations.join("\n"), suggested,
            state: if usable { FindingState::Overlap } else { FindingState::Withheld },
            priority: if !usable { FindingPriority::None } else { match overlap.matching { Some(false) => FindingPriority::Medium, Some(true) => FindingPriority::Low, None => FindingPriority::None } },
            change: usable.then(|| SuggestedChange { set_value: None, headline: overlap.guidance, reason: if overlap.configured.is_some() { "This describes the collected configuration order. It does not recommend enabling or disabling the option. Save the original declarations before editing, keep the intended value in your chosen source, then reassess." } else { "Declarations are retained, but GSA cannot establish which value takes precedence. No tuning value is recommended." }.into(), targets: vec![], steps: None }),
            detail: EvidenceRow { id: format!("{}:{}:overlap:{}", installation.key, token.0, collection::environment::name(overlap.key)), title, facts }, preview: None,
        });
    }
    if let Some(assignments) = collection::launch_assignment_issue(report) {
        let state = if finalizable(report) {
            FindingState::LaunchUnresolved
        } else {
            FindingState::Withheld
        };
        rows.push(SettingView {
            control: None,
            area: SetupArea::Launcher,
            title: "Launch options · Environment placement".into(),
            current: "Assignment after wrapper".into(),
            suggested: if state == FindingState::Withheld { "Withheld" } else { "Assignment before wrapper" }.into(),
            state, priority: priority(state, None), preview: None,
            change: finalizable(report).then(|| SuggestedChange {
                set_value: None,
                headline: "Check assignment placement".into(),
                reason: collection::ASSIGNMENT_REASON.into(),
                targets: assignments.clone(),
                steps: Some(ManualSteps {
                    instruction: collection::ASSIGNMENT_FIX.into(),
                    conditions: vec!["Save a copy of your current launch options. Check whether GOverlay already stores the same setting before removing a duplicate.".into()],
                    undo: Some("Restore your saved launch options to undo this edit.".into()),
                }),
            }),
            detail: EvidenceRow {
                id: format!("{}:{}:launch-assignment", installation.key, token.0),
                title: "Launch options · Environment placement".into(),
                facts: vec![
                    format!("Recognized declarations in the unresolved command: {}", if assignments.is_empty() { "Names and values withheld".into() } else { assignments.join(", ") }),
                    "These are declarations in an unresolved command, not confirmed environment settings. Any saved wrapper declarations are shown separately; their precedence is unresolved.".into(),
                    "Steam assignment syntax: NAME=value %command%, or NAME=value wrapper %command%. No env command is required.\nhttps://github.com/ValveSoftware/Proton#runtime-config-options".into(),
                    "Source: C006\nhttps://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr\nRevision: 1e7284a695bc3e6097b37f4d10edc52515f72d27".into(),
                ],
            },
        });
    }
    for (index, setting) in report.settings.iter().enumerate() {
        let id = format!("{}:{}:setting:{index}", installation.key, token.0);
        let Some((group, detail)) = groups.iter().find_map(|group| {
            group
                .findings
                .iter()
                .find(|row| row.id == id)
                .map(|row| (group, row))
        }) else {
            continue;
        };
        let unresolved = collection::unresolved_launch_setting(report, setting);
        let current = if unresolved {
            let declarations = collection::environment::declarations(
                report,
                collection::environment::setting_key(setting.setting),
            );
            match declarations.first().map(|(_, value)| *value) {
                Some(value)
                    if *value != SettingValue::Unknown
                        && declarations.iter().all(|(_, v)| *v == value) =>
                {
                    format!("{} · declared", compact_value(Some(value)))
                }
                Some(_) if declarations.len() > 1 => "Values differ or are unknown".into(),
                _ => "Launch options unresolved".into(),
            }
        } else if setting.configured.value.is_none()
            && collection::environment::unset_in_selected_sources(
                report,
                collection::environment::setting_key(setting.setting),
            )
        {
            collection::environment::unset_label(
                report,
                collection::environment::setting_key(setting.setting),
            )
            .into()
        } else {
            compact_value(setting.configured.value.as_ref())
        };
        let (state, suggested) = if !finalizable(report) {
            (FindingState::Withheld, "Withheld".into())
        } else if unresolved {
            (FindingState::Unknown, "Check launch options".into())
        } else if setting.review_status == ReviewStatus::Draft || setting.review.is_none() {
            (FindingState::Draft, "Pending review".into())
        } else if setting
            .resolution
            .as_ref()
            .is_some_and(|r| r.outcome == ResolutionOutcome::Conflict)
        {
            (FindingState::Conflict, "Not established".into())
        } else {
            match setting.recommendation {
                Recommendation::KeepConfigured => (FindingState::Keep, current.clone()),
                Recommendation::KeepDefault => (
                    FindingState::Keep,
                    compact_value(setting.documented_default.as_ref()),
                ),
                Recommendation::ReviewManualDisable => {
                    (FindingState::Conditional, "Review disabling".into())
                }
                Recommendation::InsufficientBasis => {
                    (FindingState::Unknown, "Not established".into())
                }
            }
        };
        let mut detail = detail.clone();
        // Source text comes only from the embedded catalog, not captured free text.
        if let Some(catalog) = &catalog {
            for source in catalog
                .sources
                .iter()
                .filter(|s| setting.sources.contains(&s.id))
            {
                detail.facts.push(format!(
                    "Source: {}\n{}\nRevision: {}",
                    source.id, source.url, source.revision
                ));
            }
        }
        let mut control = super::cards::core_control(report, setting);
        if state == FindingState::Keep {
            let value = if setting.recommendation == Recommendation::KeepDefault {
                setting.documented_default.as_ref()
            } else {
                setting.configured.value.as_ref()
            };
            control.recommended = value.and_then(super::cards::scalar).map(|value| {
                if setting.configured.value.is_none() {
                    format!("Keep the default · {}={value}", control.name)
                } else {
                    format!("Keep {}={value}", control.name)
                }
            });
        } else if state == FindingState::Conditional {
            control.recommended = Some(format!("Consider {}=0 · check conditions", control.name));
        }
        rows.push(SettingView {
            control: Some(control),
            area: group.area,
            title: collection::environment::check_label(setting).into(),
            current,
            suggested,
            state,
            priority: priority(state, None),
            change: (state == FindingState::Conditional).then(|| SuggestedChange {
                set_value: None,
                headline: "Review disabling this option".into(),
                reason: "Check applicability before changing the configured value.".into(),
                targets: vec![detail.title.clone()],
                steps: None,
            }),
            detail,
            preview: None,
        });
    }

    for (area, declarations) in [
        (SetupArea::Game, &report.game_declarations),
        (SetupArea::Launcher, &report.configured_tools),
    ] {
        for (index, (key, value)) in declarations.iter().enumerate() {
            if key.starts_with("launch.misplaced.") {
                continue;
            }
            let legacy_pacing = key
                .strip_prefix("mangohud.")
                .or_else(|| key.strip_prefix("dxvk."));
            if legacy_pacing.is_some_and(|key| {
                report
                    .pacing
                    .iter()
                    .flat_map(|layer| &layer.declarations)
                    .any(|declaration| declaration.option.key() == key)
            }) {
                continue;
            }
            // The advice card already includes this collected value.
            if key == "cs2.saved.setting.r_low_latency"
                && report.advice.as_ref().is_some_and(|a| {
                    a.findings
                        .iter()
                        .any(|f| f.rule_id == "cs2.in_game_low_latency")
                })
            {
                continue;
            }
            let title = match key.as_str() {
                "mangohud.fps_limit" => "MangoHud · Frame limit",
                "mangohud.vsync" => "MangoHud · Vulkan vertical sync",
                "mangohud.gl_vsync" => "MangoHud · OpenGL vertical sync",
                "mangohud.launcher_requested" => "MangoHud overlay",
                "gamemode.launcher_requested" => "GameMode",
                "gamescope.launcher_requested" => "Gamescope compositor",
                "dxvk.dxgi.maxFrameLatency" => "DXVK · Maximum frame latency",
                "dxvk.dxgi.maxFrameRate" => "DXVK · Frame limit",
                "dxvk.dxgi.syncInterval" => "DXVK · Sync interval",
                "cs2.saved.setting.r_low_latency" => "CS2 · Low latency",
                "cs2.saved.setting.mat_vsync" => "CS2 · Vertical sync",
                "cs2.saved.setting.fullscreen" => "CS2 · Fullscreen",
                "cs2.saved.setting.defaultres" => "CS2 · Resolution width",
                "cs2.saved.setting.defaultresheight" => "CS2 · Resolution height",
                "cs2.saved.setting.refreshrate_numerator" => "CS2 · Refresh rate numerator",
                "cs2.saved.setting.refreshrate_denominator" => "CS2 · Refresh rate denominator",
                "cs2.saved.vendorid" => "CS2 · Saved GPU vendor ID",
                "cs2.saved.deviceid" => "CS2 · Saved GPU device ID",
                _ => declaration_name(key),
            };
            let current = declaration_value(key, value);
            let control = key
                .strip_prefix("goverlay.fgmod.export.")
                .and_then(|key| {
                    super::cards::environment(report, key, super::cards::scalar(value), None)
                })
                .map(|mut control| {
                    control.note = Some("Saved script declaration · runtime effect unverified");
                    control
                });
            rows.push(SettingView {
            control,
                area, title: title.into(), current: current.clone(), suggested: "Not assessed".into(), state: FindingState::Observed,
                preview: None, priority: FindingPriority::None, change: None,
                detail: EvidenceRow {
                    id: format!("{}:{}:{area:?}:declaration:{index}", installation.key, token.0),
                    title: title.into(), facts: vec![format!("Collected value: {current}"), "Saved configuration does not establish runtime use. No recommendation was made for this declaration.".into()],
                },
            });
        }
    }
    for setting in collection::pacing::settings(&report.pacing) {
        let state = if !finalizable(report) {
            FindingState::Withheld
        } else if setting.uncertain {
            FindingState::Unknown
        } else {
            FindingState::Observed
        };
        let control = super::cards::environment(
            report,
            setting.option.key(),
            setting.literal,
            setting.origin.map(collection::pacing::Origin::id),
        )
        .map(|mut control| {
            control.note = setting.note;
            control
        });
        rows.push(SettingView {
            control,
            area: if ["dxgi.", "d3d9.", "dxvk.", "DXVK_", "VKD3D_"]
                .iter()
                .any(|prefix| setting.option.key().starts_with(prefix))
            {
                SetupArea::Graphics
            } else {
                SetupArea::Launcher
            },
            title: setting.option.title().into(),
            current: setting.current,
            suggested: if state == FindingState::Withheld {
                "Withheld"
            } else {
                "Not assessed"
            }
            .into(),
            state,
            priority: FindingPriority::None,
            change: None,
            preview: None,
            detail: EvidenceRow {
                id: format!(
                    "{}:{}:pacing:{}",
                    installation.key,
                    token.0,
                    setting.option.key()
                ),
                title: setting.option.title().into(),
                facts: setting.facts,
            },
        });
    }
    for (invocation_index, invocation) in report.launch_chain.gamescope.iter().enumerate() {
        for kind in collection::GamescopeLimitKind::ALL {
            let value = invocation.last_limit(kind);
            let current = kind.configured_value(value);
            let title = if report.launch_chain.gamescope.len() == 1 {
                format!("Gamescope · {}", kind.label())
            } else {
                format!("Gamescope {} · {}", invocation_index + 1, kind.label())
            };
            let facts = invocation.limit_facts(kind);
            let state = if !finalizable(report) {
                FindingState::Withheld
            } else if value.is_none()
                || report.launch_chain.status != collection::ChainStatus::Supported
            {
                FindingState::Unknown
            } else {
                FindingState::Observed
            };
            rows.push(SettingView {
                control: None,
                area: SetupArea::Launcher,
                title: title.clone(),
                current,
                suggested: if state == FindingState::Withheld {
                    "Withheld"
                } else {
                    "Not assessed"
                }
                .into(),
                state,
                priority: FindingPriority::None,
                change: None,
                detail: EvidenceRow {
                    id: format!(
                        "{}:{}:gamescope:{invocation_index}:{}",
                        installation.key,
                        token.0,
                        kind.argument()
                    ),
                    title,
                    facts,
                },
                preview: None,
            });
        }
    }
    if let Some(advice) = &report.advice {
        let preview = finalizable(report)
            .then(|| advice::review_preview(report))
            .flatten();
        let (sources, public_prose) = advice::display_metadata(report);
        let display_text = |value: &str| {
            if public_prose.iter().any(|known| known == value) {
                value.to_owned()
            } else {
                public_text(value)
            }
        };
        for (index, finding) in advice.findings.iter().enumerate() {
            let wrapper_edit = advice::steam_wrappers::Edit::from_capture(report, &finding.rule_id);
            let default_check = advice::defaults::Check::from_rule(&finding.rule_id);
            let saved_option = default_check.and_then(|check| {
                report
                    .proton_configuration
                    .iter()
                    .find(|d| d.key == check.key())
            });
            let (area, title, target) = match finding.rule_id.as_str() {
                advice::steam_wrappers::PLACEMENT => (
                    SetupArea::Launcher,
                    "Steam wrapper placement",
                    "steam.wrapper_position",
                ),
                advice::steam_wrappers::OVERLAY => (
                    SetupArea::Launcher,
                    "MangoHud with Gamescope",
                    "gamescope.overlay",
                ),
                "cyberpunk.frame_generation_gpu" => (
                    SetupArea::Game,
                    "Cyberpunk 2077 · Frame generation",
                    finding
                        .action
                        .as_ref()
                        .map_or("FrameGeneration", |a| a.target.as_str()),
                ),
                "graphics.stale_dri_prime" => {
                    (SetupArea::Graphics, "Mesa GPU selection", "DRI_PRIME")
                }
                "graphics.stale_mesa_device" => (
                    SetupArea::Graphics,
                    "Mesa Vulkan GPU selection",
                    "MESA_VK_DEVICE_SELECT",
                ),
                "cpu.gamemode_ananicy_priority" => (
                    SetupArea::System,
                    "GameMode · Priority overlap",
                    "gamemoderun",
                ),
                "cpu.gamemode_power_profile" => (
                    SetupArea::System,
                    "GameMode · Power-policy overlap",
                    "gamemoderun",
                ),
                "cpu.gamemode_falcond" => (
                    SetupArea::System,
                    "GameMode · falcond overlap",
                    "gamemoderun",
                ),
                "cs2.in_game_low_latency" => (
                    SetupArea::Game,
                    "CS2 · Low latency",
                    "cs2.saved.setting.r_low_latency",
                ),
                "cs2.native_proton_declarations" => {
                    (SetupArea::Launcher, "Native game · Proton declarations", "")
                }
                "cachyos.legacy_nvapi_toggle" => (
                    SetupArea::Runner,
                    "Legacy NVAPI toggle",
                    "PROTON_ENABLE_NVAPI",
                ),
                "sm2.upload_heap_trial" => (
                    SetupArea::Graphics,
                    "Space Marine 2 · VKD3D context",
                    "VKD3D_CONFIG",
                ),
                "graphics.mesa_shader_cache" => (
                    SetupArea::Graphics,
                    "Mesa disk shader cache",
                    "MESA_SHADER_CACHE_DISABLE",
                ),
                "graphics.vkd3d_shader_cache" => (
                    SetupArea::Graphics,
                    "VKD3D shader cache",
                    "VKD3D_SHADER_CACHE_PATH",
                ),
                "graphics.vkd3d_descriptor_heap" => {
                    (SetupArea::Graphics, "VKD3D descriptor heap", "VKD3D_CONFIG")
                }
                "graphics.mesa_software_rendering" => (
                    SetupArea::Graphics,
                    "Mesa OpenGL software rendering",
                    "LIBGL_ALWAYS_SOFTWARE",
                ),
                "space_marine_2.frame_generation_pacing" => (
                    SetupArea::Graphics,
                    "Frame generation and D3D12 pacing",
                    "PROTON_VKD3D_LOWLATENCY",
                ),
                "graphics.wined3d_low_latency" => (
                    SetupArea::Graphics,
                    "WineD3D · Low-latency selection",
                    "PROTON_USE_WINED3D",
                ),
                "graphics.vulkan_driver_filter" => (
                    SetupArea::Graphics,
                    "Vulkan driver filter",
                    "VK_LOADER_DRIVERS_DISABLE",
                ),
                other if advice::proactive::is_proactive_rule(other) => {
                    let (title, default_target) =
                        advice::proactive::rule_target_name(other).unwrap();
                    let area = if other.starts_with("graphics.") {
                        SetupArea::Graphics
                    } else if other.starts_with("cpu.") {
                        SetupArea::System
                    } else {
                        SetupArea::Runner
                    };
                    let target = finding
                        .action
                        .as_ref()
                        .map(|a| a.target.as_str())
                        .unwrap_or(default_target);
                    (area, title, target)
                }
                _ => default_check.map_or(
                    (SetupArea::Game, "Unmapped advice finding", ""),
                    |check| {
                        (
                            if check == advice::defaults::Check::Renderer {
                                SetupArea::Graphics
                            } else {
                                SetupArea::Runner
                            },
                            check.title(),
                            check.key().name(),
                        )
                    },
                ),
            };
            let graphics_setting = graphics.iter().find(|s| s.key.name() == target);
            let cache_default = finding.rule_id == "graphics.vkd3d_shader_cache"
                && finding
                    .action
                    .as_ref()
                    .is_some_and(|a| a.operation == advice::Operation::Keep);
            let core_key = match finding.rule_id.as_str() {
                "graphics.wined3d_low_latency" => Some(EnvironmentKey::UseWined3d),
                "space_marine_2.frame_generation_pacing" => Some(EnvironmentKey::Vkd3dLowLatency),
                _ => None,
            };
            let core_value = core_key
                .and_then(|k| report.facts.environment.get(&k))
                .and_then(|f| f.value.as_ref());
            let current = if let Some(edit) = wrapper_edit {
                edit.current()
            } else if finding.rule_id == "cyberpunk.frame_generation_gpu" {
                collection::cyberpunk::saved(report)
                    .and_then(|s| s.value_for(target))
                    .unwrap_or("Not collected")
                    .into()
            } else if default_check.is_some() {
                match saved_option {
                    Some(d) => d
                        .value
                        .as_deref()
                        .and_then(collection::proton_config::literal)
                        .unwrap_or("Unrecognized value")
                        .into(),
                    None => "Unset in launch settings".into(),
                }
            } else if let Some(keys) = finding
                .action
                .as_ref()
                .filter(|a| {
                    a.operation == advice::Operation::RemoveDeclaration
                        && finding.rule_id != "cs2.native_proton_declarations"
                })
                .and_then(|a| a.value.as_ref())
                .and_then(|v| match v {
                    advice::Value::Tokens(tokens) if !tokens.is_empty() => Some(tokens.as_slice()),
                    _ => None,
                })
            {
                multi_target_current(report, &graphics, keys)
                    .unwrap_or_else(|| "Unset in launch settings".into())
            } else if finding.rule_id == "cpu.power_wrapper" {
                match target {
                    "game-performance"
                        if report
                            .launch_chain
                            .wrappers
                            .contains(&collection::Wrapper::GamePerformance) =>
                    {
                        "game-performance".into()
                    }
                    "game-performance"
                        if collection::environment::goverlay_game_performance_enabled(report) =>
                    {
                        "game-performance (GOverlay)".into()
                    }
                    "gamemoderun"
                        if report
                            .launch_chain
                            .wrappers
                            .contains(&collection::Wrapper::Gamemode) =>
                    {
                        "gamemoderun".into()
                    }
                    "launcher.gamemode"
                        if report.launcher_configuration.as_ref().is_some_and(|c| {
                            c.controls
                                .iter()
                                .rev()
                                .find(|ctrl| {
                                    ctrl.key
                                        == collection::launcher_config::LauncherControl::GameMode
                                })
                                .and_then(|ctrl| ctrl.value)
                                == Some(true)
                        }) =>
                    {
                        "On".into()
                    }
                    _ => "Unset in launch settings".into(),
                }
            } else if cache_default
                || (finding.rule_id == "graphics.vkd3d_descriptor_heap"
                    && graphics_setting.is_none())
                || (advice::proactive::is_proactive_rule(&finding.rule_id)
                    && graphics_setting.is_none()
                    && !report
                        .advice_context
                        .as_ref()
                        .is_some_and(|c| c.environment.contains_key(target))
                    && !report.proton_configuration.iter().any(|d| {
                        d.key.name() == target
                            && !matches!(
                                d.selection,
                                collection::pacing::Selection::Disabled
                                    | collection::pacing::Selection::Bypassed
                            )
                    }))
            {
                "Unset in launch settings".into()
            } else if core_key.is_some() {
                compact_value(core_value)
            } else if finding.rule_id == "cpu.gamemode_ananicy_priority" {
                collection::controllers::priority_comparison(report).map_or_else(
                    || "Not established".into(),
                    |(renice, values)| {
                        format!(
                            "GameMode nice=-{renice} · ananicy nice={}",
                            values
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    },
                )
            } else if finding.rule_id == "cpu.gamemode_power_profile" {
                "desiredgov=performance · game-performance requested".into()
            } else if finding.rule_id == "cpu.gamemode_falcond" {
                "gamemoderun · falcond performance_mode=true".into()
            } else if let Some(setting) = graphics_setting {
                setting
                    .value
                    .clone()
                    .unwrap_or_else(|| "Unsupported value".into())
            } else if finding.rule_id == "cs2.native_proton_declarations" {
                let keys = advice::native_keys(
                    report,
                    report
                        .advice_context
                        .as_ref()
                        .unwrap_or(&advice::Context::default()),
                );
                match keys.len() {
                    0 => "Not collected".into(),
                    1 => "1 declaration".into(),
                    n => format!("{n} declarations"),
                }
            } else if let Some(value) = report.game_declarations.get(target) {
                declaration_value(target, value)
            } else {
                report
                    .advice_context
                    .as_ref()
                    .and_then(|c| c.environment.get(target))
                    .map(|d| advice_value(&d.value))
                    .or_else(|| {
                        report
                            .configured_tools
                            .get(&format!("goverlay.fgmod.export.{target}"))
                            .map(|v| compact_value(Some(v)))
                    })
                    .unwrap_or_else(|| "Not collected".into())
            };
            let state =
                if !finalizable(report) || finding.status == advice::Status::CollectionIncomplete {
                    FindingState::Withheld
                } else {
                    match finding.status {
                        advice::Status::Draft => FindingState::Draft,
                        advice::Status::NeedsEvidence => FindingState::Unknown,
                        advice::Status::Recommended | advice::Status::Conditional
                            if finding.review.is_some() && finding.action.is_some() =>
                        {
                            if finding
                                .action
                                .as_ref()
                                .is_some_and(|a| a.operation == advice::Operation::Keep)
                            {
                                FindingState::Keep
                            } else if finding.status == advice::Status::Conditional {
                                FindingState::Conditional
                            } else {
                                FindingState::Change
                            }
                        }
                        _ => FindingState::Draft,
                    }
                };
            let action = finding.action.as_ref().filter(|_| state.actionable());
            let suggested = action.map_or_else(
                || {
                    match state {
                        FindingState::Draft => "Pending review",
                        FindingState::Withheld => "Withheld",
                        _ => "Not established",
                    }
                    .into()
                },
                |a| {
                    if let Some(edit) = wrapper_edit {
                        edit.suggested().into()
                    } else if (default_check.is_some() || cache_default)
                        && matches!(
                            a.operation,
                            advice::Operation::Keep | advice::Operation::RemoveDeclaration
                        )
                    {
                        "Leave unset".into()
                    } else {
                        suggested_value(a)
                    }
                },
            );
            let mut facts = vec![
                format!("Status: {}", state.label()),
                format!("Current: {current}"),
                format!("Recommended: {suggested}"),
                format!("Rule version: {}", finding.rule_version),
            ];
            if let Some(setting) = graphics_setting {
                facts.extend(setting.facts.clone());
            }
            if finding.review.is_none() {
                facts.push("Draft rule. Source and applicability review is still required.".into());
            }
            if state == FindingState::Withheld {
                facts.push("Advice from this attempt is withheld. Retry after collection can finish safely.".into());
            } else {
                facts.push(format!("Why: {}", display_text(&finding.rationale)));
                for (prefix, values) in [
                    ("Evidence", &finding.basis),
                    ("Missing", &finding.missing),
                    ("Limit", &finding.limitations),
                ] {
                    for value in values {
                        facts.push(format!("{prefix}: {}", display_text(value)));
                    }
                }
                if let Some(action) = action {
                    let label = if action.operation == advice::Operation::Keep {
                        "Recommended setup"
                    } else {
                        "Manual change"
                    };
                    facts.push(format!("{label}: {}", display_text(&action.instruction)));
                    for condition in &action.conditions {
                        facts.push(format!("Condition: {}", display_text(condition)));
                    }
                    if let Some(undo) = &action.rollback {
                        facts.push(format!("Undo: {}", display_text(undo)));
                    }
                }
            }
            // Only known public source records can become UI text. No captured URLs.
            for source in sources.iter().filter(|s| finding.sources.contains(&s.id)) {
                facts.push(format!(
                    "Source: {}\n{}\nRevision: {}\nScope: {}",
                    source.id, source.url, source.revision, source.scope
                ));
            }
            // Recreate background reports from the catalog, never captured text.
            if finalizable(report)
                && let Some(current) = preview.as_ref().and_then(|p| {
                    p.findings.iter().find(|f| {
                        f.rule_id == finding.rule_id && f.rule_version == finding.rule_version
                    })
                })
            {
                for case in &current.related_cases {
                    facts.push(format!(
                        "Related report ({}): {}",
                        case.source,
                        public_text(&case.outcome)
                    ));
                }
            }
            let detail = EvidenceRow {
                id: format!("{}:{}:advice:{index}", installation.key, token.0),
                title: title.into(),
                facts,
            };
            let draft = preview.as_ref()
                .and_then(|p| p.findings.iter().find(|f| f.rule_id == finding.rule_id
                    && f.rule_version == finding.rule_version && f.status == advice::Status::Draft))
                .filter(|_| state == FindingState::Draft)
                .and_then(|f| f.proposed_action.as_ref().map(|action| (f, action)))
                .map(|(_, action)| {
                    let suggested = suggested_value(action);
                    let mut detail = detail.clone();
                    detail.facts.insert(0, "Draft preview only. This proposal has not been approved and changes nothing automatically.".into());
                    detail.facts.push(format!("Proposed value: {suggested}"));
                    // These strings come from the embedded evaluator above,
                    // not the untrusted captured proposed_action field.
                    detail.facts.push(format!("Proposed manual change: {}", action.instruction));
                    for condition in &action.conditions {
                        detail.facts.push(format!("Condition: {condition}"));
                    }
                    if let Some(undo) = &action.rollback {
                        detail.facts.push(format!("Undo: {undo}"));
                    }
                    if let Some(value) = &action.value {
                        detail.facts.push(format!("Target: {} · {}", action.target, advice_value(value)));
                    }
                    DraftPreview { suggested, detail, change: change_summary(report, action, &finding.rule_id, &str::to_owned) }
                });
            let declaration = report
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(target));
            let mut control = super::cards::environment(
                report,
                target,
                declaration
                    .and_then(|d| super::cards::advice_literal(&d.value))
                    .or_else(|| core_value.and_then(super::cards::scalar))
                    .or_else(|| {
                        report
                            .configured_tools
                            .get(&format!("goverlay.fgmod.export.{target}"))
                            .and_then(super::cards::scalar)
                    }),
                declaration.map(|d| d.source.as_str()).or_else(|| {
                    core_key
                        .and_then(|k| report.setting_sources.get(&k))
                        .map(String::as_str)
                }),
            );
            if let Some(control) = &mut control {
                if core_key == Some(EnvironmentKey::UseWined3d) && finalizable(report) {
                    control.context = Some("WineD3D request skips VKD3D selection".into());
                    control.description = "This runner's WineD3D option also skips installation of the requested DirectX 12 component.";
                }
                if declaration.is_none()
                    && graphics_setting.is_none()
                    && core_key.is_none()
                    && control.value.is_some()
                {
                    control.note = Some("Saved script declaration · runtime effect unverified");
                }
                control.recommended = action.map(|action| match action.operation {
                    advice::Operation::RemoveDeclaration => {
                        if matches!(control.name, "DRI_PRIME" | "MESA_VK_DEVICE_SELECT") {
                            format!(
                                "Remove {} · only if this GPU is no longer used",
                                control.name
                            )
                        } else if control.name == "VKD3D_SHADER_CACHE_PATH" {
                            "Remove VKD3D_SHADER_CACHE_PATH=0 · if disabling this cache was unintended".into()
                        } else if control.name == "VKD3D_CONFIG" {
                            "Remove VKD3D_CONFIG=descriptor_heap".into()
                        } else if control.name == "VK_LOADER_DRIVERS_DISABLE" {
                            "Remove VK_LOADER_DRIVERS_DISABLE='*' · if disabling all drivers was unintended".into()
                        } else {
                            format!("Remove {} · check wrapper use first", control.name)
                        }
                    }
                    advice::Operation::Keep => {
                        if control.value.is_some() {
                            format!("Keep {}", control.assignment())
                        } else {
                            format!("Keep {} unset", control.name)
                        }
                    }
                    advice::Operation::Set => action
                        .value
                        .as_ref()
                        .and_then(super::cards::advice_literal)
                        .map(|v| {
                            let condition = match control.name {
                                "PROTON_VKD3D_LOWLATENCY" => " · to keep frame generation",
                                "MESA_SHADER_CACHE_DISABLE" => {
                                    " · for Mesa games, if disabling the cache was unintended"
                                }
                                "LIBGL_ALWAYS_SOFTWARE" => {
                                    " · for Mesa OpenGL, if hardware rendering is intended"
                                }
                                "PROTON_USE_WINED3D" => " · if the low-latency D3D12 path is intended",
                                "VKD3D_CONFIG" => " · for DirectX 12 via VKD3D-Proton",
                                _ => "",
                            };
                            format!("Set {}={v}{condition}", control.name)
                        })
                        .unwrap_or_else(|| "Check the change steps".into()),
                    advice::Operation::Trial => {
                        "Older trial proposal · reassess for current guidance".into()
                    }
                });
            }
            if let Some(check) = default_check {
                control = Some(ControlView {
                    name: check.key().name(),
                    value: saved_option
                        .and_then(|d| d.value.as_deref())
                        .and_then(collection::proton_config::literal)
                        .map(str::to_owned),
                    location: Some(
                        saved_option
                            .and_then(|d| d.origin)
                            .map_or("Selected launch settings", |o| o.label()),
                    ),
                    description: check.key().description(),
                    context: None,
                    note: (state == FindingState::Keep)
                        .then_some("Unset in the selected launch settings"),
                    recommended: action.map(|_| suggested.clone()),
                });
            } else if cache_default {
                let key = collection::graphics_config::Key::Vkd3dCache;
                control = Some(ControlView {
                    name: key.name(),
                    value: None,
                    description: key.description(),
                    context: None,
                    location: Some("Selected launch settings"),
                    note: Some("Unset in the selected launch settings"),
                    recommended: action.map(|_| suggested.clone()),
                });
            } else if finding.rule_id == "graphics.vkd3d_descriptor_heap" && control.is_none() {
                let key = collection::graphics_config::Key::Vkd3dConfig;
                let recommended = action.map(|action| match action.operation {
                    advice::Operation::Set => action
                        .value
                        .as_ref()
                        .and_then(super::cards::advice_literal)
                        .map(|v| format!("Set VKD3D_CONFIG={v} · for DirectX 12 via VKD3D-Proton"))
                        .unwrap_or_else(|| suggested.clone()),
                    advice::Operation::Keep => "Leave VKD3D_CONFIG unset".into(),
                    _ => suggested.clone(),
                });
                control = Some(ControlView {
                    name: key.name(),
                    value: None,
                    description: key.description(),
                    context: None,
                    location: Some("Selected launch settings"),
                    note: Some("Unset in the selected launch settings"),
                    recommended,
                });
            } else if advice::proactive::is_proactive_rule(&finding.rule_id) && control.is_none() {
                if let Some(pkey) = collection::proton_config::Key::from_name(target) {
                    let saved_val = report
                        .proton_configuration
                        .iter()
                        .rev()
                        .find(|d| {
                            d.key == pkey
                                && !matches!(
                                    d.selection,
                                    collection::pacing::Selection::Disabled
                                        | collection::pacing::Selection::Bypassed
                                )
                        })
                        .and_then(|d| d.value.as_deref())
                        .and_then(collection::proton_config::literal)
                        .map(str::to_owned);
                    let recommended = action.map(|act| match act.operation {
                        advice::Operation::Set => act
                            .value
                            .as_ref()
                            .and_then(super::cards::advice_literal)
                            .map(|v| format!("Set {}={v}", pkey.name()))
                            .unwrap_or_else(|| suggested.clone()),
                        advice::Operation::RemoveDeclaration => {
                            format!("Remove {}", pkey.name())
                        }
                        advice::Operation::Keep => {
                            if let Some(v) = &saved_val {
                                format!("Keep {}={v}", pkey.name())
                            } else {
                                format!("Keep {} unset", pkey.name())
                            }
                        }
                        advice::Operation::Trial => suggested.clone(),
                    });
                    control = Some(ControlView {
                        name: pkey.name(),
                        value: saved_val.clone(),
                        description: pkey.description(),
                        context: None,
                        location: Some("Selected launch settings"),
                        note: saved_val
                            .is_none()
                            .then_some("Unset in the selected launch settings"),
                        recommended,
                    });
                } else if let Some(gkey) = collection::graphics_config::Key::from_name(target) {
                    let recommended = action.map(|act| match act.operation {
                        advice::Operation::Set => act
                            .value
                            .as_ref()
                            .and_then(super::cards::advice_literal)
                            .map(|v| format!("Set {}={v}", gkey.name()))
                            .unwrap_or_else(|| suggested.clone()),
                        advice::Operation::RemoveDeclaration => {
                            format!("Remove {}", gkey.name())
                        }
                        advice::Operation::Keep => format!("Keep {}", gkey.name()),
                        advice::Operation::Trial => suggested.clone(),
                    });
                    control = Some(ControlView {
                        name: gkey.name(),
                        value: None,
                        description: gkey.description(),
                        context: None,
                        location: Some("Selected launch settings"),
                        note: Some("Unset in the selected launch settings"),
                        recommended,
                    });
                }
            }
            rows.push(SettingView {
                control,
                area,
                title: title.into(),
                current,
                suggested,
                state,
                priority: if state == FindingState::Conditional
                    && action.is_some_and(|act| {
                        (matches!(
                            finding.rule_id.as_str(),
                            "proton.dlss_upgrade"
                                | "proton.fsr4_upgrade"
                                | "proton.optiscaler_anticheat"
                        ) && !report.anti_cheat_hints.is_empty()
                            && act.operation == advice::Operation::RemoveDeclaration)
                            || (finding.rule_id == "proton.ntsync"
                                && act.operation == advice::Operation::RemoveDeclaration
                                && (act.target == "PROTON_NO_NTSYNC"
                                    || report
                                        .system
                                        .host_capabilities
                                        .as_ref()
                                        .is_some_and(|c| !c.ntsync_device)))
                    }) {
                    FindingPriority::High
                } else if (matches!(
                    finding.rule_id.as_str(),
                    "cpu.gamemode_ananicy_priority"
                        | "cpu.gamemode_power_profile"
                        | "cpu.gamemode_falcond"
                        | "graphics.vkd3d_shader_cache"
                        | "graphics.vkd3d_descriptor_heap"
                        | "graphics.vulkan_driver_filter"
                        | "graphics.stale_dri_prime"
                        | "graphics.stale_mesa_device"
                        | "proton.renderer_default"
                        | "proton.fsync_default"
                ) || advice::proactive::is_proactive_rule(&finding.rule_id))
                    && state == FindingState::Conditional
                {
                    FindingPriority::Medium
                } else {
                    priority(state, action)
                },
                change: action
                    .map(|action| change_summary(report, action, &finding.rule_id, &display_text)),
                detail,
                preview: draft,
            });
        }
    }
    // Rank supported changes and cleanup. Unresolved advice, unsupported syntax,
    // drafts and evidence gaps do not establish a problem with the user's setup.
    // Keep one WineD3D card when the reviewed interaction supplies an action;
    // retain the original setting's source/review details in the same dialog.
    let renderer_advice = |row: &SettingView| {
        row.reviewed_change().is_some()
            && row
                .control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_USE_WINED3D")
    };
    if rows.iter().any(renderer_advice)
        && let Some(index) = rows.iter().position(|row| {
            row.detail.id.contains(":setting:")
                && row
                    .control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_USE_WINED3D")
        })
    {
        let previous = rows.remove(index);
        if let Some(row) = rows.iter_mut().find(|row| renderer_advice(row)) {
            row.detail
                .facts
                .push("Related renderer setting evidence:".into());
            row.detail.facts.extend(previous.detail.facts);
        }
    }
    // The collected variable leads. Older game reports remain background in its
    // dialog and must not rename descriptor management as an upload-heap issue.
    let vkd3d_row = |row: &SettingView| {
        row.title != "Space Marine 2 · VKD3D context"
            && row
                .control
                .as_ref()
                .is_some_and(|c| c.name == "VKD3D_CONFIG")
    };
    if rows.iter().any(vkd3d_row)
        && let Some(index) = rows.iter().position(|row| {
            row.title == "Space Marine 2 · VKD3D context"
                && row.change.is_none()
                && row.preview.is_none()
        })
    {
        let background = rows.remove(index);
        if let Some(row) = rows.iter_mut().find(|row| vkd3d_row(row)) {
            row.detail.facts.push(
                "Space Marine 2 background reports · no applicable workaround established:".into(),
            );
            row.detail.facts.extend(background.detail.facts);
        }
    }
    super::cards::combine_identical_checks(&mut rows);
    for key in [
        EnvironmentKey::Vkd3dLowLatency,
        EnvironmentKey::LowLatencyOffset,
    ] {
        let Some(setup) = collection::low_latency::setup(report, key) else {
            continue;
        };
        let reviewed = |row: &SettingView| {
            key == EnvironmentKey::Vkd3dLowLatency
                && row.change.is_some()
                && row
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == collection::environment::name(key))
        };
        let background = |row: &SettingView| {
            row.detail.id.contains(":setting:")
                && row
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == collection::environment::name(key))
        };
        if rows.iter().any(&reviewed) {
            rows.retain(|row| !background(row) || reviewed(row));
        }
        for row in &mut rows {
            let decision = reviewed(row);
            if decision || background(row) {
                row.control.as_mut().expect("matched setting").context = Some(setup.summary.into());
                if decision {
                    row.detail.facts.extend(setup.facts.clone());
                    for profile in &report.goverlay_profiles {
                        row.detail.facts.extend(profile.facts(Some(key)));
                    }
                } else {
                    row.detail.facts.splice(0..0, setup.facts.clone());
                }
            }
        }
    }
    super::proton::merge(report, installation, token, &mut rows);
    if !rows
        .iter()
        .any(|r| r.title == "Cyberpunk 2077 · Frame generation")
        && report.advice_context.as_ref().and_then(|c| c.steam_app_id) == Some(1091500)
        && (report.cyberpunk.is_some()
            || report
                .coverage
                .iter()
                .any(|g| g.source == collection::cyberpunk::SOURCE))
    {
        let saved = collection::cyberpunk::saved(report);
        let current = saved.map_or_else(|| "Not collected".into(), |s| s.display());
        let verdict = advice::cyberpunk::coverage(report);
        let mut facts = vec![
            format!("In-game setting: {current}"),
            verdict.into(),
            "Open Cyberpunk 2077 → Settings → Graphics → Frame Generation. GSA reads UserSettings.json from the selected Proton prefix.".into(),
        ];
        if let Some(gap) = report
            .coverage
            .iter()
            .find(|g| g.source == collection::cyberpunk::SOURCE)
        {
            facts.push(format!(
                "Saved graphics settings: {}",
                super::issue_text(gap.issue)
            ));
        }
        rows.push(SettingView {
            area: SetupArea::Game,
            title: "Cyberpunk 2077 · Frame generation".into(),
            current,
            suggested: verdict.into(),
            state: if !finalizable(report) {
                FindingState::Withheld
            } else if saved.is_some() {
                FindingState::Observed
            } else {
                FindingState::Unknown
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            control: None,
            detail: EvidenceRow {
                id: format!(
                    "{}:{}:cyberpunk-frame-generation",
                    installation.key, token.0
                ),
                title: "Cyberpunk 2077 · Frame generation".into(),
                facts,
            },
        });
    }
    rows.extend(super::launcher::settings(report, installation, token));
    rows.extend(super::launcher::wrapper_files(report, installation, token));
    if let Some(hygiene) = &report.mod_hygiene
        && hygiene.conflict_detected
    {
        let usable = finalizable(report);
        let engines: Vec<&'static str> = hygiene
            .anti_cheat_engines
            .iter()
            .map(|h| match h {
                collection::AntiCheatHint::EasyAntiCheat => "Easy Anti-Cheat",
                collection::AntiCheatHint::BattlEye => "BattlEye",
            })
            .collect();
        let engine_label = if engines.is_empty() {
            "Anti-Cheat".to_owned()
        } else {
            engines.join(" / ")
        };
        let targets: Vec<String> = hygiene
            .artifacts
            .iter()
            .map(|a| safe_relative_label(&a.relative_path))
            .collect();
        let current = if targets.is_empty() {
            "Detected artifacts".to_owned()
        } else {
            targets.join(", ")
        };
        let mut facts = vec![
            format!("Detected anti-cheat: {engine_label}"),
            format!("Conflicting files ({}): {}", targets.len(), current),
        ];
        for artifact in &hygiene.artifacts {
            let label = safe_relative_label(&artifact.relative_path);
            let kind_label = match artifact.kind {
                collection::ModArtifactKind::ProxyDll => "Proxy DLL",
                collection::ModArtifactKind::OptiScaler => "OptiScaler",
                collection::ModArtifactKind::AsiInjector => "ASI injector",
                collection::ModArtifactKind::ReShade => "ReShade",
                collection::ModArtifactKind::Fgmod => "fgmod",
                collection::ModArtifactKind::InjectedUpscaler => "Injected upscaler DLL",
            };
            facts.push(format!(
                "Artifact: {label} ({kind_label}{})",
                if artifact.is_directory {
                    ", directory"
                } else {
                    ""
                }
            ));
        }
        facts.push("Foreign proxy DLLs, ASI injectors, ReShade, fgmod, or OptiScaler next to the game executable alongside anti-cheat can trigger integrity errors or kicks.".into());
        let title = "Anti-cheat · Mod/proxy DLL conflict".to_owned();
        rows.push(SettingView {
            control: None,
            area: SetupArea::Game,
            title: title.clone(),
            current,
            suggested: if usable {
                "Quarantine or disable conflicting files"
            } else {
                "Withheld"
            }
            .into(),
            state: if usable {
                FindingState::Change
            } else {
                FindingState::Withheld
            },
            priority: if usable {
                FindingPriority::High
            } else {
                FindingPriority::None
            },
            change: usable.then(|| SuggestedChange {
                set_value: None,
                headline: "Remove or quarantine conflicting mod/proxy files".into(),
                reason: format!(
                    "{engine_label} was detected alongside leftover mod, proxy DLL, or injector files next to the game executable. These files can cause launch failures or anti-cheat integrity kicks."
                ),
                targets: targets.clone(),
                steps: Some(ManualSteps {
                    instruction: format!(
                        "Use Quarantine or Disable in the workspace, or run `gsadvisor remediate {} --quarantine` (or `--disable`).",
                        installation.key
                    ),
                    conditions: vec![
                        "Close the game before quarantining or disabling files.".into(),
                        "Keep these files only if you intentionally run this title offline without active anti-cheat enforcement.".into(),
                    ],
                    undo: Some(format!(
                        "Run `gsadvisor remediate {} --restore` to restore quarantined or disabled files.",
                        installation.key
                    )),
                }),
            }),
            detail: EvidenceRow {
                id: format!("{}:{}:mod-hygiene", installation.key, token.0),
                title,
                facts,
            },
            preview: None,
        });
    }
    if !finalizable(report) {
        let (summary, next) = incomplete_context(report);
        let detail = incomplete_detail(report);
        for row in rows
            .iter_mut()
            .filter(|row| row.state == FindingState::Withheld)
        {
            row.suggested = next.into();
            if let Some(control) = &mut row.control {
                control.context = Some(summary.into());
                if control.value.is_some() {
                    control.note = Some("Saved value · assessment unfinished");
                }
            }
            // Identical draft checks may have been merged; explain the interrupted
            // attempt once, before either check's technical/review details.
            row.detail
                .facts
                .retain(|fact| !fact.starts_with("Setup verification unavailable:"));
            row.detail.facts.insert(0, detail.clone());
        }
    }
    rows.sort_by_key(review_order);
    rows
}

fn project_session_log(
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
    if let Some(log) = &report.session_log {
        if !finalizable(report)
            || !log.valid()
            || report.advice_context.as_ref().and_then(|c| c.steam_app_id) != Some(log.app_id)
        {
            add("import", "Earlier session · Log evidence".into(), "Unverified".into(), "Import a matching log", false, vec!["Log evidence is unavailable for this assessment. Import a log for the selected game after collection can complete.".into()]);
            return;
        }
        let mut facts = session_log::facts(log);
        facts.push(format!(
            "{}. Equal labels do not establish identical binaries, game builds or settings.",
            session_log::runner_comparison(log, &report.facts.runner)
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
                    session_log::runner_comparison(log, &report.facts.runner)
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
        .coverage
        .iter()
        .find(|g| g.source == "session_log.import")
    {
        let (reason, next_step) = session_log::import_problem(gap.issue);
        add("import", "Earlier session · Log import".into(), reason.into(), next_step, false, vec![format!("Import issue: {}", code(&gap.issue)), format!("{reason}. {next_step}."), "No session results were imported. Choose one completed local Proton log for this Steam App ID. The full file is streamed with bounded memory and a two-minute import budget. Mixed sessions, malformed files and files changing during collection are rejected. No settings were changed.".into()]);
    }
}

fn review_order(row: &SettingView) -> u8 {
    match row.priority {
        FindingPriority::High => 0,
        FindingPriority::Medium => 1,
        FindingPriority::Low => 2,
        FindingPriority::None => match row.state {
            FindingState::Keep => 3,
            FindingState::Unknown
            | FindingState::ImportFailed
            | FindingState::Withheld
            | FindingState::Conflict
            | FindingState::LaunchUnresolved => 4,
            FindingState::Draft => 5,
            _ => 6,
        },
    }
}

fn priority(state: FindingState, action: Option<&advice::Action>) -> FindingPriority {
    match state {
        FindingState::Change | FindingState::Conditional => {
            match action.map(|action| action.operation) {
                Some(advice::Operation::Keep) => FindingPriority::None,
                Some(advice::Operation::RemoveDeclaration) => FindingPriority::Low,
                _ => FindingPriority::Medium,
            }
        }
        _ => FindingPriority::None,
    }
}

fn change_summary(
    report: &AutomaticReport,
    action: &advice::Action,
    rule_id: &str,
    display_text: &impl Fn(&str) -> String,
) -> SuggestedChange {
    use advice::Operation;
    let (headline, reason) = if let Some(edit) =
        advice::steam_wrappers::Edit::from_capture(report, rule_id)
    {
        edit.summary()
    } else if rule_id == "proton.renderer_default"
        && report.integration.launcher == crate::collection::Launcher::Lutris
    {
        (
            "Remove the WineD3D override if you want DXVK",
            "Enable DXVK is on in Lutris. This game also requests OpenGL with PROTON_USE_WINED3D=1. Keep it if the game needs that workaround.",
        )
    } else if let Some(check) = advice::defaults::Check::from_rule(rule_id) {
        check.summary(action.operation == Operation::Keep)
    } else if let Some(pair) =
        advice::proactive::rule_summary(rule_id, action.operation, action.target.as_str())
    {
        pair
    } else if rule_id == "graphics.vkd3d_descriptor_heap" {
        match action.operation {
            Operation::Keep => (
                "Keep VKD3D descriptor heap setting",
                "Your current VKD3D_CONFIG setting already matches the supported descriptor-heap policy for this game, runner and GPU driver.",
            ),
            Operation::Set
                if matches!(
                    &action.value,
                    Some(advice::Value::Tokens(tokens))
                        if tokens.iter().any(|t| t == "no_descriptor_heap")
                ) =>
            {
                (
                    "Disable VKD3D descriptor heap after DirectX 12 crashes",
                    "Sets VKD3D_CONFIG=no_descriptor_heap to fall back to VKD3D-Proton's standard descriptor path after d3d12core crash dumps were observed in this prefix.",
                )
            }
            Operation::Set
                if matches!(
                    &action.value,
                    Some(advice::Value::Tokens(tokens))
                        if tokens.iter().any(|t| t == "descriptor_heap")
                ) =>
            {
                (
                    "Enable VKD3D descriptor heap for DirectX 12",
                    "Uses VK_EXT_descriptor_heap for DirectX 12 resource binding when your game, GPU driver, and VKD3D-Proton build all support it and no d3d12core crashes were detected.",
                )
            }
            _ => (
                "Remove VKD3D descriptor_heap override",
                "Removes descriptor_heap because recent d3d12core crashes were observed, it is unsupported by this driver or runner, unused by a non-D3D12 game, already applied by Proton, conflicting, or excluded by an exception.",
            ),
        }
    } else {
        match (action.operation, action.target.as_str()) {
            (Operation::Set, "FrameGeneration") => (
                "Turn off stock DLSS Frame Generation on this GPU",
                "The saved game mode requests NVIDIA frame generation. The identified GPU falls outside the game's supported hardware for that mode.",
            ),
            (Operation::Set, "DLSS_MultiFrameGeneration") => (
                "Use 2× DLSS Frame Generation on this GPU",
                "This GeForce RTX 40-series GPU supports single-frame generation. The saved multiplier requests multi-frame generation.",
            ),
            (Operation::RemoveDeclaration, "VK_LOADER_DRIVERS_DISABLE") => (
                "Remove the all-driver exclusion if it was unintended",
                "A * disable filter excludes every discovered Vulkan driver unless a select filter provides exceptions.",
            ),
            (Operation::RemoveDeclaration, "DRI_PRIME" | "MESA_VK_DEVICE_SELECT") => (
                "Remove the GPU selector only if it is obsolete",
                "The saved PCI device ID does not match the completed hardware inventory. Preserve a deliberate external-GPU setup; this does not establish a rendering failure.",
            ),
            (Operation::RemoveDeclaration, "gamemoderun")
                if rule_id == "cpu.gamemode_power_profile" =>
            {
                (
                    "Remove gamemoderun if game-performance should manage power",
                    "GameMode requests performance while the reviewed Intel power-profile driver uses powersave with EPP. Choose the intended power manager; preserve GameMode when its other features are needed.",
                )
            }
            (Operation::RemoveDeclaration, "gamemoderun") if rule_id == "cpu.gamemode_falcond" => (
                "Remove gamemoderun if falcond should manage this game",
                "Upstream discourages combining these controllers. Keep the intended matching falcond profile, and preserve GameMode if its other features are required.",
            ),
            (Operation::RemoveDeclaration, "gamemoderun") => (
                "Remove gamemoderun if ananicy should manage this game",
                "Saved GameMode and ananicy rules request different CPU priorities. Remove gamemoderun only if ananicy should manage this game and GameMode's other changes are unnecessary.",
            ),
            (Operation::RemoveDeclaration, "cs2.per_game_proton_declarations") => (
                "Remove unused Proton options",
                "These options do not configure native CS2. Check wrapper use first.",
            ),
            (Operation::RemoveDeclaration, "PROTON_ENABLE_NVAPI") => (
                "Remove the legacy NVAPI option",
                "This runner does not read it. Check wrapper use first.",
            ),
            (Operation::Keep, "VKD3D_SHADER_CACHE_PATH") => (
                "Keep shader caching available",
                "When this game uses VKD3D-Proton, its default cache lets it reuse compiled shaders on later launches. Leave the cache path unset.",
            ),
            (Operation::Keep, _) => ("Keep this setting", "The assessed value can stay as it is."),
            (Operation::Set, "cs2.r_low_latency") => (
                "Use Low Latency = Enabled (1)",
                "The baseline mode balances responsiveness and power use. Boost prioritizes lowest latency.",
            ),
            (Operation::Set, "MESA_SHADER_CACHE_DISABLE") => (
                "Allow Mesa's disk shader cache",
                "For a game using Mesa, allow the disk cache if disabling it was unintended. Keep deliberate debugging, storage policies and workarounds.",
            ),
            (Operation::Set, "LIBGL_ALWAYS_SOFTWARE") => (
                "Stop forcing Mesa OpenGL software rendering",
                "For a game using Mesa OpenGL, stop requesting software rendering if hardware rendering is intended. Keep deliberate remote-use or driver workarounds.",
            ),
            (Operation::Set, "PROTON_VKD3D_LOWLATENCY") => (
                "Turn off alternate D3D12 pacing to keep frame generation",
                "Frame generation is on in Space Marine 2. The installed alternate pacing component does not support it.",
            ),
            (Operation::Set, "PROTON_USE_WINED3D") => (
                "Set PROTON_USE_WINED3D=0 if the low-latency D3D12 path is intended",
                "The reviewed runner's WineD3D branch skips VKD3D selection. Keep a deliberate WineD3D workaround; changing this request does not establish low-latency compatibility or gains.",
            ),
            (Operation::RemoveDeclaration, _) => (
                "Remove the listed option",
                "Check its use before removing it.",
            ),
            (Operation::Trial, _) => (
                "Older trial proposal",
                "Reassess for current configuration guidance.",
            ),
            (Operation::Set, _) => (
                "Use the suggested value",
                "Check the conditions before changing this setting.",
            ),
        }
    };
    // Never turn an arbitrary captured target or token into visible UI text.
    let targets = if action.operation == Operation::RemoveDeclaration
        && let Some(advice::Value::Tokens(tokens)) = &action.value
    {
        tokens
            .iter()
            .filter(|s| {
                advice::is_key(s)
                    || collection::graphics_config::Key::from_name(s).is_some()
                    || collection::proton_config::Key::from_name(s).is_some()
            })
            .cloned()
            .collect()
    } else if matches!(
        action.target.as_str(),
        "steam.wrapper_position" | "gamescope.overlay"
    ) {
        vec![advice::steam_wrappers::LOCATION.into()]
    } else if action.target == "launcher.gamemode" {
        vec![
            advice::proactive::gamemode_toggle_location(report.integration.launcher)
                .unwrap_or("Launcher GameMode toggle")
                .into(),
        ]
    } else if action.target == "game-performance" {
        match report.integration.launcher {
            collection::Launcher::Lutris => {
                vec!["Lutris → Configure this game → System options → Command prefix → game-performance".into()]
            }
            collection::Launcher::Heroic => {
                vec!["Heroic → Game settings → Advanced → Wrapper → game-performance".into()]
            }
            collection::Launcher::Faugus => {
                vec!["Faugus → Edit game → Launch arguments → game-performance".into()]
            }
            _ if report
                .launch_chain
                .wrappers
                .contains(&collection::Wrapper::Goverlay) =>
            {
                vec!["GOverlay → Tweaks → Performance → game-performance".into()]
            }
            _ => vec!["Steam → Properties → Launch Options → game-performance".into()],
        }
    } else if action.target == "gamemoderun" {
        match report.integration.launcher {
            collection::Launcher::Lutris => {
                vec![
                    "Lutris → Configure this game → System options → Command prefix → gamemoderun"
                        .into(),
                ]
            }
            collection::Launcher::Heroic => {
                vec!["Heroic → Game settings → Advanced → Wrapper → gamemoderun".into()]
            }
            collection::Launcher::Faugus => {
                vec!["Faugus → Edit game → Launch arguments → gamemoderun".into()]
            }
            _ => {
                let mut targets = vec!["Steam → Properties → Launch Options → gamemoderun".into()];
                if collection::controllers::gamemode::per_game_switch_on(report) {
                    targets.insert(
                        0,
                        "GOverlay → Per-game profile → GameMode off (gamemode=0)".into(),
                    );
                }
                targets
            }
        }
    } else if matches!(
        action.target.as_str(),
        "FrameGeneration" | "DLSS_MultiFrameGeneration"
    ) {
        vec!["Cyberpunk 2077 → Settings → Graphics → Frame Generation".into()]
    } else if action.target == "cs2.r_low_latency" {
        vec!["Advanced Video → Low Latency".into()]
    } else if matches!(
        action.target.as_str(),
        "PROTON_USE_WINED3D" | "PROTON_VKD3D_LOWLATENCY"
    ) || advice::is_key(&action.target)
        || action.target == "PROTON_LOG"
        || collection::graphics_config::Key::from_name(&action.target).is_some()
        || collection::proton_config::Key::from_name(&action.target).is_some()
    {
        vec![action.target.clone()]
    } else {
        vec![]
    };
    SuggestedChange {
        set_value: action
            .value
            .as_ref()
            .filter(|_| action.operation == Operation::Set)
            .and_then(super::cards::advice_literal),
        headline: if action.operation == Operation::Set
            && collection::graphics_config::Key::from_name(&action.target).is_some()
            && let Some(advice::Value::Boolean(value)) = action.value
        {
            format!("Set {}={value}", action.target)
        } else {
            headline.into()
        },
        reason: reason.into(),
        targets,
        steps: Some(ManualSteps {
            instruction: display_text(&action.instruction),
            conditions: action
                .conditions
                .iter()
                .map(|value| display_text(value))
                .collect(),
            undo: action.rollback.as_deref().map(display_text),
        }),
    }
}

fn suggested_value(action: &advice::Action) -> String {
    match (&action.operation, action.target.as_str(), &action.value) {
        (advice::Operation::Set, "game-performance", Some(advice::Value::Boolean(true))) => {
            "game-performance %command%".into()
        }
        (advice::Operation::Set, "gamemoderun", Some(advice::Value::Boolean(true))) => {
            "gamemoderun %command%".into()
        }
        (advice::Operation::Set, "launcher.gamemode", Some(advice::Value::Boolean(true))) => {
            "Enable GameMode".into()
        }
        (advice::Operation::RemoveDeclaration, "launcher.gamemode", _) => "Disable GameMode".into(),
        (advice::Operation::Set, "FrameGeneration", Some(advice::Value::Boolean(false))) => {
            "Off".into()
        }
        (advice::Operation::Set, "DLSS_MultiFrameGeneration", Some(advice::Value::Integer(2))) => {
            "2×".into()
        }
        (advice::Operation::RemoveDeclaration, _, Some(advice::Value::Tokens(tokens))) => {
            if tokens.len() == 1 {
                "Remove declaration".into()
            } else {
                format!("Remove {} declarations", tokens.len())
            }
        }
        (advice::Operation::RemoveDeclaration, _, _) => "Remove declaration".into(),
        (_, "cs2.r_low_latency", Some(advice::Value::Integer(mode))) => declaration_value(
            "cs2.saved.setting.r_low_latency",
            &SettingValue::Integer(*mode),
        ),
        _ => action
            .value
            .as_ref()
            .map_or_else(|| "See details".into(), advice_value),
    }
}

fn advice_value(value: &advice::Value) -> String {
    match value {
        advice::Value::Boolean(value) => value.to_string(),
        advice::Value::Integer(n) => n.to_string(),
        advice::Value::Tokens(tokens)
            if tokens.iter().all(|s| {
                collection::graphics_config::is_vkd3d_token(s)
                    || advice::is_key(s)
                    || collection::proton_config::Key::from_name(s).is_some()
                    || matches!(s.as_str(), "12G" | "RADV")
            }) =>
        {
            if tokens.is_empty() {
                "No tokens".into()
            } else {
                tokens.join(", ")
            }
        }
        _ => "Unknown".into(),
    }
}

// Same conservative boundary as installation titles, with a larger prose budget.
// Unsupported text remains explicit; markup and captured paths are never rendered.
pub(super) fn public_text(value: &str) -> String {
    if value.len() > 1024
        || value
            .chars()
            .any(|c| c.is_control() || "/\\@$<>".contains(c))
    {
        "This detail is unavailable.".into()
    } else {
        value.into()
    }
}

pub(super) fn safe_relative_label(value: &str) -> String {
    collection::mod_hygiene::safe_relative_label(value)
        .unwrap_or("This detail is unavailable.")
        .to_owned()
}

fn multi_target_current(
    report: &AutomaticReport,
    graphics: &[collection::graphics_config::Setting],
    keys: &[String],
) -> Option<String> {
    let mut parts = Vec::new();
    for key in keys {
        let formatted = if let Some(pkey) = collection::proton_config::Key::from_name(key) {
            let active = report.proton_configuration.iter().rev().find(|d| {
                d.key == pkey
                    && !matches!(
                        d.selection,
                        collection::pacing::Selection::Disabled
                            | collection::pacing::Selection::Bypassed
                    )
            });
            if let Some(decl) = active {
                decl.value
                    .as_deref()
                    .and_then(collection::proton_config::literal)
                    .map(|v| {
                        if v.is_empty() {
                            key.clone()
                        } else {
                            format!("{key}={v}")
                        }
                    })
                    .unwrap_or_else(|| format!("{key} (unrecognized)"))
            } else if let Some(v) = report
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(key))
                .and_then(|d| super::cards::advice_literal(&d.value))
            {
                format!("{key}={v}")
            } else {
                key.clone()
            }
        } else if let Some(gkey) = collection::graphics_config::Key::from_name(key) {
            if let Some(setting) = graphics.iter().find(|s| s.key == gkey && !s.disabled) {
                match setting.value.as_deref() {
                    Some(v) if v.starts_with("<private") => format!("{key} (private path)"),
                    Some("") => key.clone(),
                    Some(v) => format!("{key}={v}"),
                    None => format!("{key} (unsupported)"),
                }
            } else if let Some(v) = report
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(key))
                .and_then(|d| super::cards::advice_literal(&d.value))
            {
                format!("{key}={v}")
            } else {
                key.clone()
            }
        } else if advice::is_key(key) {
            if let Some(v) = report
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(key))
                .and_then(|d| super::cards::advice_literal(&d.value))
            {
                format!("{key}={v}")
            } else if let Some(v) = report
                .configured_tools
                .get(&format!("goverlay.fgmod.export.{key}"))
                .and_then(super::cards::scalar)
            {
                format!("{key}={v}")
            } else {
                key.clone()
            }
        } else {
            continue;
        };
        parts.push(public_text(&formatted));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

#[cfg(test)]
pub(crate) mod tests;
