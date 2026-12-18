//! Saved Lutris Wine choices and matching files. No launcher or runner is executed.
use super::{
    adapters::{self, Collector, Configuration},
    discovery::Paths,
    io::Host,
    launcher_config::ControlSource,
    lutris_library,
    model::*,
};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const REFERENCE: &str = "C044 · Lutris Wine selector, installed layouts and graphics controls\nhttps://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py\nhttps://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/util/wine/proton.py";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Proton,
    Wine,
    Custom,
    System,
    Dynamic,
    Unresolved,
    EnvironmentOverride,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub value: Option<bool>,
    pub source: ControlSource,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub layout: Layout,
    pub issue: Option<CollectionIssue>,
    pub dxvk: Option<Switch>,
    pub vkd3d: Option<Switch>,
    /// Presence only. Private DLL names and paths never enter the report.
    pub dll_overrides: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub umu_found: bool,
}
impl Setup {
    pub fn selection(&self, report: &AutomaticReport) -> String {
        if self.layout == Layout::EnvironmentOverride {
            return "Explicit PROTONPATH".into();
        }
        if self.layout == Layout::Proton
            && report.launch.facts.runner.origin == gsa_core::model::Origin::RunnerMetadata
        {
            let family = match report.launch.facts.runner.family {
                gsa_core::model::ComponentFamily::CachyosProton => Some("CachyOS Proton"),
                gsa_core::model::ComponentFamily::ValveProton => Some("Valve Proton"),
                gsa_core::model::ComponentFamily::ProtonExperimental => Some("Proton Experimental"),
                gsa_core::model::ComponentFamily::GeProton => Some("GE-Proton"),
                _ => None,
            };
            let version = String::from(report.launch.facts.runner.version.clone());
            if let Some(family) = family
                && version != "unknown"
            {
                return format!("{family} {version}");
            }
        }
        report.runner.selection.as_ref().map_or_else(
            || "Unknown selector".to_owned(),
            |s| match s.name.as_str() {
                "GE-Proton (Latest)" => "GE-Proton (Latest)".to_owned(),
                "System Wine" => "System Wine".to_owned(),
                "Custom Wine" => "Custom Wine".to_owned(),
                other => display_name(other),
            },
        )
    }
    pub fn source(&self, report: &AutomaticReport) -> &'static str {
        match report.runner.selection.as_ref().map(|s| s.source.as_str()) {
            Some("lutris.game.wine_version") => "Lutris game profile",
            Some("lutris.runner.wine_version") => "Lutris runner defaults",
            Some("lutris.default.wine_version") => "Lutris default",
            _ => "Launcher configuration",
        }
    }
    pub fn status(&self) -> &'static str {
        match self.layout {
            Layout::Proton => "Matching Proton installation found",
            Layout::Wine => "Matching Wine installation found",
            Layout::Custom => "Custom Wine executable found",
            Layout::System => "System Wine selected · build unverified",
            Layout::Dynamic => "GE-Proton Latest · build selected at launch",
            Layout::EnvironmentOverride => "PROTONPATH also set · launch selection unverified",
            Layout::Unresolved => match self.issue {
                Some(CollectionIssue::Missing) => {
                    "No matching installation found in checked locations"
                }
                Some(CollectionIssue::Ambiguous) => "Multiple installations match the saved name",
                _ => "Runner installation unverified",
            },
        }
    }
}

fn saved<'a>(
    game: Option<&'a Value>,
    runner: Option<&'a Value>,
    key: &str,
) -> Option<(&'a Value, ControlSource)> {
    game.and_then(|v| v.get(key))
        .map(|v| (v, ControlSource::LutrisGame))
        .or_else(|| {
            runner
                .and_then(|v| v.get(key))
                .map(|v| (v, ControlSource::LutrisRunner))
        })
}
fn selector<'a>(
    game: Option<&'a Value>,
    runner: Option<&'a Value>,
) -> Result<(&'a str, &'static str), CollectionIssue> {
    for (section, source) in [
        (game, "lutris.game.wine_version"),
        (runner, "lutris.runner.wine_version"),
    ] {
        let Some(section) = section else { continue };
        if !section.is_object() && !section.is_null() {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if let Some(v) = section.get("version").filter(|v| !v.is_null()) {
            let s = v.as_str().ok_or(CollectionIssue::UnsupportedFormat)?;
            if !matches!(s, "" | "ge-proton") {
                return Ok((s, source));
            }
        }
    }
    Ok(("ge-proton", "lutris.default.wine_version"))
}

fn is_public_runner_name(lower: &str) -> bool {
    lower.starts_with("proton")
        || lower.starts_with("ge-proton")
        || lower.starts_with("wine-ge")
        || lower.starts_with("lutris-")
        || lower.starts_with("kron4ek")
        || lower.starts_with("soda-")
        || lower.starts_with("caffe-")
        || lower.starts_with("vaniglia-")
        || lower.starts_with("ulwgl")
        || lower.starts_with("umu-")
}

fn display_name(name: &str) -> String {
    match name {
        "ge-proton" => "GE-Proton (Latest)".into(),
        "system" | "wine-development" | "winehq-devel" | "winehq-staging" => "System Wine".into(),
        _ if name.starts_with("System wine-") => "System Wine".into(),
        "custom" => "Custom Wine".into(),
        _ => {
            let lower = name.to_ascii_lowercase();
            if is_public_runner_name(&lower) {
                super::steam::sanitize_runner_display_name(name)
                    .unwrap_or_else(|| "Named Wine/Proton runner".into())
            } else {
                "Named Wine/Proton runner".into()
            }
        }
    }
}

/// Resolve aliases only for fixed candidates. Never iterate games, binaries or arbitrary installations.
fn file(host: &(impl Host + ?Sized), path: &Path) -> Result<bool, CollectionIssue> {
    match host
        .resolve_root(path)
        .and_then(|p| match host.file_info(&p) {
            Ok(_) => Ok(true),
            Err(CollectionIssue::NotCollected) => {
                let name = p.file_name().ok_or(CollectionIssue::UnsafePath)?;
                Ok(host
                    .list(p.parent().ok_or(CollectionIssue::UnsafePath)?)?
                    .iter()
                    .any(|e| e.name == name && e.kind == super::io::Kind::File))
            }
            Err(issue) => Err(issue),
        }) {
        Err(CollectionIssue::Missing) => Ok(false),
        other => other,
    }
}

fn extra_libraries(
    host: &(impl Host + ?Sized),
    steam: &Path,
    dirs: &mut BTreeSet<PathBuf>,
) -> Result<(), CollectionIssue> {
    let mut load = |name: &str, keys: &[&str]| -> Result<(), CollectionIssue> {
        let doc = match super::discovery::document(host, &steam.join(name), "vdf") {
            Err(CollectionIssue::Missing) => return Ok(()),
            other => other?,
        };
        let mut node = &doc;
        for key in keys {
            let Some((_, v)) = node
                .as_object()
                .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            else {
                return Ok(());
            };
            node = v;
        }
        let entries = node.as_object().ok_or(CollectionIssue::UnsupportedFormat)?;
        for (key, entry) in entries {
            let raw = if keys.len() == 1 && key.bytes().all(|b| b.is_ascii_digit()) {
                if entry
                    .get("mounted")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v != "1")
                {
                    continue;
                }
                entry.get("path").and_then(Value::as_str)
            } else if keys.len() > 1 && key.starts_with("baseinstallfolder_") {
                entry.as_str()
            } else {
                continue;
            };
            let path = adapters::path(raw).ok_or(CollectionIssue::UnsupportedFormat)?;
            dirs.insert(path.join("steamapps"));
            if dirs.len() > 128 {
                return Err(CollectionIssue::Limit);
            }
        }
        Ok(())
    };
    load("config/libraryfolders.vdf", &["libraryfolders"])?;
    load(
        "config/config.vdf",
        &["InstallConfigStore", "Software", "Valve", "Steam"],
    )
}

/// Candidate locations from get_umu_path. A positive host file check does not establish Lutris's PATH.
fn umu_found(host: &(impl Host + ?Sized), paths: &Paths, game: &Game) -> bool {
    let data = game
        .library_index
        .as_ref()
        .map(|index| index.data_root.clone())
        .unwrap_or_else(|| paths.data.join("lutris"));
    let runtime = lutris_library::configured_path(
        host,
        &game.config_root,
        "runtime_dir",
        data.join("runtime"),
    );
    let Ok(runtime) = runtime else { return false };
    let Ok(custom) =
        lutris_library::configured_path(host, &game.config_root, "umu_path", runtime.join("umu"))
    else {
        return false;
    };
    let directories = [
        custom,
        runtime.join("umu"),
        paths.data.join("umu"),
        paths.data.join("umu/steamrt3"),
        paths.share.join("umu"),
        "/usr/local/share/umu".into(),
        "/opt/umu".into(),
    ];
    let candidates = directories
        .iter()
        .flat_map(|p| [p.join("umu-run"), p.join("umu_run.py")])
        .chain([
            paths.home.join(".local/bin/umu-run"),
            paths.share.with_file_name("bin").join("umu-run"),
            "/usr/bin/umu-run".into(),
            "/usr/local/bin/umu-run".into(),
        ]);
    candidates.into_iter().any(|p| {
        host.resolve_root(&p)
            .and_then(|p| host.file_info(&p))
            .is_ok_and(|info| info.executable_bits)
    })
}

fn named(
    host: &(impl Host + ?Sized),
    paths: &Paths,
    game: &Game,
    name: &str,
) -> Result<(Layout, Option<PathBuf>), CollectionIssue> {
    if name.len() > 255
        || name.trim() != name
        || matches!(name, "." | "..")
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(CollectionIssue::UnsafePath);
    }
    let data = game
        .library_index
        .as_ref()
        .map(|i| i.data_root.clone())
        .unwrap_or_else(|| paths.data.join("lutris"));
    let wine = lutris_library::configured_path(
        host,
        &game.config_root,
        "runner_dir",
        data.join("runners"),
    )?
    .join("wine");
    let mut dirs = BTreeSet::new();
    let mut config_checked = false;
    let roots = super::discovery::steam_roots(paths, InstallationKind::Native)
        .into_iter()
        .chain(super::discovery::steam_roots(paths, InstallationKind::Snap))
        .chain(super::discovery::steam_roots(
            paths,
            InstallationKind::Flatpak,
        ))
        .chain([
            paths.share.join("steam"),
            PathBuf::from("/usr/local/share/steam"),
        ]);
    for root in roots {
        let root = match host.resolve_root(&root) {
            Ok(p) => p,
            Err(CollectionIssue::Missing) => continue,
            Err(e) => return Err(e),
        };
        if !config_checked {
            match host.resolve_root(&root.join("steamapps")) {
                Ok(_) => {
                    extra_libraries(host, &root, &mut dirs)?;
                    config_checked = true;
                }
                Err(CollectionIssue::Missing) => (),
                Err(e) => return Err(e),
            }
        }
        dirs.extend([root.join("steamapps"), root.join("compatibilitytools.d")]);
    }
    let candidates = dirs
        .iter()
        .flat_map(|p| [p.join("common"), p.clone()])
        .chain([wine.clone()]);
    let mut matches = BTreeSet::new();
    for base in candidates {
        let root = match host.resolve_root(&base.join(name)) {
            Ok(p) => p,
            Err(CollectionIssue::Missing) => continue,
            Err(e) => return Err(e),
        };
        if file(host, &root.join("proton"))? {
            matches.insert(root);
        }
    }
    if matches.len() > 1 {
        return Err(CollectionIssue::Ambiguous);
    }
    if let Some(root) = matches.pop_first() {
        if file(host, &root.join("dist/bin/wine"))? || file(host, &root.join("files/bin/wine"))? {
            return Ok((Layout::Proton, Some(root)));
        }
        return Err(CollectionIssue::Missing);
    }
    let candidate = wine.join(name);
    let root = match host.resolve_root(&candidate) {
        Ok(resolved) => resolved,
        Err(CollectionIssue::Missing) => return Err(CollectionIssue::Missing),
        Err(e) => return Err(e),
    };
    if file(host, &root.join("bin/wine"))? {
        return Ok((Layout::Wine, Some(root)));
    }
    Err(CollectionIssue::Missing)
}

fn named_in_local_wine_dir<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
    game: &Game,
    name: &str,
) -> Result<(Layout, Option<PathBuf>), CollectionIssue> {
    if name.is_empty()
        || name.len() > 200
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', '\0'])
    {
        return Err(CollectionIssue::UnsafePath);
    }
    let data = game
        .library_index
        .as_ref()
        .map(|i| i.data_root.clone())
        .unwrap_or_else(|| paths.data.join("lutris"));
    let wine = lutris_library::configured_path(
        host,
        &game.config_root,
        "runner_dir",
        data.join("runners"),
    )?
    .join("wine");
    let root = match host.resolve_root(&wine.join(name)) {
        Ok(p) => p,
        Err(CollectionIssue::Missing) => return Err(CollectionIssue::NotCollected),
        Err(e) => return Err(e),
    };
    if file(host, &root.join("proton"))?
        && (file(host, &root.join("dist/bin/wine"))? || file(host, &root.join("files/bin/wine"))?)
    {
        return Ok((Layout::Proton, Some(root)));
    }
    if file(host, &root.join("bin/wine"))? {
        return Ok((Layout::Wine, Some(root)));
    }
    Err(CollectionIssue::NotCollected)
}

fn resolve_latest_ge_proton<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
    game: &Game,
) -> Option<PathBuf> {
    let data = game
        .library_index
        .as_ref()
        .map(|i| i.data_root.clone())
        .unwrap_or_else(|| paths.data.join("lutris"));
    let mut search_dirs = Vec::new();
    if let Ok(runner_dir) =
        lutris_library::configured_path(host, &game.config_root, "runner_dir", data.join("runners"))
    {
        search_dirs.push(runner_dir.join("proton"));
        search_dirs.push(runner_dir.join("wine"));
    }
    search_dirs.push(paths.data.join("Steam/compatibilitytools.d"));
    for root in super::discovery::steam_roots(paths, InstallationKind::Native)
        .into_iter()
        .chain(super::discovery::steam_roots(
            paths,
            InstallationKind::Flatpak,
        ))
        .chain(super::discovery::steam_roots(paths, InstallationKind::Snap))
        .chain([
            paths.share.join("steam"),
            PathBuf::from("/usr/local/share/steam"),
        ])
    {
        search_dirs.push(root.join("compatibilitytools.d"));
    }
    let mut best: Option<(String, PathBuf)> = None;
    for dir in search_dirs {
        let Ok(resolved_dir) = host.resolve_root(&dir) else {
            continue;
        };
        let Ok(entries) = host.list(&resolved_dir) else {
            continue;
        };
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            if !name.to_ascii_lowercase().starts_with("ge-proton") {
                continue;
            }
            let Ok(root) = host.resolve_root(&resolved_dir.join(&entry.name)) else {
                continue;
            };
            if file(host, &root.join("proton")).unwrap_or(false)
                && best.as_ref().is_none_or(|(prev, _)| name > prev.as_str())
            {
                best = Some((name.to_owned(), root));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub(crate) fn collect<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    local: Option<&Value>,
    runner: Option<&Value>,
) {
    let switch = |key| {
        saved(local, runner, key).map(|(v, source)| Switch {
            value: v.as_bool(),
            source,
        })
    };
    let selection = selector(local, runner);
    let result = selection.and_then(|(name, source)| {
        config.runner_selection = Some(RunnerSelection {
            name: display_name(name),
            source: source.into(),
            installation_found: false,
        });
        if config.tool_sources.contains_key("PROTONPATH") {
            return Ok((Layout::EnvironmentOverride, None));
        }
        match name {
            "ge-proton" => Ok((
                Layout::Dynamic,
                resolve_latest_ge_proton(c.host, paths, game),
            )),
            "system" | "winehq-devel" | "winehq-staging" | "wine-development" => {
                Ok((Layout::System, None))
            }
            _ if name.starts_with("System wine-") => Ok((Layout::System, None)),
            _ if game.instance.installation != InstallationKind::Native => {
                if name == "custom" {
                    Err(CollectionIssue::NotCollected)
                } else {
                    named_in_local_wine_dir(c.host, paths, game, name)
                }
            }
            "custom" => {
                let exe = adapters::path(
                    saved(local, runner, "custom_wine_path").and_then(|(v, _)| v.as_str()),
                )
                .ok_or(CollectionIssue::UnsafePath)?;
                if !file(c.host, &exe)? {
                    return Err(CollectionIssue::Missing);
                }
                // A custom executable can be anywhere. Only the standard bin/wine layout identifies a root to inspect.
                let root = exe
                    .parent()
                    .filter(|p| p.ends_with("bin") && exe.ends_with("wine"))
                    .and_then(Path::parent)
                    .map(Path::to_owned);
                Ok((Layout::Custom, root))
            }
            name => named(c.host, paths, game, name),
        }
    });
    let (layout, issue) = match result {
        Ok((layout, root)) => {
            config.runner = root;
            if let Some(s) = &mut config.runner_selection {
                s.installation_found =
                    matches!(layout, Layout::Custom | Layout::Wine | Layout::Proton)
                        || (layout == Layout::Dynamic && config.runner.is_some());
            }
            (layout, None)
        }
        Err(issue) => {
            gap(&mut c.gaps, Area::Runner, "lutris.wine.installation", issue);
            (Layout::Unresolved, Some(issue))
        }
    };
    let source_origin = |source: ControlSource| -> &'static str {
        match source {
            ControlSource::LutrisGame => "lutris.game",
            _ => "lutris.runner",
        }
    };
    let is_proton_runner = layout == Layout::Proton
        || layout == Layout::Dynamic
        || config.chain.umu_requested
        || config.runner_selection.as_ref().is_some_and(|s| {
            let low = s.name.to_ascii_lowercase();
            low.contains("proton") || low.contains("umu")
        });

    let dxvk_switch = switch("dxvk");
    let vkd3d_switch = switch("vkd3d");
    let esync_switch = switch("esync");
    let fsync_switch = switch("fsync");
    let nvapi_switch = switch("nvapi").or_else(|| switch("dxvk_nvapi"));
    let eac_switch = switch("eac");
    let battleye_switch = switch("battleye");
    let wayland_switch = switch("wayland");
    let hdr_switch = switch("hdr");

    for (tool_key, sw) in [
        ("lutris.wine.dxvk", &dxvk_switch),
        ("lutris.wine.vkd3d", &vkd3d_switch),
        ("lutris.wine.esync", &esync_switch),
        ("lutris.wine.fsync", &fsync_switch),
        ("lutris.wine.nvapi", &nvapi_switch),
        ("lutris.wine.eac", &eac_switch),
        ("lutris.wine.battleye", &battleye_switch),
        ("lutris.wine.wayland", &wayland_switch),
        ("lutris.wine.hdr", &hdr_switch),
    ] {
        if let Some(Switch { value: Some(b), .. }) = sw {
            config
                .tools
                .insert(tool_key.into(), gsa_core::model::SettingValue::Boolean(*b));
        }
    }

    if is_proton_runner {
        if let Some(Switch {
            value: Some(false),
            source,
        }) = esync_switch
        {
            adapters::env(config, &["PROTON_NO_ESYNC=1".into()], source_origin(source));
        }
        if let Some(Switch {
            value: Some(false),
            source,
        }) = fsync_switch
        {
            adapters::env(config, &["PROTON_NO_FSYNC=1".into()], source_origin(source));
        }
        if let Some(Switch {
            value: Some(true),
            source,
        }) = wayland_switch
        {
            adapters::env(
                config,
                &["PROTON_ENABLE_WAYLAND=1".into()],
                source_origin(source),
            );
        }
        if let Some(Switch {
            value: Some(true),
            source,
        }) = hdr_switch
        {
            adapters::env(
                config,
                &["PROTON_ENABLE_HDR=1".into()],
                source_origin(source),
            );
        }
        let steamrt3 = paths.data.join("umu/steamrt3");
        let steamrt3_present = c.host.resolve_root(&steamrt3).is_ok()
            || c.host.list(&steamrt3).is_ok()
            || c.host.file_info(&steamrt3.join("run")).is_ok();
        config.tools.insert(
            "umu.runtime_present".into(),
            gsa_core::model::SettingValue::Boolean(steamrt3_present),
        );
    }

    if let Some(profile) = &mut config.launcher_configuration {
        let dll_overrides = [local, runner]
            .into_iter()
            .flatten()
            .filter_map(|p| p.get("overrides"))
            .any(|v| v.as_object().is_none_or(|m| !m.is_empty()));
        profile.wine = Some(Setup {
            layout,
            issue,
            dxvk: dxvk_switch,
            vkd3d: vkd3d_switch,
            dll_overrides,
            umu_found: layout == Layout::Proton && umu_found(c.host, paths, game),
        });
    }
}
