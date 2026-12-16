use super::*;
use collection::launcher_config::LauncherControl;

pub(super) fn settings(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
) -> Vec<SettingView> {
    let Some(profile) = &report.launch.launcher_configuration else {
        return Vec::new();
    };
    let usable = finalizable(report);
    let mut rows = vec![SettingView {
        kind: CardKind::LauncherConfiguration,
        area: SetupArea::Launcher,
        title: "Saved launcher configuration".into(),
        current: profile.environment_order.label().into(),
        suggested: "Saved sources checked · launch behavior unverified".into(),
        state: if !usable {
            FindingState::Withheld
        } else if profile.complete {
            FindingState::Observed
        } else {
            FindingState::Unknown
        },
        priority: FindingPriority::None,
        change: None,
        preview: None,
        control: Some(ControlView {
            name: "Environment sources",
            value: None,
            context: Some(profile.environment_order.label().into()),
            description: profile.environment_order.description(),
            location: None,
            sources: Vec::new(),
            note: None,
            recommended: None,
        }),
        detail: EvidenceRow {
            id: format!("{}:{}:launcher-configuration", installation.key, token.0),
            title: "Saved launcher configuration".into(),
            facts: profile.facts(),
        },
    }];
    if let Some(wine) = &profile.wine {
        use collection::lutris_wine::{Layout, REFERENCE};
        let value = wine.selection(report);
        let selected_name = report
            .runner
            .selection
            .as_ref()
            .and_then(|s| match s.name.as_str() {
                "Proton-CachyOS Latest" | "Proton-CachyOS Latest-x86_64_v3" => {
                    Some(s.name.as_str())
                }
                _ => None,
            });
        let mut facts = vec![
            format!("{} · {}", wine.source(report), wine.status()),
            value.clone(),
        ];
        if let Some(name) = selected_name {
            facts.push(format!("Saved wine.version={name}"));
        }
        facts.push("Lutris checks the game profile first, then runner defaults. An empty selection or ge-proton inherits the next level. With neither level pinned, umu selects GE-Proton at launch.".into());
        facts.push("Installation matching uses the saved name and local files. The launcher's PATH, extra search directories, umu, DLL overrides and the renderer used in game can affect the actual launch.".into());
        facts.push(REFERENCE.into());
        if wine.layout == Layout::Proton {
            facts.push(
                if wine.umu_found {
                    "An umu launcher file with execute permissions was found."
                } else {
                    "GSA could not verify an executable umu launcher in the checked locations."
                }
                .into(),
            );
        }
        rows.push(SettingView {
            kind: CardKind::LutrisWine,
            area: SetupArea::Runner,
            title: "Lutris Wine runner".into(),
            current: value,
            suggested: wine.status().into(),
            state: if !usable {
                FindingState::Withheld
            } else if wine.issue.is_some() {
                FindingState::Unknown
            } else {
                FindingState::Observed
            },
            change: None,
            preview: None,
            priority: FindingPriority::None,
            control: None,
            detail: EvidenceRow {
                id: format!("{}:{}:lutris-wine", installation.key, token.0),
                title: "Lutris Wine runner".into(),
                facts,
            },
        });
        for (key, saved, title, description) in [
            (
                "dxvk",
                &wine.dxvk,
                "DXVK",
                "Controls the Lutris request to translate Direct3D 9–11 through Vulkan. With this switch off, the reviewed Lutris Proton route requests WineD3D.",
            ),
            (
                "vkd3d",
                &wine.vkd3d,
                "VKD3D",
                "Controls Lutris’s Direct3D 12 translation setup for ordinary Wine. Proton supplies its own VKD3D libraries.",
            ),
        ] {
            if saved.is_none() && !profile.complete {
                continue;
            }
            let note = if key == "vkd3d" && wine.layout == Layout::Proton {
                "Proton manages its own Direct3D 12 libraries"
            } else if saved.is_none() {
                "Lutris 0.5.22 defaults to on"
            } else {
                "Saved launcher choice · in-game renderer unverified"
            };
            let value = saved.as_ref().and_then(|s| s.value).map(|v| v.to_string());
            let location = saved
                .as_ref()
                .map_or("Lutris default", |s| s.source.label());
            let current = value.clone().unwrap_or_else(|| {
                if saved.is_none() {
                    "No saved override"
                } else {
                    "Unrecognized value"
                }
                .into()
            });
            rows.push(SettingView {
                kind: CardKind::LutrisWine,
                area: SetupArea::Launcher,
                title: format!("{title} · Lutris graphics"),
                current: current.clone(),
                suggested: note.into(),
                state: if !usable {
                    FindingState::Withheld
                } else if value.is_none() && saved.is_some() {
                    FindingState::Unknown
                } else {
                    FindingState::Observed
                },
                priority: FindingPriority::None,
                change: None,
                preview: None,
                control: Some(ControlView {
                    name: key,
                    value,
                    context: Some(note.into()),
                    description,
                    location: Some(location),
                    sources: Vec::new(),
                    note: saved.is_none().then_some("No saved override"),
                    recommended: None,
                }),
                detail: EvidenceRow {
                    id: format!("{}:{}:lutris-wine:{key}", installation.key, token.0),
                    title: format!("Lutris {title}"),
                    facts: vec![
                        format!("{location} · {key} · {current}"),
                        description.into(),
                        note.into(),
                        REFERENCE.into(),
                    ],
                },
            });
        }
    }
    for key in [
        LauncherControl::GameMode,
        LauncherControl::MangoHud,
        LauncherControl::Gamescope,
    ] {
        let entries: Vec<_> = profile.controls.iter().filter(|c| c.key == key).collect();
        let Some(selected) = entries.last() else {
            continue;
        };
        let field = key.field(report.integration.launcher);
        let mut facts = profile.facts();
        facts.insert(0, format!("{} · Saved field: {field}. A checkbox request does not establish tool availability or runtime participation.", key.label()));
        facts.extend(entries.iter().map(|c| {
            format!(
                "{}: {field}={}",
                c.source.label(),
                c.value.map_or("Unrecognized value (withheld)", |v| if v {
                    "true"
                } else {
                    "false"
                })
            )
        }));
        let note = if !profile.complete {
            "Collection incomplete · selected value unverified"
        } else if selected.value == Some(true) {
            "Launcher request saved · tool availability unverified"
        } else if selected.value == Some(false) {
            "This launcher checkbox is off · other requests may exist"
        } else {
            "Saved value outside the supported parser subset"
        };
        rows.push(SettingView {
            kind: CardKind::LauncherControl,
            area: SetupArea::Launcher, title: format!("{} · Launcher checkbox", key.label()),
            current: selected.value.map_or("Unrecognized value", |v| if v { "true" } else { "false" }).into(), suggested: note.into(),
            state: if !usable { FindingState::Withheld } else if profile.complete && selected.value.is_some() { FindingState::Observed } else { FindingState::Unknown },
            priority: FindingPriority::None, change: None, preview: None,
            control: Some(ControlView { name: field, value: selected.value.map(|v| v.to_string()), context: Some(note.into()),
                description: match key { LauncherControl::GameMode => "Lets this launcher request GameMode's temporary system policies. Saved policy settings are checked separately.",
                    LauncherControl::MangoHud => "Requests the launcher's MangoHud overlay integration. Gamescope can change how the overlay is launched.",
                    LauncherControl::Gamescope => "Requests a Gamescope session around this game. Its resolution, display and frame-limit settings are separate." },
                location: Some(selected.source.label()), sources: Vec::new(), note: None, recommended: None }),
            detail: EvidenceRow { id: format!("{}:{}:launcher-control:{}", installation.key, token.0, field), title: format!("{} launcher request", key.label()), facts },
        });
    }
    rows
}

pub(super) fn wrapper_files(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
) -> Vec<SettingView> {
    report
        .launch
        .wrapper_files
        .iter()
        .enumerate()
        .map(|(index, file)| SettingView {
            kind: CardKind::WrapperFile,
            area: SetupArea::Launcher,
            title: format!(
                "{} · Wrapper file",
                collection::wrappers::name(file.wrapper)
            ),
            current: format!("{}\n{}", file.summary(), file.location.label()),
            suggested: if file.blocks_setup() {
                "Check this game's saved wrapper path; keep unrelated variables unchanged."
            } else {
                "Saved command and host-file evidence only."
            }
            .into(),
            state: if !finalizable(report) {
                FindingState::Withheld
            } else if file.issue.is_none() || file.issue == Some(CollectionIssue::Missing) {
                FindingState::Observed
            } else {
                FindingState::Unknown
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            control: None,
            detail: EvidenceRow {
                id: format!("{}:{}:wrapper-file:{index}", installation.key, token.0),
                title: format!("{} wrapper file", collection::wrappers::name(file.wrapper)),
                facts: file.facts(),
            },
        })
        .collect()
}
