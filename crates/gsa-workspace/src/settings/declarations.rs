use super::helpers::priority;
use super::types::*;
use super::*;

pub(super) fn project(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
    groups: &[GroupView],
    rows: &mut Vec<SettingView>,
) {
    let catalog_sources = collection::capabilities::catalog_sources().ok();
    for (index, profile) in report.launch.goverlay_profiles.iter().enumerate() {
        let title = "GOverlay · Selected profile".to_string();
        rows.push(SettingView {
            kind: CardKind::GoverlayProfile,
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
        let non_steam_launcher = report.launch.launcher_configuration.is_some();
        if non_steam_launcher {
            facts.push("Only collected launcher configuration layers are compared. Different values are a configuration mismatch, not proof of a runtime conflict or a performance problem.".into());
            if let Some(cfg) = &report.launch.launcher_configuration {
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
                    .launch
                    .facts
                    .environment
                    .get(&overlap.key)
                    .and_then(|f| f.value.as_ref())
                    .and_then(super::cards::scalar)
            }),
            overlap.configured.as_ref().and_then(|_| {
                report
                    .launch
                    .setting_sources
                    .get(&overlap.key)
                    .map(String::as_str)
            }),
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
            kind: CardKind::Overlap,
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
            kind: CardKind::LaunchPlacement,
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
    for (index, setting) in report.assessment.settings.iter().enumerate() {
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
        if let Some(sources) = catalog_sources {
            for source in sources.iter().filter(|s| setting.sources.contains(&s.id)) {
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
            kind: CardKind::AssessedSetting,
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
        (SetupArea::Game, &report.configuration.game_declarations),
        (SetupArea::Launcher, &report.configuration.tools),
    ] {
        for (index, (key, value)) in declarations.iter().enumerate() {
            if key.starts_with("launch.misplaced.") || key == "pacing.fps_cleanup_eligible" {
                continue;
            }
            let legacy_pacing = key
                .strip_prefix("mangohud.")
                .or_else(|| key.strip_prefix("dxvk."));
            if legacy_pacing.is_some_and(|key| {
                report
                    .configuration
                    .pacing
                    .iter()
                    .flat_map(|layer| &layer.declarations)
                    .any(|declaration| declaration.option.key() == key)
            }) {
                continue;
            }
            // The advice card already includes this collected value.
            if key == "cs2.saved.setting.r_low_latency"
                && report.assessment.advice.as_ref().is_some_and(|a| {
                    a.findings
                        .iter()
                        .any(|f| f.rule_id == "cs2.in_game_low_latency")
                })
            {
                continue;
            }
            let (title, kind) = match key.as_str() {
                "mangohud.fps_limit" => (
                    "MangoHud · Frame limit",
                    CardKind::Declaration(Some(DeclarationCardKind::FrameLimit)),
                ),
                "mangohud.vsync" => (
                    "MangoHud · Vulkan vertical sync",
                    CardKind::Declaration(Some(DeclarationCardKind::Vsync)),
                ),
                "mangohud.gl_vsync" => (
                    "MangoHud · OpenGL vertical sync",
                    CardKind::Declaration(Some(DeclarationCardKind::Vsync)),
                ),
                "mangohud.launcher_requested" => (
                    "MangoHud overlay",
                    CardKind::Declaration(Some(DeclarationCardKind::MangoHud)),
                ),
                "gamemode.launcher_requested" => (
                    "GameMode",
                    CardKind::Declaration(Some(DeclarationCardKind::GameMode)),
                ),
                "gamescope.launcher_requested" => (
                    "Gamescope compositor",
                    CardKind::Declaration(Some(DeclarationCardKind::Gamescope)),
                ),
                "dxvk.dxgi.maxFrameLatency" => {
                    ("DXVK · Maximum frame latency", CardKind::Declaration(None))
                }
                "dxvk.dxgi.maxFrameRate" => (
                    "DXVK · Frame limit",
                    CardKind::Declaration(Some(DeclarationCardKind::FrameLimit)),
                ),
                "dxvk.dxgi.syncInterval" => ("DXVK · Sync interval", CardKind::Declaration(None)),
                "cs2.saved.setting.r_low_latency" => (
                    "CS2 · Low latency",
                    CardKind::Declaration(Some(DeclarationCardKind::Cs2LowLatency)),
                ),
                "cs2.saved.setting.mat_vsync" => (
                    "CS2 · Vertical sync",
                    CardKind::Declaration(Some(DeclarationCardKind::Vsync)),
                ),
                "cs2.saved.setting.fullscreen" => ("CS2 · Fullscreen", CardKind::Declaration(None)),
                "cs2.saved.setting.defaultres" => {
                    ("CS2 · Resolution width", CardKind::Declaration(None))
                }
                "cs2.saved.setting.defaultresheight" => {
                    ("CS2 · Resolution height", CardKind::Declaration(None))
                }
                "cs2.saved.setting.refreshrate_numerator" => {
                    ("CS2 · Refresh rate numerator", CardKind::Declaration(None))
                }
                "cs2.saved.setting.refreshrate_denominator" => (
                    "CS2 · Refresh rate denominator",
                    CardKind::Declaration(None),
                ),
                "cs2.saved.vendorid" => ("CS2 · Saved GPU vendor ID", CardKind::Declaration(None)),
                "cs2.saved.deviceid" => ("CS2 · Saved GPU device ID", CardKind::Declaration(None)),
                _ => match known_declaration_name(key) {
                    Some(known) => (known, CardKind::Declaration(None)),
                    None => (
                        "Unmapped declaration (private label withheld)",
                        CardKind::UnmappedDeclaration,
                    ),
                },
            };
            let current = declaration_value(key, value);
            let control = key
                .strip_prefix("goverlay.fgmod.export.")
                .and_then(|key| {
                    crate::cards::environment(report, key, crate::cards::scalar(value), None)
                })
                .map(|mut control| {
                    control.note = Some("Saved script declaration · runtime effect unverified");
                    control
                });
            rows.push(SettingView {
            kind,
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
    for setting in collection::pacing::settings(&report.configuration.pacing) {
        let state = if !finalizable(report) {
            FindingState::Withheld
        } else if setting.uncertain {
            FindingState::Unknown
        } else {
            FindingState::Observed
        };
        let control = crate::cards::environment(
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
            kind: CardKind::Pacing(setting.option),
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
    for (invocation_index, invocation) in report.launch.chain.gamescope.iter().enumerate() {
        for kind in collection::GamescopeLimitKind::ALL {
            let value = invocation.last_limit(kind);
            let current = kind.configured_value(value);
            let title = if report.launch.chain.gamescope.len() == 1 {
                format!("Gamescope · {}", kind.label())
            } else {
                format!("Gamescope {} · {}", invocation_index + 1, kind.label())
            };
            let facts = invocation.limit_facts(kind);
            let state = if !finalizable(report) {
                FindingState::Withheld
            } else if value.is_none()
                || report.launch.chain.status != collection::ChainStatus::Supported
            {
                FindingState::Unknown
            } else {
                FindingState::Observed
            };
            rows.push(SettingView {
                kind: CardKind::GamescopeLimit(kind),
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
}
