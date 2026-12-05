//! Saved Lutris Wine choices and matching files. No launcher or runner is executed.
use super::{
    adapters::{self, Collector, Configuration},
    discovery::Paths,
    io::Host,
    launcher_config::ControlSource,
    lutris_library,
    model::*,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const REFERENCE: &str = "C044 · Lutris Wine selector, installed layouts and graphics controls\nhttps://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py\nhttps://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/util/wine/proton.py";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub value: Option<bool>,
    pub source: ControlSource,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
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
            && report.facts.runner.origin == crate::model::Origin::RunnerMetadata
        {
            let family = match report.facts.runner.family {
                crate::model::ComponentFamily::CachyosProton => Some("CachyOS Proton"),
                crate::model::ComponentFamily::ValveProton => Some("Valve Proton"),
                crate::model::ComponentFamily::ProtonExperimental => Some("Proton Experimental"),
                crate::model::ComponentFamily::GeProton => Some("GE-Proton"),
                _ => None,
            };
            let version = String::from(report.facts.runner.version.clone());
            if let Some(family) = family
                && version != "unknown"
            {
                return format!("{family} {version}");
            }
        }
        report
            .runner_selection
            .as_ref()
            .map_or("Unknown selector", |s| match s.name.as_str() {
                "GE-Proton (Latest)" => "GE-Proton (Latest)",
                "System Wine" => "System Wine",
                "Custom Wine" => "Custom Wine",
                other => display_name(other),
            })
            .into()
    }
    pub fn source(&self, report: &AutomaticReport) -> &'static str {
        match report.runner_selection.as_ref().map(|s| s.source.as_str()) {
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

fn display_name(name: &str) -> &str {
    match name {
        "ge-proton" => "GE-Proton (Latest)",
        "system" | "wine-development" | "winehq-devel" | "winehq-staging" => "System Wine",
        _ if name.starts_with("System wine-") => "System Wine",
        "custom" => "Custom Wine",
        "Proton-CachyOS Latest" | "Proton-CachyOS Latest-x86_64_v3" | "Proton - Experimental" => {
            name
        }
        _ if [
            "GE-Proton",
            "Proton ",
            "lutris-GE-Proton",
            "wine-ge-",
            "lutris-",
            "wine-staging-",
        ]
        .iter()
        .any(|prefix| {
            name.strip_prefix(prefix).is_some_and(|version| {
                let v = ["-x86_64", "-i386", "-x86_64_v3"]
                    .iter()
                    .find_map(|suffix| version.strip_suffix(suffix))
                    .unwrap_or(version);
                !v.is_empty()
                    && v.len() <= 18
                    && v.bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-'))
                    && v.bytes().next().is_some_and(|b| b.is_ascii_digit())
            })
        }) =>
        {
            name
        }
        _ => "Named Wine/Proton runner",
    }
}

/// Resolve aliases only for fixed candidates. Never iterate games, binaries or arbitrary installations.
fn file(host: &impl Host, path: &Path) -> Result<bool, CollectionIssue> {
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
    host: &impl Host,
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
            } else if keys.len() > 1 && key.starts_with("BaseInstallFolder_") {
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
fn umu_found(host: &impl Host, paths: &Paths, game: &Game) -> bool {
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
        paths.share.join("umu"),
        "/usr/local/share/umu".into(),
        "/opt/umu".into(),
    ];
    let candidates = directories
        .iter()
        .flat_map(|p| [p.join("umu-run"), p.join("umu_run.py")])
        .chain([
            paths.share.with_file_name("bin").join("umu-run"),
            "/usr/local/bin/umu-run".into(),
        ]);
    candidates.into_iter().any(|p| {
        host.resolve_root(&p)
            .and_then(|p| host.file_info(&p))
            .is_ok_and(|info| info.executable_bits)
    })
}

fn named(
    host: &impl Host,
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
    let roots = [
        ".steam/debian-installation",
        ".steam",
        ".local/share/steam",
        ".local/share/Steam",
        "snap/steam/common/.local/share/Steam",
        ".steam/steam",
        ".var/app/com.valvesoftware.Steam/data/steam",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ]
    .map(|r| paths.home.join(r));
    for root in roots.into_iter().chain([
        paths.share.join("steam"),
        PathBuf::from("/usr/local/share/steam"),
    ]) {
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
    let root = wine.join(name);
    if file(host, &root.join("bin/wine"))? {
        return Ok((Layout::Wine, Some(root)));
    }
    Err(CollectionIssue::Missing)
}

fn named_in_local_wine_dir<H: Host>(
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

pub(super) fn collect<H: Host>(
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
            name: display_name(name).into(),
            source: source.into(),
            installation_found: false,
        });
        if config.tool_sources.contains_key("PROTONPATH") {
            return Ok((Layout::EnvironmentOverride, None));
        }
        match name {
            "ge-proton" => Ok((Layout::Dynamic, None)),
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
                    matches!(layout, Layout::Custom | Layout::Wine | Layout::Proton);
            }
            (layout, None)
        }
        Err(issue) => {
            gap(&mut c.gaps, Area::Runner, "lutris.wine.installation", issue);
            (Layout::Unresolved, Some(issue))
        }
    };
    if let Some(profile) = &mut config.launcher_configuration {
        let dll_overrides = [local, runner]
            .into_iter()
            .flatten()
            .filter_map(|p| p.get("overrides"))
            .any(|v| v.as_object().is_none_or(|m| !m.is_empty()));
        profile.wine = Some(Setup {
            layout,
            issue,
            dxvk: switch("dxvk"),
            vkd3d: switch("vkd3d"),
            dll_overrides,
            umu_found: layout == Layout::Proton && umu_found(c.host, paths, game),
        });
    }
}
