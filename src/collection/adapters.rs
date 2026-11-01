use super::{
    discovery::Paths,
    formats,
    io::{Host, Kind, MAX_CONFIG},
    model::*,
};
use crate::{launch, model::*, versions::VersionLabel};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Configuration {
    pub identity_changed: bool,
    pub profile: LaunchProfile,
    pub sources: BTreeMap<EnvironmentKey, String>,
    pub prefix: Option<PathBuf>,
    pub runner: Option<PathBuf>,
    pub tool_paths: BTreeMap<String, PathBuf>,
    pub tool_sources: BTreeMap<String, String>,
    pub path_issues: BTreeMap<String, CollectionIssue>,
    pub tools: BTreeMap<String, SettingValue>,
    pub game_declarations: BTreeMap<String, SettingValue>,
    pub nvapi_declarations: BTreeMap<String, super::NvapiDeclaration>,
    pub chain: LaunchChain,
    pub runner_selection: Option<RunnerSelection>,
    pub execution: Execution,
}
impl Configuration {
    pub(crate) fn native_scope(&self) -> bool {
        self.execution.platform == LaunchPlatform::NativeLinux
    }
}
pub(crate) struct Collector<'a, H> {
    pub host: &'a H,
    pub observations: Vec<Observation>,
    pub gaps: Vec<Gap>,
}
impl<'a, H: Host> Collector<'a, H> {
    pub fn new(host: &'a H) -> Self {
        Self {
            host,
            observations: Vec::new(),
            gaps: Vec::new(),
        }
    }
    pub fn bytes(
        &mut self,
        path: &Path,
        area: Area,
        source: &str,
    ) -> Result<Vec<u8>, CollectionIssue> {
        self.optional_bytes(path, area, source)?.ok_or_else(|| {
            gap(&mut self.gaps, area, source, CollectionIssue::Missing);
            CollectionIssue::Missing
        })
    }
    /// Probe an optional configuration location without treating its absence as
    /// evidence of missing applicable configuration. All other failures stay visible.
    pub fn optional_bytes(
        &mut self,
        path: &Path,
        area: Area,
        source: &str,
    ) -> Result<Option<Vec<u8>>, CollectionIssue> {
        match self.host.read(path, MAX_CONFIG) {
            Ok(data) => {
                self.observations.push(Observation {
                    source: source.into(),
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some(data.hash),
                });
                Ok(Some(data.bytes))
            }
            Err(CollectionIssue::Missing) => Ok(None),
            Err(issue) => {
                gap(&mut self.gaps, area, source, issue);
                Err(issue)
            }
        }
    }
    pub fn doc(
        &mut self,
        path: &Path,
        area: Area,
        source: &str,
        format: &str,
    ) -> Result<Value, CollectionIssue> {
        let bytes = self.bytes(path, area, source)?;
        let result = match format {
            "vdf" => formats::vdf(&bytes),
            "yaml" => formats::yaml(&bytes),
            _ => formats::json(&bytes),
        };
        if let Err(issue) = result {
            gap(&mut self.gaps, area, source, issue);
        }
        result
    }
}

pub(super) fn env(config: &mut Configuration, assignments: &[String], source: &str) {
    let parsed = launch::parse("", assignments);
    if parsed.diagnostics.contains(&Diagnostic::InputTooLarge) {
        config.profile.diagnostics.extend(parsed.diagnostics);
        return;
    }
    config.profile.diagnostics.extend(parsed.diagnostics);
    for (key, mut fact) in parsed.environment {
        fact.origin = Origin::LauncherConfig;
        config.profile.environment.insert(key, fact);
        config.sources.insert(key, source.into());
    }
    for item in assignments {
        if let Some((key, value)) = item.split_once('=') {
            super::nvapi::declaration(config, key, value, source);
        }
        if let Some((key, value)) = item.split_once('=')
            && matches!(
                key,
                "MANGOHUD_CONFIGFILE" | "DXVK_CONFIG_FILE" | "WINEPREFIX" | "PROTONPATH"
            )
        {
            config.tool_paths.remove(key);
            config.path_issues.remove(key);
            config.tool_sources.insert(key.into(), source.into());
            if let Some(path) = path(Some(value)) {
                config.tool_paths.insert(key.into(), path);
            } else {
                config.path_issues.insert(
                    key.into(),
                    if value.is_empty() {
                        CollectionIssue::Missing
                    } else {
                        CollectionIssue::UnsafePath
                    },
                );
            }
        }
    }
}
pub(super) fn options(config: &mut Configuration, options: &str, source: &str) {
    let parsed = launch::parse(options, &[]);
    let supported = !parsed
        .diagnostics
        .contains(&Diagnostic::UnsupportedLaunchSyntax)
        && !parsed.diagnostics.contains(&Diagnostic::InputTooLarge);
    config.profile.diagnostics.extend(parsed.diagnostics);
    for (key, mut fact) in parsed.environment {
        fact.origin = Origin::LauncherConfig;
        config.profile.environment.insert(key, fact);
        config.sources.insert(key, source.into());
    }
    if supported && let Some(tokens) = launch::tokens(options) {
        let paths: Vec<_> = tokens
            .into_iter()
            .map(|(s, _)| s)
            .filter(|s| {
                s.starts_with("MANGOHUD_CONFIGFILE=")
                    || s.starts_with("DXVK_CONFIG_FILE=")
                    || s.starts_with("WINEPREFIX=")
                    || s.starts_with("PROTONPATH=")
                    || s.split_once('=')
                        .is_some_and(|(key, _)| super::nvapi::is_key(key))
            })
            .collect();
        env(config, &paths, source);
    }
}
pub(super) fn path(value: Option<&str>) -> Option<PathBuf> {
    value
        .filter(|v| crate::guard::physical_syntax(Path::new(v)) && v.len() <= 4096 && *v != "/")
        .map(PathBuf::from)
}
fn map_env(value: Option<&Value>) -> Result<Vec<String>, CollectionIssue> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.is_null() {
        return Ok(Vec::new());
    }
    let map = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    map.iter()
        .map(|(key, value)| {
            value
                .as_str()
                .map(|v| format!("{key}={v}"))
                .ok_or(CollectionIssue::UnsupportedFormat)
        })
        .collect()
}
fn unclear(config: &mut Configuration) {
    config
        .profile
        .diagnostics
        .insert(Diagnostic::UnsupportedLaunchSyntax);
}

pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
) -> Configuration {
    let mut config = Configuration::default();
    let result = match game.instance.launcher {
        Launcher::Steam => steam(c, paths, game, &mut config),
        Launcher::Faugus => faugus(c, paths, game, &mut config),
        Launcher::Lutris => lutris(c, game, &mut config),
        Launcher::Heroic => heroic(c, game, &mut config),
        Launcher::Manual => Ok(()),
    };
    if let Err(issue) = result {
        gap(&mut c.gaps, Area::Launcher, "selected_configuration", issue);
        if matches!(issue, CollectionIssue::Changed | CollectionIssue::Ambiguous) {
            config = Configuration {
                identity_changed: true,
                ..Default::default()
            };
        }
        unclear(&mut config);
    }
    if let Some(prefix) = config.tool_paths.get("WINEPREFIX") {
        config.prefix = Some(prefix.clone());
    }
    if let Some(runner) = config.tool_paths.get("PROTONPATH") {
        config.runner = Some(runner.clone());
        config.execution = Execution::default();
        config.runner_selection = Some(RunnerSelection {
            name: "Explicit PROTONPATH".into(),
            source: config
                .tool_sources
                .get("PROTONPATH")
                .cloned()
                .unwrap_or_default(),
            installation_found: false,
        });
    }
    for (key, issue) in &config.path_issues {
        let source = config
            .tool_sources
            .get(key)
            .map(String::as_str)
            .unwrap_or("launch");
        gap(
            &mut c.gaps,
            Area::Launcher,
            &format!("{source}.{key}"),
            *issue,
        );
        if key == "WINEPREFIX" {
            config.prefix = None;
        }
        if key == "PROTONPATH" {
            config.runner = None;
            config.execution = Execution::default();
            config.runner_selection = Some(RunnerSelection {
                name: "Explicit PROTONPATH".into(),
                source: source.into(),
                installation_found: false,
            });
        }
    }
    gap(
        &mut c.gaps,
        Area::Launcher,
        "inherited_process_environment",
        CollectionIssue::NotCollected,
    );
    gap(
        &mut c.gaps,
        Area::Launcher,
        "installed_launcher_build",
        CollectionIssue::UnknownVersion,
    );
    if config
        .profile
        .diagnostics
        .contains(&Diagnostic::UnsupportedLaunchSyntax)
    {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "launch_chain",
            CollectionIssue::UnsupportedChain,
        );
        // The launcher-selected runner and prefix are independently collected
        // declarations. An opaque wrapper does not erase that evidence.
        config.tool_paths.clear();
    }
    if game.instance.launcher == Launcher::Steam {
        super::steam_execution::dependency(c, &mut config, game);
    }
    if config.execution.platform == LaunchPlatform::NativeLinux {
        // Linux runtime directories are not Wine/Proton distributions. Keep any
        // independently recorded path declarations, but do not scan them as PE runners.
    } else if let Some(root) = config.runner.clone() {
        runner_metadata(c, &root, &mut config);
    } else if !config
        .runner_selection
        .as_ref()
        .is_some_and(|s| s.name == "Native (no compatibility tool)")
    {
        gap(
            &mut c.gaps,
            Area::Runner,
            "selected_runner",
            CollectionIssue::UnknownVersion,
        );
    }
    config
}

fn steam<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    let manifest = c.doc(&game.index, Area::Launcher, "steam.manifest", "vdf")?;
    let state = manifest
        .get("appstate")
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if formats::string(state, &["appid"]) != Some(&game.local_id)
        || formats::string(state, &["installdir"])
            != game.installation.file_name().and_then(|s| s.to_str())
        || formats::string(state, &["buildid"]) != game.build.as_deref()
    {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    config.prefix = game
        .index
        .parent()
        .map(|p| p.join("compatdata").join(&game.local_id).join("pfx"));
    let accounts = match c.host.list(&game.launcher_root.join("userdata")) {
        Ok(v) => v,
        Err(issue) => {
            gap(&mut c.gaps, Area::Launcher, "steam.accounts", issue);
            Vec::new()
        }
    };
    let mut choices = Vec::new();
    let mut accounts_incomplete = false;
    for account in accounts {
        if account.kind != Kind::Directory
            || !account
                .name
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
        {
            continue;
        }
        let file = game
            .launcher_root
            .join("userdata")
            .join(account.name)
            .join("config/localconfig.vdf");
        let value = match c.doc(&file, Area::Launcher, "steam.launch_options", "vdf") {
            Ok(v) => v,
            Err(_) => {
                accounts_incomplete = true;
                continue;
            }
        };
        let apps = formats::at(
            &value,
            &["userlocalconfigstore", "software", "valve", "steam", "apps"],
        );
        if apps.is_some_and(|v| !v.is_object()) {
            accounts_incomplete = true;
            continue;
        }
        let selected = apps.and_then(|v| v.get(&game.local_id));
        let launch = selected.and_then(|v| v.get("launchoptions"));
        if launch.is_some_and(|v| !v.is_string()) {
            accounts_incomplete = true;
            continue;
        }
        choices.push(launch.and_then(Value::as_str).unwrap_or("").to_owned());
        if choices.len() > 32 {
            accounts_incomplete = true;
            gap(
                &mut c.gaps,
                Area::Launcher,
                "steam.accounts",
                CollectionIssue::Limit,
            );
            break;
        }
    }
    if choices.is_empty() {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "steam.launch_options",
            CollectionIssue::Missing,
        );
    } else if accounts_incomplete || choices.iter().any(|s| s != &choices[0]) {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "steam.account_selection",
            CollectionIssue::Ambiguous,
        );
    } else {
        super::chain::collect(
            c,
            config,
            &choices[0],
            &game.installation,
            "steam.launch_options",
        );
    }
    let Ok(value) = c.doc(
        &game.launcher_root.join("config/config.vdf"),
        Area::Launcher,
        "steam.compatibility_mapping",
        "vdf",
    ) else {
        return Ok(());
    };
    super::steam::resolve(c, paths, game, config, &value);
    Ok(())
}

pub(super) fn find_runner<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    steam_root: &Path,
    name: &str,
) -> Result<Option<(PathBuf, LaunchPlatform)>, CollectionIssue> {
    let mut matches = Vec::new();
    for directory in [
        steam_root.join("compatibilitytools.d"),
        paths.share.join("steam/compatibilitytools.d"),
    ] {
        let directory = match c.host.resolve_root(&directory) {
            Ok(directory) => directory,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => return Err(issue),
        };
        let entries = c.host.list(&directory)?;
        if entries.len() > 128 {
            return Err(CollectionIssue::Limit);
        }
        for entry in entries {
            if !matches!(entry.kind, Kind::Directory | Kind::Symlink) {
                continue;
            }
            let root = c.host.resolve_root(&directory.join(entry.name))?;
            let data = match c.host.read(&root.join("compatibilitytool.vdf"), MAX_CONFIG) {
                Ok(data) => data,
                Err(CollectionIssue::Missing) => continue,
                Err(issue) => return Err(issue),
            };
            let value = formats::vdf(&data.bytes)?;
            let Some(tool) = formats::at(
                &value,
                &[
                    "compatibilitytools",
                    "compat_tools",
                    &name.to_ascii_lowercase(),
                ],
            ) else {
                continue;
            };
            let install = formats::string(tool, &["install_path"])
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            if install != "." {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            if !matches.iter().any(|(path, _)| path == &root) {
                matches.push((root, super::steam_execution::declared_platform(tool)));
                c.observations.push(Observation {
                    source: "runner.compatibilitytool".into(),
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some(data.hash),
                });
            }
        }
    }
    if matches.len() > 1 {
        return Err(CollectionIssue::Ambiguous);
    }
    Ok(matches.pop())
}

fn faugus<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    let index = c.doc(&game.index, Area::Launcher, "faugus.game", "json")?;
    let selected: Vec<_> = index
        .as_array()
        .ok_or(CollectionIssue::UnsupportedFormat)?
        .iter()
        .filter(|v| formats::string(v, &["gameid"]) == Some(&game.local_id))
        .collect();
    if selected.len() != 1 {
        return Err(CollectionIssue::Ambiguous);
    }
    let selected = selected[0];
    if path(formats::string(selected, &["path"])) != game.executable {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    let global = c
        .doc(
            &game.config_root.join("config.json"),
            Area::Launcher,
            "faugus.global",
            "json",
        )
        .unwrap_or(Value::Null);
    match c.doc(
        &game.config_root.join("envar.json"),
        Area::Launcher,
        "faugus.environment",
        "json",
    ) {
        Ok(value) => {
            let assignments = value
                .as_array()
                .ok_or(CollectionIssue::UnsupportedFormat)?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(|s| {
                            s.split_once('=')
                                .map(|(k, v)| format!("{}={}", k.trim(), v.trim()))
                                .unwrap_or_default()
                        })
                        .ok_or(CollectionIssue::UnsupportedFormat)
                })
                .collect::<Result<Vec<_>, _>>()?;
            env(
                config,
                &assignments
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>(),
                "faugus.environment",
            );
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => return Err(issue),
    }
    let launch = formats::string(selected, &["launch_arguments"])
        .unwrap_or("")
        .replace(['\n', '\r'], " ");
    options(
        config,
        &format!("{launch} %command%"),
        "faugus.launch_arguments",
    );
    for field in ["pre_launch", "post_launch", "addapp"] {
        if formats::string(selected, &[field]).is_some_and(|v| !v.is_empty()) {
            unclear(config);
        }
    }
    config.prefix = path(formats::string(selected, &["prefix"]));
    for (field, tool) in [
        ("mangohud", "mangohud.launcher_requested"),
        ("gamemode", "gamemode.launcher_requested"),
    ] {
        declaration(
            config,
            selected
                .get(field)
                .filter(|v| v.as_str() != Some("Default"))
                .or_else(|| global.get(field)),
            tool,
        );
    }
    let selected_runner = formats::string(selected, &["runner"]).unwrap_or("");
    let runner = if selected_runner == "Default" {
        formats::string(&global, &["default-runner"]).unwrap_or("")
    } else {
        selected_runner
    };
    config.runner = if runner == "Proton-CachyOS (System)" {
        c.host
            .resolve_root(
                &paths
                    .share
                    .join("steam/compatibilitytools.d/proton-cachyos-slr"),
            )
            .ok()
    } else if let Some(root) = path(Some(runner)) {
        c.host.resolve_root(&root).ok()
    } else if runner.contains("Latest") || runner.is_empty() {
        None
    } else {
        // Resolving named choices needs Faugus' native/Flatpak Steam preference
        // and installation policy. Do not open another integration speculatively.
        gap(
            &mut c.gaps,
            Area::Runner,
            "faugus.named_runner_choice",
            CollectionIssue::NotCollected,
        );
        None
    };
    Ok(())
}

fn lutris<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    if let Some(index) = &game.library_index {
        let path = super::lutris_library::location(c.host, &game.config_root, &index.data_root)?;
        if path != index.path {
            return Err(CollectionIssue::Changed);
        }
        let library = super::lutris_library::read(c.host, &path)?;
        if !library.games.contains_key(&game.local_id) {
            return Err(CollectionIssue::Changed);
        }
        c.observations.push(Observation {
            source: "lutris.library_index".into(),
            method: Method::Index,
            kind: FactKind::Included,
            sha256: Some(library.sha256),
        });
    } else {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "lutris.library_membership",
            CollectionIssue::NotCollected,
        );
    }
    let selected = c.doc(&game.index, Area::Launcher, "lutris.game", "yaml")?;
    let runner =
        formats::string(&selected, &["runner"]).ok_or(CollectionIssue::UnsupportedFormat)?;
    if !matches!(runner, "wine" | "linux") {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let raw_exe =
        formats::string(&selected, &["game", "exe"]).ok_or(CollectionIssue::UnsupportedFormat)?;
    let dir = path(formats::string(&selected, &["game", "working_dir"]))
        .or_else(|| Path::new(raw_exe).parent().map(Path::to_owned));
    if dir.as_ref() != Some(&game.installation) {
        return Err(CollectionIssue::Changed);
    }
    let exe = dir.map(|dir| dir.join(raw_exe));
    if exe != game.executable {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    for (file, source) in [
        (game.launcher_root.join("system.yml"), "lutris.system"),
        (
            game.launcher_root
                .join("runners")
                .join(format!("{runner}.yml")),
            "lutris.runner",
        ),
    ] {
        match c.doc(&file, Area::Launcher, source, "yaml") {
            Ok(value) => {
                env(
                    config,
                    &map_env(formats::at(&value, &["system", "env"]))?,
                    source,
                );
                if ["prefix_command", "prelaunch_command", "postexit_command"]
                    .iter()
                    .any(|field| {
                        formats::string(&value, &["system", field]).is_some_and(|v| !v.is_empty())
                    })
                {
                    unclear(config);
                }
            }
            Err(CollectionIssue::Missing) => {}
            Err(issue) => return Err(issue),
        }
    }
    env(
        config,
        &map_env(formats::at(&selected, &["system", "env"]))?,
        "lutris.game",
    );
    for field in ["prefix_command", "prelaunch_command", "postexit_command"] {
        if formats::string(&selected, &["system", field]).is_some_and(|v| !v.is_empty()) {
            unclear(config);
        }
    }
    config.prefix = path(formats::string(&selected, &["game", "prefix"]));
    config.runner = path(formats::string(&selected, &["wine", "custom_wine_path"]))
        .and_then(|p| p.parent()?.parent().map(Path::to_owned));
    gap(
        &mut c.gaps,
        Area::Launcher,
        "lutris.runner_defaults",
        CollectionIssue::NotCollected,
    );
    Ok(())
}

fn heroic<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    let installed = c.doc(&game.index, Area::Launcher, "heroic.installed", "json")?;
    if path(formats::string(
        &installed,
        &[&game.local_id, "install_path"],
    )) != Some(game.installation.clone())
    {
        return Err(CollectionIssue::Changed);
    }
    if formats::string(&installed, &[&game.local_id, "executable"])
        .map(|exe| game.installation.join(exe))
        != game.executable
    {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    let id = identifier(&game.local_id).ok_or(CollectionIssue::UnsafePath)?;
    let global = c.doc(
        &game.config_root.join("config.json"),
        Area::Launcher,
        "heroic.global",
        "json",
    )?;
    if !matches!(formats::string(&global, &["version"]), None | Some("v0")) {
        return Err(CollectionIssue::UnknownVersion);
    }
    let selected = c.doc(
        &game
            .config_root
            .join("GamesConfig")
            .join(format!("{id}.json")),
        Area::Launcher,
        "heroic.game",
        "json",
    )?;
    if !matches!(
        formats::string(&selected, &["version"]),
        None | Some("v0" | "v0.1")
    ) {
        return Err(CollectionIssue::UnknownVersion);
    }
    let game_values = selected
        .get(&game.local_id)
        .and_then(Value::as_object)
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let defaults = global
        .get("defaultSettings")
        .and_then(Value::as_object)
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let get = |key: &str| game_values.get(key).or_else(|| defaults.get(key));
    if let Some(value) = get("enviromentOptions") {
        let mut assignments = Vec::new();
        for item in value.as_array().ok_or(CollectionIssue::UnsupportedFormat)? {
            assignments.push(format!(
                "{}={}",
                formats::string(item, &["key"]).ok_or(CollectionIssue::UnsupportedFormat)?,
                formats::string(item, &["value"]).ok_or(CollectionIssue::UnsupportedFormat)?
            ));
        }
        env(
            config,
            &assignments,
            if game_values.contains_key("enviromentOptions") {
                "heroic.game"
            } else {
                "heroic.global"
            },
        );
    }
    if get("wrapperOptions").is_some_and(|v| v.as_array().is_none_or(|v| !v.is_empty()))
        || get("beforeLaunchScriptPath")
            .and_then(Value::as_str)
            .is_some_and(|v| !v.is_empty())
    {
        unclear(config);
    }
    config.prefix = path(get("winePrefix").and_then(Value::as_str));
    for (field, tool) in [
        ("showMangohud", "mangohud.launcher_requested"),
        ("useGameMode", "gamemode.launcher_requested"),
    ] {
        declaration(config, get(field), tool);
    }
    config.runner = path(
        get("wineVersion")
            .and_then(|v| v.get("bin"))
            .and_then(Value::as_str),
    )
    .and_then(|p| p.parent().map(Path::to_owned));
    gap(
        &mut c.gaps,
        Area::Launcher,
        "heroic.non_epic_stores_and_defaults",
        CollectionIssue::NotCollected,
    );
    Ok(())
}

fn runner_metadata<H: Host>(c: &mut Collector<'_, H>, root: &Path, config: &mut Configuration) {
    let root = match c.host.resolve_root(root) {
        Ok(root) => root,
        Err(issue) => {
            config.runner = None;
            if let Some(selection) = &mut config.runner_selection {
                selection.installation_found = false;
            }
            gap(&mut c.gaps, Area::Runner, "runner.root", issue);
            return;
        }
    };
    config.runner = Some(root.clone());
    if let Some(selection) = &mut config.runner_selection {
        selection.installation_found = true;
    }
    if let Ok(bytes) = c.bytes(&root.join("version"), Area::Runner, "runner.version") {
        let text = std::str::from_utf8(&bytes).unwrap_or("").trim();
        let token = text.split_whitespace().last().unwrap_or("");
        let (family, label) = (
            ComponentFamily::Unknown,
            token.strip_prefix("proton-").unwrap_or(token),
        );
        if let Ok(version) = VersionLabel::new(label) {
            config.profile.runner = ComponentIdentity {
                family,
                version,
                revision: None,
                origin: Origin::RunnerMetadata,
            };
        }
    }
    gap(
        &mut c.gaps,
        Area::Runner,
        "runner.exact_revision_and_effective_prefix_copies",
        CollectionIssue::ComponentIdentityUnknown,
    );
}

fn declaration(config: &mut Configuration, value: Option<&Value>, key: &str) {
    let value = value.and_then(|v| {
        v.as_bool().or_else(|| match v.as_str()? {
            "True" | "true" => Some(true),
            "False" | "false" => Some(false),
            _ => None,
        })
    });
    if let Some(value) = value {
        config
            .tools
            .insert(key.into(), SettingValue::Boolean(value));
    }
}
