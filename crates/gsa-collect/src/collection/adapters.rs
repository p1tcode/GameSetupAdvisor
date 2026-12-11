use super::{
    discovery::Paths,
    formats,
    io::{Host, Kind, MAX_CONFIG},
    model::*,
};
use gsa_core::{launch, model::*};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) const MAX_LOCALCONFIG: u64 = 32 * 1024 * 1024;

#[derive(Default)]
pub struct Configuration {
    pub identity_changed: bool,
    pub profile: LaunchProfile,
    pub sources: BTreeMap<EnvironmentKey, String>,
    pub environment_layers: Vec<super::environment::Layer>,
    pub goverlay_profiles: Vec<super::environment::GoverlayProfile>,
    pub prefix: Option<PathBuf>,
    pub runner: Option<PathBuf>,
    pub runner_components: Vec<super::graphics::Metadata>,
    pub runner_app_defaults: Option<RunnerAppDefaults>,
    pub local_protonfixes: Vec<LocalProtonfix>,
    pub runner_capabilities: Option<RunnerCapabilities>,
    pub anti_cheat_hints: Vec<AntiCheatHint>,
    pub mod_hygiene: Option<ModHygieneReport>,
    pub d3d12_crash_evidence: Option<D3d12CrashEvidence>,
    pub tool_paths: BTreeMap<String, PathBuf>,
    pub tool_sources: BTreeMap<String, String>,
    // Private raw inputs are discarded after allowlisted projection.
    pub tool_environment: BTreeMap<String, String>,
    pub pacing: Vec<super::pacing::Layer>,
    pub pacing_environment: Vec<super::pacing::Layer>,
    pub graphics_configuration: Vec<super::graphics_config::Declaration>,
    pub proton_configuration: Vec<super::proton_config::Declaration>,
    pub launcher_configuration: Option<super::launcher_config::LauncherConfiguration>,
    pub wrapper_files: Vec<super::wrappers::WrapperFile>,
    pub path_issues: BTreeMap<String, CollectionIssue>,
    pub tools: BTreeMap<String, SettingValue>,
    pub game_declarations: BTreeMap<String, SettingValue>,
    pub game_probes: BTreeMap<String, GameProbe>,
    pub nvapi_declarations: BTreeMap<String, super::NvapiDeclaration>,
    pub tuning_declarations: BTreeMap<String, gsa_core::advice_model::Declaration>,
    pub chain: LaunchChain,
    pub runner_selection: Option<RunnerSelection>,
    pub execution: Execution,
}
impl Configuration {
    #[doc(hidden)]
    pub fn native_scope(&self) -> bool {
        self.execution.platform == LaunchPlatform::NativeLinux
    }
}
pub struct Collector<'a, H> {
    pub host: &'a H,
    pub observations: Vec<Observation>,
    pub gaps: Vec<Gap>,
    pub config_dir: Option<PathBuf>,
    pub home_dir: Option<PathBuf>,
    pub game_key: Option<String>,
}
impl<'a, H: Host> Collector<'a, H> {
    #[cfg(any(test, feature = "test-fixtures"))]
    #[doc(hidden)]
    pub fn new(host: &'a H) -> Self {
        Self {
            host,
            observations: Vec::new(),
            gaps: Vec::new(),
            config_dir: None,
            home_dir: None,
            game_key: None,
        }
    }
    pub fn with_paths(host: &'a H, paths: &Paths, game_key: &str) -> Self {
        Self {
            host,
            observations: Vec::new(),
            gaps: Vec::new(),
            config_dir: Some(paths.config.clone()),
            home_dir: Some(paths.home.clone()),
            game_key: Some(game_key.to_owned()),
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

#[doc(hidden)]
pub fn env(config: &mut Configuration, assignments: &[String], source: &str) {
    super::environment::record(&mut config.environment_layers, assignments, source);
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
            super::proton_config::record(
                &mut config.proton_configuration,
                key,
                value,
                source,
                super::pacing::Selection::Configured,
            );
            super::graphics_config::record(
                &mut config.graphics_configuration,
                key,
                value,
                source,
                super::pacing::Selection::Configured,
            );
            super::pacing::record(
                &mut config.pacing_environment,
                key,
                value,
                source,
                super::pacing::Selection::Configured,
            );
            if matches!(
                key,
                "MANGOHUD_CONFIG" | "MANGOHUD_FPS_LIMIT" | "DXVK_CONFIG"
            ) {
                config.tool_environment.insert(key.into(), value.into());
            }
            super::nvapi::declaration(config, key, value, source);
            if let Some(value) =
                gsa_core::advice_model::parse_advice_declaration(key, value, source)
            {
                config.tuning_declarations.insert(key.into(), value);
            }
        }
        if let Some((key, value)) = item.split_once('=')
            && matches!(
                key,
                "MANGOHUD_CONFIGFILE"
                    | "MANGOHUD_PRESETSFILE"
                    | "DXVK_CONFIG_FILE"
                    | "WINEPREFIX"
                    | "PROTONPATH"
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
#[cfg(test)]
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
            .take_while(|(s, _)| s != "%command%")
            .filter(|(_, plain)| *plain)
            .map(|(s, _)| s)
            .filter(|s| {
                s.starts_with("MANGOHUD_CONFIGFILE=")
                    || s.starts_with("MANGOHUD_PRESETSFILE=")
                    || s.starts_with("MANGOHUD_CONFIG=")
                    || s.starts_with("MANGOHUD_FPS_LIMIT=")
                    || s.starts_with("DXVK_CONFIG=")
                    || s.starts_with("DXVK_CONFIG_FILE=")
                    || s.starts_with("WINEPREFIX=")
                    || s.starts_with("PROTONPATH=")
                    || s.starts_with("VKD3D_LOW_LATENCY_OFFSET=")
                    || s.starts_with("STEAM_COMPAT_CONFIG=")
                    || s.split_once('=').is_some_and(|(key, _)| {
                        super::graphics_config::Key::from_name(key).is_some()
                            || super::proton_config::Key::from_name(key).is_some()
                    })
                    || s.split_once('=').is_some_and(|(key, _)| {
                        super::nvapi::is_key(key) || gsa_core::advice_model::is_advice_key(key)
                    })
            })
            .collect();
        env(config, &paths, source);
    }
}
pub(super) fn path(value: Option<&str>) -> Option<PathBuf> {
    value
        .filter(|v| gsa_storage::physical_syntax(Path::new(v)) && v.len() <= 4096 && *v != "/")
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
    let mut out = Vec::with_capacity(map.len());
    for (key, value) in map {
        if value.is_null() {
            continue;
        }
        let val = match value {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            _ => return Err(CollectionIssue::UnsupportedFormat),
        };
        out.push(format!("{key}={val}"));
    }
    Ok(out)
}
fn unclear(config: &mut Configuration) {
    config
        .profile
        .diagnostics
        .insert(Diagnostic::UnsupportedLaunchSyntax);
}

#[doc(hidden)]
pub fn collect<H: Host>(c: &mut Collector<'_, H>, paths: &Paths, game: &Game) -> Configuration {
    collect_with_snapshot(c, paths, game, None)
}

pub(crate) fn collect_with_snapshot<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    snapshot: Option<&super::host_snapshot::HostSnapshot>,
) -> Configuration {
    let mut config = Configuration::default();
    let result = match game.instance.launcher {
        Launcher::Steam => steam_with_snapshot(c, paths, game, &mut config, snapshot),
        Launcher::Faugus => faugus(c, paths, game, &mut config),
        Launcher::Lutris => lutris(c, paths, game, &mut config),
        Launcher::Heroic => heroic(c, game, &mut config),
        Launcher::Manual => Ok(()),
    };
    if let Some(profile) = &mut config.launcher_configuration {
        profile.complete = result.is_ok();
        profile.launch_unresolved = config
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax);
    }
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
        let source = config
            .tool_sources
            .get("PROTONPATH")
            .cloned()
            .unwrap_or_default();
        config.execution = Execution {
            platform: LaunchPlatform::Windows,
            compatibility: CompatibilityKind::WindowsCompatibility,
            source: Some(if source.is_empty() {
                "PROTONPATH".into()
            } else {
                format!("{source}.PROTONPATH")
            }),
            steam_runtime: None,
        };
        config.runner_selection = Some(RunnerSelection {
            name: "Explicit PROTONPATH".into(),
            source,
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

pub(super) fn active_steam_account_from_loginusers_value(
    doc: &Value,
    valid_accounts: &[String],
) -> Option<String> {
    const STEAM_ID64_BASE: u64 = 76561197960265728;
    let users = doc.get("users")?.as_object()?;
    let mut best: Option<(bool, u64, String)> = None;
    let mut most_recent_count = 0usize;
    for (id64_str, entry) in users {
        let Ok(id64) = id64_str.parse::<u64>() else {
            continue;
        };
        let Some(id3) = id64.checked_sub(STEAM_ID64_BASE) else {
            continue;
        };
        let id3_str = id3.to_string();
        if !valid_accounts.contains(&id3_str) {
            continue;
        }
        let most_recent = formats::string(entry, &["mostrecent"]) == Some("1");
        if most_recent {
            most_recent_count += 1;
        }
        let timestamp = formats::string(entry, &["timestamp"])
            .or_else(|| formats::string(entry, &["lastplayed"]))
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let candidate = (most_recent, timestamp, id3_str);
        if best
            .as_ref()
            .is_none_or(|cur| (candidate.0, candidate.1) > (cur.0, cur.1))
        {
            best = Some(candidate);
        }
    }
    if most_recent_count == 1 || best.as_ref().is_some_and(|(mr, ts, _)| *mr && *ts > 0) {
        best.map(|(_, _, id)| id)
    } else {
        None
    }
}

pub(super) fn parse_localconfig_launch_options(
    bytes: &[u8],
) -> Result<Option<BTreeMap<String, Option<String>>>, CollectionIssue> {
    let value = formats::vdf(bytes)?;
    let apps = formats::at(
        &value,
        &["userlocalconfigstore", "software", "valve", "steam", "apps"],
    );
    let Some(apps_val) = apps else {
        return Ok(Some(BTreeMap::new()));
    };
    let Some(apps_map) = apps_val.as_object() else {
        return Ok(None);
    };
    let mut out = BTreeMap::new();
    for (app_id, entry) in apps_map {
        match entry.get("launchoptions") {
            None => {}
            Some(v) => match v.as_str() {
                Some(s) => {
                    out.insert(app_id.clone(), Some(s.to_owned()));
                }
                None => {
                    out.insert(app_id.clone(), None);
                }
            },
        }
    }
    Ok(Some(out))
}

fn active_steam_account_from_loginusers<H: Host>(
    c: &mut Collector<'_, H>,
    launcher_root: &Path,
    valid_accounts: &[String],
) -> Option<String> {
    let doc = match c
        .host
        .read(&launcher_root.join("config/loginusers.vdf"), MAX_CONFIG)
    {
        Ok(data) => formats::vdf(&data.bytes).ok()?,
        Err(_) => return None,
    };
    active_steam_account_from_loginusers_value(&doc, valid_accounts)
}

fn steam_with_snapshot<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    snapshot: Option<&super::host_snapshot::HostSnapshot>,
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
    let mut valid_accounts = Vec::new();
    for account in accounts {
        if account.kind != Kind::Directory
            || account.name == "0"
            || !account
                .name
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
        {
            continue;
        }
        if let Some(name) = account.name.to_str() {
            valid_accounts.push(name.to_owned());
        }
    }
    let steam_snap = snapshot.and_then(|s| s.steam_roots.get(&game.launcher_root));
    let selected_accounts = if valid_accounts.len() > 1 {
        let active = if let Some(cached_login) = steam_snap.and_then(|s| s.loginusers_vdf.as_ref())
        {
            active_steam_account_from_loginusers_value(cached_login, &valid_accounts)
        } else {
            active_steam_account_from_loginusers(c, &game.launcher_root, &valid_accounts)
        };
        if let Some(active) = active {
            vec![active]
        } else {
            valid_accounts
        }
    } else {
        valid_accounts
    };
    let mut choices = Vec::new();
    let mut accounts_incomplete = false;
    for account_id in selected_accounts {
        if let Some(cached) = steam_snap.and_then(|s| s.localconfig_accounts.get(&account_id)) {
            c.observations.push(Observation {
                source: "steam.launch_options".into(),
                method: Method::Configuration,
                kind: FactKind::Configured,
                sha256: Some(cached.sha256.clone()),
            });
            match &cached.launch_options {
                None => {
                    accounts_incomplete = true;
                    continue;
                }
                Some(opts) => match opts.get(&game.local_id) {
                    Some(None) => {
                        accounts_incomplete = true;
                        continue;
                    }
                    Some(Some(s)) => choices.push(s.clone()),
                    None => choices.push(String::new()),
                },
            }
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
            continue;
        }
        let file = game
            .launcher_root
            .join("userdata")
            .join(&account_id)
            .join("config/localconfig.vdf");
        let value = match c.host.read(&file, MAX_LOCALCONFIG) {
            Ok(data) => {
                c.observations.push(Observation {
                    source: "steam.launch_options".into(),
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some(data.hash),
                });
                match formats::vdf(&data.bytes) {
                    Ok(v) => v,
                    Err(issue) => {
                        gap(&mut c.gaps, Area::Launcher, "steam.launch_options", issue);
                        accounts_incomplete = true;
                        continue;
                    }
                }
            }
            Err(issue) => {
                gap(&mut c.gaps, Area::Launcher, "steam.launch_options", issue);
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
    let owned_config_vdf;
    let config_vdf_ref = if let Some((val, hash)) = steam_snap.and_then(|s| s.config_vdf.as_ref()) {
        c.observations.push(Observation {
            source: "steam.compatibility_mapping".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some(hash.clone()),
        });
        val
    } else {
        let Ok(value) = c.doc(
            &game.launcher_root.join("config/config.vdf"),
            Area::Launcher,
            "steam.compatibility_mapping",
            "vdf",
        ) else {
            return Ok(());
        };
        owned_config_vdf = value;
        &owned_config_vdf
    };
    super::steam::resolve_with_cache(
        c,
        paths,
        game,
        config,
        config_vdf_ref,
        steam_snap.and_then(|s| s.appinfo.as_ref()),
    );
    Ok(())
}

pub(super) fn find_runner_with_name<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    steam_root: &Path,
    name: &str,
) -> Result<Option<(PathBuf, LaunchPlatform, Option<String>)>, CollectionIssue> {
    let mut matches: Vec<(PathBuf, LaunchPlatform, Option<String>)> = Vec::new();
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
            let root = match c.host.resolve_root(&directory.join(entry.name)) {
                Ok(root) => root,
                // Tolerate dangling symlinks in compatibilitytools.d without aborting discovery.
                Err(CollectionIssue::Missing) => continue,
                Err(issue) => return Err(issue),
            };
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
            let tool_root = if install == "." {
                root
            } else if gsa_storage::physical_syntax(Path::new(install)) {
                c.host.resolve_root(Path::new(install))?
            } else {
                return Err(CollectionIssue::UnsupportedFormat);
            };
            let display_name = formats::string(tool, &["display_name"])
                .and_then(super::steam::sanitize_runner_display_name);
            if !matches.iter().any(|(path, _, _)| path == &tool_root) {
                matches.push((
                    tool_root,
                    super::steam_execution::declared_platform(tool),
                    display_name,
                ));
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
    use super::launcher_config::{
        self, ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
    };
    config.launcher_configuration = Some(LauncherConfiguration::new(
        EnvironmentOrder::FaugusGlobalLast,
    ));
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
    let global = match c.doc(
        &game.config_root.join("config.json"),
        Area::Launcher,
        "faugus.global",
        "json",
    ) {
        Ok(value) => value,
        Err(CollectionIssue::Missing) => Value::Null,
        Err(issue) => return Err(issue),
    };
    // C040: generated settings precede per-game assignments, then envar.json
    // overrides both. Do not infer child-only GPU variables or execute helpers.
    let faugus_flag_on = |doc: &Value, field: &str| {
        doc.get(field).and_then(Value::as_bool) == Some(true)
            || matches!(
                formats::string(doc, &[field]),
                Some("True" | "true" | "TRUE")
            )
    };
    for (field, key) in [
        ("wayland-driver", "PROTON_ENABLE_WAYLAND"),
        ("wow64-enabled", "PROTON_USE_WOW64"),
    ] {
        if faugus_flag_on(&global, field) {
            env(config, &[format!("{key}=1")], "faugus.global_settings");
        }
    }
    if formats::string(selected, &["sdl_enabled"]) == Some("sdl_enabled")
        || selected.get("sdl_enabled").and_then(Value::as_bool) == Some(true)
    {
        env(
            config,
            &["PROTON_PREFER_SDL=1".into()],
            "faugus.game_settings",
        );
    }
    let launch = formats::string(selected, &["launch_arguments"])
        .unwrap_or("")
        .replace(['\n', '\r'], " ");
    super::chain::collect_faugus_arguments(
        c,
        config,
        &launch,
        &game.installation,
        "faugus.launch_arguments",
    );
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
    for field in ["pre_launch", "post_launch", "addapp"] {
        if formats::string(selected, &[field]).is_some_and(|v| !v.is_empty()) {
            unclear(config);
        }
    }
    if faugus_flag_on(selected, "addapp_enabled")
        || formats::string(selected, &["addapp_enabled"])
            .is_some_and(|v| !v.is_empty() && !matches!(v, "False" | "false" | "FALSE" | "0"))
    {
        unclear(config);
    }
    config.prefix = path(formats::string(selected, &["prefix"]));
    for key in [LauncherControl::MangoHud, LauncherControl::GameMode] {
        let field = key.field(Launcher::Faugus);
        // The reviewed command builder reads this game record's checkbox flags.
        // Global UI defaults are not an inherited launch-time checkbox value.
        launcher_config::control(config, key, selected.get(field), ControlSource::FaugusGame);
    }
    let selected_runner = formats::string(selected, &["runner"]).unwrap_or("");
    let runner = if selected_runner == "Default" {
        formats::string(&global, &["default-runner"]).unwrap_or("")
    } else {
        selected_runner
    };
    if runner == "Linux-Native" && !config.tool_sources.contains_key("PROTONPATH") {
        config.execution = Execution {
            platform: LaunchPlatform::NativeLinux,
            compatibility: CompatibilityKind::Unknown,
            source: Some("faugus.game.runner".into()),
            steam_runtime: None,
        };
        config.prefix = None;
    } else if runner != "Steam" || config.tool_sources.contains_key("PROTONPATH") {
        config.execution = Execution {
            platform: LaunchPlatform::Windows,
            compatibility: CompatibilityKind::WindowsCompatibility,
            source: Some("faugus.game.runner".into()),
            steam_runtime: None,
        };
    }
    config.runner = if runner == "Linux-Native" || runner == "Steam" {
        None
    } else if runner == "Proton-CachyOS (System)" {
        c.host
            .resolve_root(
                &paths
                    .share
                    .join("steam/compatibilitytools.d/proton-cachyos-slr"),
            )
            .or_else(|_| {
                c.host.resolve_root(
                    &paths
                        .share
                        .join("steam/compatibilitytools.d/proton-cachyos"),
                )
            })
            .ok()
    } else if let Some(root) = path(Some(runner)) {
        c.host.resolve_root(&root).ok()
    } else if runner.is_empty() || runner == "Default" {
        None
    } else {
        resolve_faugus_named_runner(c, paths, runner)
    };
    if let Some(name) = super::steam::sanitize_runner_display_name(runner)
        && !matches!(runner, "Default" | "Steam" | "Linux-Native")
    {
        config.runner_selection = Some(RunnerSelection {
            name,
            source: if selected_runner == "Default" {
                "faugus.global.default_runner".into()
            } else {
                "faugus.game.runner".into()
            },
            installation_found: config.runner.is_some(),
        });
    }
    Ok(())
}

fn resolve_faugus_named_runner<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    runner: &str,
) -> Option<PathBuf> {
    if runner.contains(['/', '\\', '\0']) || runner == "." || runner == ".." {
        return None;
    }
    let clean = runner.strip_suffix(" (System)").unwrap_or(runner).trim();
    let lower_clean = clean.to_ascii_lowercase();
    let mut search_dirs = Vec::new();
    for steam_root in super::discovery::steam_roots(paths, false)
        .into_iter()
        .chain(super::discovery::steam_roots(paths, true))
        .chain([
            paths.share.join("steam"),
            PathBuf::from("/usr/local/share/steam"),
        ])
    {
        search_dirs.push(steam_root.join("compatibilitytools.d"));
    }
    search_dirs.push(paths.data.join("faugus-launcher/runners"));
    search_dirs.push(paths.data.join("umu"));

    for dir in &search_dirs {
        let Ok(resolved_dir) = c.host.resolve_root(dir) else {
            continue;
        };
        let Ok(entries) = c.host.list(&resolved_dir) else {
            continue;
        };
        let mut best_latest: Option<(String, PathBuf)> = None;
        for entry in entries.into_iter().take(128) {
            if !matches!(entry.kind, Kind::Directory | Kind::Symlink) {
                continue;
            }
            let Some(name_str) = entry.name.to_str() else {
                continue;
            };
            let Ok(root) = c.host.resolve_root(&resolved_dir.join(&entry.name)) else {
                continue;
            };
            let is_exact = name_str.eq_ignore_ascii_case(clean)
                || name_str.eq_ignore_ascii_case(runner)
                || (lower_clean == "proton-cachyos" && name_str == "proton-cachyos-slr");
            if is_exact {
                return Some(root);
            }
            if lower_clean.contains("latest")
                && let Some(prefix) = lower_clean.strip_suffix("latest").map(str::trim)
                && !prefix.is_empty()
                && name_str.to_ascii_lowercase().starts_with(prefix)
                && best_latest
                    .as_ref()
                    .is_none_or(|(prev, _)| name_str > prev.as_str())
            {
                best_latest = Some((name_str.to_owned(), root));
            }
        }
        if let Some((_, best)) = best_latest {
            return Some(best);
        }
    }
    gap(
        &mut c.gaps,
        Area::Runner,
        "faugus.named_runner_choice",
        CollectionIssue::NotCollected,
    );
    None
}

fn lutris<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    use super::launcher_config::{
        self, ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
    };
    config.launcher_configuration =
        Some(LauncherConfiguration::new(EnvironmentOrder::LutrisCascade));
    config.identity_changed = true;
    let indexed_runner = if let Some(index) = &game.library_index {
        let path = super::lutris_library::location(c.host, &game.config_root, &index.data_root)?;
        if path != index.path {
            return Err(CollectionIssue::Changed);
        }
        let library = super::lutris_library::read(c.host, &path)?;
        let entry = library
            .games
            .get(&game.local_id)
            .ok_or(CollectionIssue::Changed)?;
        if entry.runner != index.runner {
            return Err(CollectionIssue::Changed);
        }
        c.observations.push(Observation {
            source: "lutris.library_index".into(),
            method: Method::Index,
            kind: FactKind::Included,
            sha256: Some(library.sha256),
        });
        entry.runner
    } else {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "lutris.library_membership",
            CollectionIssue::NotCollected,
        );
        None
    };
    let selected = c.doc(&game.index, Area::Launcher, "lutris.game", "yaml")?;
    use super::lutris_library::Runner;
    let (runner, source) = match indexed_runner {
        Some(Runner::Wine) => ("wine", "lutris.library.runner"),
        Some(Runner::Linux) => ("linux", "lutris.library.runner"),
        Some(Runner::Other) => return Err(CollectionIssue::UnsupportedFormat),
        None => (
            formats::string(&selected, &["runner"]).ok_or(CollectionIssue::UnsupportedFormat)?,
            "lutris.game.runner",
        ),
    };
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
    config.execution = Execution {
        platform: if runner == "linux" {
            LaunchPlatform::NativeLinux
        } else {
            LaunchPlatform::Windows
        },
        compatibility: if runner == "linux" {
            CompatibilityKind::None
        } else {
            CompatibilityKind::WindowsCompatibility
        },
        source: Some(source.into()),
        steam_runtime: None,
    };
    let mut selected_hooks = BTreeMap::new();
    let mut runner_wine = None;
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
                if source == "lutris.runner" {
                    runner_wine = value.get("wine").cloned();
                }
                env(
                    config,
                    &map_env(formats::at(&value, &["system", "env"]))?,
                    source,
                );
                for key in [
                    LauncherControl::GameMode,
                    LauncherControl::MangoHud,
                    LauncherControl::Gamescope,
                ] {
                    launcher_config::control(
                        config,
                        key,
                        formats::at(&value, &["system", key.field(Launcher::Lutris)]),
                        if source == "lutris.system" {
                            ControlSource::LutrisSystem
                        } else {
                            ControlSource::LutrisRunner
                        },
                    );
                }
                for field in ["prefix_command", "prelaunch_command", "postexit_command"] {
                    if let Some(value) = formats::at(&value, &["system", field]) {
                        selected_hooks.insert(field, (value.clone(), source));
                    }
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
        if let Some(value) = formats::at(&selected, &["system", field]) {
            selected_hooks.insert(field, (value.clone(), "lutris.game"));
        }
    }
    for (field, (value, hook_source)) in &selected_hooks {
        if value.is_null() {
            continue;
        }
        let Some(text) = value.as_str() else {
            unclear(config);
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if *field == "prefix_command" {
            let parsed_ok = gsa_core::launch::tokens_detail(trimmed).is_some_and(|words| {
                super::chain::collect_prefix_wrappers(
                    c,
                    config,
                    &words,
                    &game.installation,
                    hook_source,
                )
            });
            if !parsed_ok {
                unclear(config);
            }
        } else {
            unclear(config);
        }
    }
    for key in [
        LauncherControl::GameMode,
        LauncherControl::MangoHud,
        LauncherControl::Gamescope,
    ] {
        launcher_config::control(
            config,
            key,
            formats::at(&selected, &["system", key.field(Launcher::Lutris)]),
            ControlSource::LutrisGame,
        );
    }
    if runner == "wine" {
        config.prefix = path(formats::string(&selected, &["game", "prefix"]));
        super::lutris_wine::collect(
            c,
            paths,
            game,
            config,
            selected.get("wine"),
            runner_wine.as_ref(),
        );
    }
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
    use super::launcher_config::{
        self, ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
    };
    config.launcher_configuration = Some(LauncherConfiguration::new(
        EnvironmentOrder::HeroicGlobalList,
    ));
    config.identity_changed = true;
    let installed = c.doc(&game.index, Area::Launcher, "heroic.installed", "json")?;
    let installed_entry = heroic_installed_entry(&game.index, &installed, game)?;
    if installed_entry.install_path != Some(game.installation.clone())
        || installed_entry.executable != game.executable
    {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    let id = identifier(&game.local_id)
        .filter(|s| s != "." && s != "..")
        .ok_or(CollectionIssue::UnsafePath)?;
    let global = c.doc(
        &game.config_root.join("config.json"),
        Area::Launcher,
        "heroic.global",
        "json",
    )?;
    if let Some(ver) = formats::string(&global, &["version"])
        && !matches!(ver, "v0" | "v0.1")
    {
        if ver.starts_with("v0.") {
            gap(
                &mut c.gaps,
                Area::Launcher,
                "heroic.global",
                CollectionIssue::UnknownVersion,
            );
        } else {
            return Err(CollectionIssue::UnknownVersion);
        }
    }
    let empty_game_values = serde_json::Map::new();
    let selected = match c.doc(
        &game
            .config_root
            .join("GamesConfig")
            .join(format!("{id}.json")),
        Area::Launcher,
        "heroic.game",
        "json",
    ) {
        Ok(value) => {
            if let Some(ver) = formats::string(&value, &["version"])
                && !matches!(ver, "v0" | "v0.1")
            {
                if ver.starts_with("v0.") {
                    gap(
                        &mut c.gaps,
                        Area::Launcher,
                        "heroic.game",
                        CollectionIssue::UnknownVersion,
                    );
                } else {
                    return Err(CollectionIssue::UnknownVersion);
                }
            }
            Some(value)
        }
        Err(CollectionIssue::Missing) => None,
        Err(issue) => return Err(issue),
    };
    let game_values = match &selected {
        Some(sel) => sel
            .get(&game.local_id)
            .and_then(Value::as_object)
            .ok_or(CollectionIssue::UnsupportedFormat)?,
        None => &empty_game_values,
    };
    let defaults = global
        .get("defaultSettings")
        .and_then(Value::as_object)
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let get = |key: &str| game_values.get(key).or_else(|| defaults.get(key));
    let source_for = |key: &str| {
        if game_values.contains_key(key) {
            "heroic.game"
        } else {
            "heroic.global"
        }
    };
    if game_values.contains_key("enviromentOptions")
        && let Some(launcher) = config.launcher_configuration.as_mut()
    {
        launcher.environment_order = EnvironmentOrder::HeroicGameList;
    }
    let mut env_assignments = Vec::new();
    if let Some(value) = get("enviromentOptions") {
        for item in value.as_array().ok_or(CollectionIssue::UnsupportedFormat)? {
            let key = formats::string(item, &["key"])
                .ok_or(CollectionIssue::UnsupportedFormat)?
                .trim();
            let val =
                formats::string(item, &["value"]).ok_or(CollectionIssue::UnsupportedFormat)?;
            if key.is_empty() {
                continue;
            }
            env_assignments.push(format!("{key}={val}"));
        }
    }
    let env_has_protonpath = env_assignments.iter().any(|s| s.starts_with("PROTONPATH="));
    if let Some(wrappers_val) = get("wrapperOptions") {
        let mut all_ok = true;
        let mut wrapper_tokens = Vec::new();
        if let Some(items) = wrappers_val.as_array() {
            for item in items {
                let Some(obj) = item.as_object() else {
                    all_ok = false;
                    break;
                };
                let exe = obj
                    .get("exe")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                let args = obj
                    .get("args")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if exe.is_empty() && args.is_empty() {
                    continue;
                }
                if exe.is_empty() || exe.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
                    all_ok = false;
                    break;
                }
                wrapper_tokens.push(gsa_core::launch::Token {
                    text: exe.to_owned(),
                    unquoted_name: true,
                    plain: true,
                });
                if !args.is_empty() {
                    let Some(arg_tokens) = gsa_core::launch::tokens_detail(args) else {
                        all_ok = false;
                        break;
                    };
                    wrapper_tokens.extend(arg_tokens);
                }
            }
        } else {
            all_ok = false;
        }
        if !all_ok
            || (!wrapper_tokens.is_empty()
                && !super::chain::collect_prefix_wrappers(
                    c,
                    config,
                    &wrapper_tokens,
                    &game.installation,
                    source_for("wrapperOptions"),
                ))
        {
            unclear(config);
        }
    }
    if get("beforeLaunchScriptPath")
        .and_then(Value::as_str)
        .is_some_and(|v| !v.is_empty())
    {
        unclear(config);
    }
    config.prefix = path(get("winePrefix").and_then(Value::as_str));
    for key in [LauncherControl::MangoHud, LauncherControl::GameMode] {
        let field = key.field(Launcher::Heroic);
        launcher_config::control(
            config,
            key,
            get(field),
            if game_values.contains_key(field) {
                ControlSource::HeroicGame
            } else {
                ControlSource::HeroicGlobal
            },
        );
    }
    if let Some(gs_obj) = get("gamescope").and_then(Value::as_object) {
        let gs_enabled = [
            "enable",
            "enableLimiter",
            "enableUpscaling",
            "enableForceGrabCursor",
            "enableHDR",
            "enableAdaptiveSync",
        ]
        .iter()
        .any(|k| gs_obj.get(*k).and_then(Value::as_bool) == Some(true))
            || gs_obj
                .get("additionalOptions")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
        let gs_source = if game_values.contains_key("gamescope") {
            ControlSource::HeroicGame
        } else {
            ControlSource::HeroicGlobal
        };
        launcher_config::control(
            config,
            LauncherControl::Gamescope,
            Some(&Value::Bool(gs_enabled)),
            gs_source,
        );
        if gs_enabled {
            let mut tokens = Vec::new();
            for (json_key, flag) in [
                ("w", "-w"),
                ("h", "-h"),
                ("W", "-W"),
                ("H", "-H"),
                ("r", "-r"),
                ("fpsLimit", "-r"),
            ] {
                if let Some(val) = gs_obj.get(json_key).and_then(|v| {
                    v.as_u64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(|s| s.trim().to_owned()))
                }) && !val.is_empty()
                    && val.bytes().all(|b| b.is_ascii_digit())
                {
                    tokens.push(gsa_core::launch::Token {
                        text: flag.into(),
                        unquoted_name: true,
                        plain: true,
                    });
                    tokens.push(gsa_core::launch::Token {
                        text: val,
                        unquoted_name: true,
                        plain: true,
                    });
                }
            }
            for (json_key, flag) in [
                ("enableForceGrabCursor", "--force-grab-cursor"),
                ("enableHDR", "--hdr-enabled"),
                ("enableAdaptiveSync", "--adaptive-sync"),
                ("enableUpscaling", "-F"),
            ] {
                if gs_obj.get(json_key).and_then(Value::as_bool) == Some(true) {
                    tokens.push(gsa_core::launch::Token {
                        text: flag.into(),
                        unquoted_name: true,
                        plain: true,
                    });
                    if flag == "-F" {
                        tokens.push(gsa_core::launch::Token {
                            text: "fsr".into(),
                            unquoted_name: true,
                            plain: true,
                        });
                    }
                }
            }
            if let Some(extra) = gs_obj
                .get("additionalOptions")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && let Some(extra_tokens) = gsa_core::launch::tokens_detail(extra)
            {
                tokens.extend(extra_tokens);
            }
            tokens.push(gsa_core::launch::Token {
                text: "--".into(),
                unquoted_name: true,
                plain: true,
            });
            let mut at = 0usize;
            if let Some(mut inv) = super::gamescope::parse(&tokens, &mut at) {
                inv.wrapper_index = config.chain.wrappers.len();
                inv.source = if game_values.contains_key("gamescope") {
                    "heroic.game.gamescope".into()
                } else {
                    "heroic.global.gamescope".into()
                };
                config.chain.wrappers.push(Wrapper::Gamescope);
                config.chain.gamescope.push(inv);
            }
        }
    }
    if let Some(args) = get("launcherArgs")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Some(arg_tokens) = gsa_core::launch::tokens_detail(args)
    {
        for tok in arg_tokens {
            if super::chain::safe_trailing_arg(&tok.text, tok.plain)
                && config.chain.trailing_args.len() < 32
                && !config.chain.trailing_args.contains(&tok.text)
            {
                config.chain.trailing_args.push(tok.text);
            } else {
                config.chain.omitted_trailing_args = true;
            }
        }
    }
    for (field, tool_key) in [
        ("autoInstallDxvk", "heroic.autoInstallDxvk"),
        ("autoInstallVkd3d", "heroic.autoInstallVkd3d"),
        ("autoInstallDxvkNvapi", "heroic.autoInstallNvapi"),
        ("autoInstallNvapi", "heroic.autoInstallNvapi"),
        ("enableFSR", "heroic.enableFSR"),
        ("eacRuntime", "heroic.eacRuntime"),
        ("battlEyeRuntime", "heroic.battlEyeRuntime"),
    ] {
        if let Some(b) = get(field).and_then(Value::as_bool) {
            config
                .tools
                .insert(tool_key.into(), SettingValue::Boolean(b));
        }
    }
    let wine_version_obj = get("wineVersion").and_then(Value::as_object);
    config.runner = path(
        wine_version_obj
            .and_then(|v| v.get("bin"))
            .and_then(Value::as_str),
    )
    .and_then(|p| {
        let parent = p.parent()?;
        if parent.file_name().and_then(|n| n.to_str()) == Some("bin")
            && p.file_name().and_then(|n| n.to_str()) == Some("wine")
        {
            parent.parent().map(Path::to_owned)
        } else {
            Some(parent.to_owned())
        }
    });
    if let Some(name) = wine_version_obj
        .and_then(|v| v.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        config.runner_selection = Some(RunnerSelection {
            name: name.into(),
            source: if game_values.contains_key("wineVersion") {
                "heroic.game.wine_version".into()
            } else {
                "heroic.global.wine_version".into()
            },
            installation_found: false,
        });
    }
    let installed_platform = installed_entry.platform;
    let game_wine_override = game_values
        .get("wineVersion")
        .and_then(Value::as_object)
        .is_some_and(|wine| {
            wine.get("bin")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
                || wine
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| matches!(t.to_ascii_lowercase().as_str(), "wine" | "proton"))
        });
    let wine_version_declared = wine_version_obj.is_some_and(|wine| {
        wine.get("bin")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
            || wine
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| matches!(t.to_ascii_lowercase().as_str(), "wine" | "proton"))
    });
    let is_proton_runner = wine_version_obj.is_some_and(|wine| {
        wine.get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| t.eq_ignore_ascii_case("proton"))
            || wine
                .get("bin")
                .and_then(Value::as_str)
                .is_some_and(|b| b.ends_with("/proton"))
    });
    let wine_prefix_declared = config.prefix.is_some()
        || get("winePrefix")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
    let is_native_linux = installed_platform.is_some_and(|p| p.eq_ignore_ascii_case("linux"))
        && !game_wine_override
        && !env_has_protonpath
        && !config.tool_sources.contains_key("PROTONPATH");

    // Apply Heroic's built-in UI toggles before explicit `enviromentOptions` so
    // explicit user environment overrides always win on key collision.
    if !is_native_linux {
        if is_proton_runner {
            if get("enableWineWayland").and_then(Value::as_bool) == Some(true) {
                env(
                    config,
                    &["PROTON_ENABLE_WAYLAND=1".into()],
                    source_for("enableWineWayland"),
                );
            }
            if get("enableHDR").and_then(Value::as_bool) == Some(true)
                || get("hdrMode")
                    .and_then(Value::as_str)
                    .is_some_and(|m| m.eq_ignore_ascii_case("force"))
            {
                let src = if game_values.contains_key("enableHDR")
                    || game_values.contains_key("hdrMode")
                {
                    "heroic.game"
                } else {
                    "heroic.global"
                };
                env(config, &["PROTON_ENABLE_HDR=1".into()], src);
            }
            if get("enableWoW64").and_then(Value::as_bool) == Some(true) {
                env(
                    config,
                    &["PROTON_USE_WOW64=1".into()],
                    source_for("enableWoW64"),
                );
            }
            if get("enableFsync").and_then(Value::as_bool) == Some(false) {
                env(
                    config,
                    &["PROTON_NO_FSYNC=1".into()],
                    source_for("enableFsync"),
                );
            }
            if get("enableEsync").and_then(Value::as_bool) == Some(false) {
                env(
                    config,
                    &["PROTON_NO_ESYNC=1".into()],
                    source_for("enableEsync"),
                );
            }
        }
        if get("enableDXVKFpsLimit").and_then(Value::as_bool) == Some(true)
            && let Some(cap) = get("DXVKFpsCap").and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                    .filter(|n| *n > 0)
            })
        {
            env(
                config,
                &[format!("DXVK_FRAME_RATE={cap}")],
                source_for("enableDXVKFpsLimit"),
            );
        }
    }
    if get("nvidiaPrime").and_then(Value::as_bool) == Some(true) {
        env(
            config,
            &[
                "__NV_PRIME_RENDER_OFFLOAD=1".into(),
                "__GLX_VENDOR_LIBRARY_NAME=nvidia".into(),
            ],
            source_for("nvidiaPrime"),
        );
    }
    if !env_assignments.is_empty() {
        env(config, &env_assignments, source_for("enviromentOptions"));
    }

    if is_native_linux {
        config.execution = Execution {
            platform: LaunchPlatform::NativeLinux,
            compatibility: CompatibilityKind::None,
            source: Some("heroic.installed.platform".into()),
            steam_runtime: None,
        };
        config.prefix = None;
        config.runner = None;
        config.runner_selection = None;
    } else if installed_platform.is_some_and(|p| {
        matches!(
            p.to_ascii_lowercase().as_str(),
            "windows" | "win32" | "win64"
        )
    }) {
        config.execution = Execution {
            platform: LaunchPlatform::Windows,
            compatibility: CompatibilityKind::WindowsCompatibility,
            source: Some("heroic.installed.platform".into()),
            steam_runtime: None,
        };
    } else if wine_version_declared
        || wine_prefix_declared
        || config.tool_sources.contains_key("PROTONPATH")
    {
        let source = if wine_version_declared {
            if game_values.contains_key("wineVersion") {
                "heroic.game.wine_version"
            } else {
                "heroic.global.wine_version"
            }
        } else if wine_prefix_declared {
            if game_values.contains_key("winePrefix") {
                "heroic.game.wine_prefix"
            } else {
                "heroic.global.wine_prefix"
            }
        } else {
            "heroic.protonpath"
        };
        config.execution = Execution {
            platform: LaunchPlatform::Windows,
            compatibility: CompatibilityKind::WindowsCompatibility,
            source: Some(source.into()),
            steam_runtime: None,
        };
    }
    gap(
        &mut c.gaps,
        Area::Launcher,
        "heroic.runner_defaults",
        CollectionIssue::NotCollected,
    );
    Ok(())
}

struct HeroicInstalledEntry<'a> {
    install_path: Option<PathBuf>,
    executable: Option<PathBuf>,
    platform: Option<&'a str>,
}

fn heroic_installed_entry<'a>(
    index: &Path,
    installed: &'a Value,
    game: &Game,
) -> Result<HeroicInstalledEntry<'a>, CollectionIssue> {
    if index.ends_with("gog_store/installed.json") {
        let entries = installed
            .get("installed")
            .and_then(Value::as_array)
            .or_else(|| installed.as_array())
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let matches: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry.get("is_dlc").and_then(Value::as_bool) != Some(true)
                    && formats::string(entry, &["appName"])
                        .or_else(|| formats::string(entry, &["app_name"]))
                        == Some(game.local_id.as_str())
            })
            .collect();
        let entry = match matches.as_slice() {
            [] => return Err(CollectionIssue::Changed),
            [single] => *single,
            _ => return Err(CollectionIssue::Ambiguous),
        };
        return Ok(HeroicInstalledEntry {
            install_path: path(formats::string(entry, &["install_path"])),
            executable: formats::string(entry, &["executable"])
                .filter(|exe| !exe.is_empty())
                .map(|exe| game.installation.join(exe)),
            platform: formats::string(entry, &["platform"]),
        });
    }

    if index.ends_with("nile_config/installed.json")
        || index.ends_with("nile_config/nile/installed.json")
    {
        let entries = installed
            .as_array()
            .or_else(|| installed.get("installed").and_then(Value::as_array))
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let matches: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry.get("is_dlc").and_then(Value::as_bool) != Some(true)
                    && formats::string(entry, &["id"])
                        .or_else(|| formats::string(entry, &["appName"]))
                        .or_else(|| formats::string(entry, &["app_name"]))
                        == Some(game.local_id.as_str())
            })
            .collect();
        let entry = match matches.as_slice() {
            [] => return Err(CollectionIssue::Changed),
            [single] => *single,
            _ => return Err(CollectionIssue::Ambiguous),
        };
        return Ok(HeroicInstalledEntry {
            install_path: path(
                formats::string(entry, &["path"])
                    .or_else(|| formats::string(entry, &["install_path"])),
            ),
            executable: formats::string(entry, &["executable"])
                .filter(|exe| !exe.is_empty())
                .map(|exe| game.installation.join(exe)),
            platform: formats::string(entry, &["platform"]).or(Some("windows")),
        });
    }

    if index.ends_with("sideload_apps/library.json") {
        let entries = installed
            .get("games")
            .and_then(Value::as_array)
            .or_else(|| installed.as_array())
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let matches: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry.get("is_installed").and_then(Value::as_bool) != Some(false)
                    && formats::string(entry, &["app_name"])
                        .or_else(|| formats::string(entry, &["appName"]))
                        == Some(game.local_id.as_str())
            })
            .collect();
        let entry = match matches.as_slice() {
            [] => return Err(CollectionIssue::Changed),
            [single] => *single,
            _ => return Err(CollectionIssue::Ambiguous),
        };
        let install = entry.get("install").unwrap_or(entry);
        if install.get("is_dlc").and_then(Value::as_bool) == Some(true)
            || entry.get("is_dlc").and_then(Value::as_bool) == Some(true)
        {
            return Err(CollectionIssue::Changed);
        }
        let platform = formats::string(install, &["platform"])
            .or_else(|| formats::string(entry, &["platform"]));
        if platform.is_some_and(|p| p.eq_ignore_ascii_case("browser")) {
            return Err(CollectionIssue::Changed);
        }
        let exe_raw = formats::string(install, &["executable"])
            .or_else(|| formats::string(entry, &["executable"]))
            .filter(|exe| !exe.is_empty());
        let folder_raw = formats::string(entry, &["folder_name"])
            .or_else(|| formats::string(install, &["install_path"]))
            .or_else(|| formats::string(entry, &["install_path"]))
            .filter(|f| !f.is_empty());
        let install_path = if let Some(folder) = folder_raw {
            path(Some(folder))
        } else {
            path(exe_raw).and_then(|p| p.parent().map(Path::to_owned))
        };
        return Ok(HeroicInstalledEntry {
            install_path,
            executable: exe_raw.map(|exe| game.installation.join(exe)),
            platform,
        });
    }

    // Epic Games (Legendary)
    let entry = installed
        .get(&game.local_id)
        .filter(|e| e.get("is_dlc").and_then(Value::as_bool) != Some(true))
        .ok_or(CollectionIssue::Changed)?;
    Ok(HeroicInstalledEntry {
        install_path: path(formats::string(entry, &["install_path"])),
        executable: formats::string(entry, &["executable"])
            .filter(|exe| !exe.is_empty())
            .map(|exe| game.installation.join(exe)),
        platform: formats::string(entry, &["platform"]),
    })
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
    super::runner::metadata(c, &root, config);
    gap(
        &mut c.gaps,
        Area::Runner,
        "runner.whole_build_and_effective_prefix_copies",
        CollectionIssue::ComponentIdentityUnknown,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::{discovery, io::ReadOnly};
    use std::fs;

    fn write_test_file(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn test_paths(home: &Path) -> Paths {
        Paths {
            home: home.to_path_buf(),
            config: home.join(".config"),
            data: home.join(".local/share"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        }
    }

    #[test]
    fn heroic_adapters_collect_gog_nile_and_sideload_configs_and_detect_identity_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let heroic_dir = home.join(".config/heroic");
        let paths = test_paths(home);
        let host = ReadOnly::new(None);

        write_test_file(
            &heroic_dir,
            "config.json",
            r#"{"version":"v0","defaultSettings":{"useGameMode":false,"enviromentOptions":[]}}"#,
        );

        // 1. GOG Windows game with GamesConfig override
        write_test_file(
            &heroic_dir,
            "gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"1441974651","title":"Cyber GOG","install_path":"{}/games/gog","executable":"bin/Gog.exe","platform":"windows","is_dlc":false}}]}}"#,
                home.display()
            ),
        );
        write_test_file(
            &heroic_dir,
            "GamesConfig/1441974651.json",
            &format!(
                r#"{{"version":"v0","1441974651":{{"useGameMode":true,"winePrefix":"{}/pfx/gog","enviromentOptions":[{{"key":"PROTON_USE_NTSYNC","value":"1"}}]}}}}"#,
                home.display()
            ),
        );

        // 2. Nile Amazon game (no platform field -> defaults to Windows)
        write_test_file(
            &heroic_dir,
            "nile_config/installed.json",
            &format!(
                r#"[{{"id":"amzn1.adg.product.nile-1","title":"Amazon Game","path":"{}/games/nile"}}]"#,
                home.display()
            ),
        );
        write_test_file(
            &heroic_dir,
            "GamesConfig/amzn1.adg.product.nile-1.json",
            r#"{"version":"v0","amzn1.adg.product.nile-1":{"showMangohud":true,"enviromentOptions":[{"key":"PROTON_ENABLE_WAYLAND","value":"1"}]}}"#,
        );

        // 3. Sideload Linux native game
        write_test_file(
            &heroic_dir,
            "sideload_apps/library.json",
            &format!(
                r#"{{"games":[{{"app_name":"sideload-linux","title":"Sideload Linux","install":{{"executable":"{}/games/sl-lin/run.sh","platform":"linux"}},"is_installed":true}}]}}"#,
                home.display()
            ),
        );

        let policies: discovery::Policies = [("heroic-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let (games, _disc) = discovery::discover(&host, &paths, &policies);
        assert_eq!(games.len(), 3);

        let by_id = |id: &str| games.iter().find(|g| g.local_id == id).unwrap().clone();

        let gog_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &by_id("1441974651").key),
            &paths,
            &by_id("1441974651"),
        );
        assert!(!gog_cfg.identity_changed);
        assert_eq!(gog_cfg.execution.platform, LaunchPlatform::Windows);
        assert_eq!(
            gog_cfg.tools.get("gamemode.launcher_requested"),
            Some(&SettingValue::Boolean(true))
        );
        assert!(
            gog_cfg
                .proton_configuration
                .iter()
                .any(|d| d.key == super::super::proton_config::Key::UseNtsync
                    && d.value.as_deref() == Some("1"))
        );

        let nile_game = by_id("amzn1.adg.product.nile-1");
        let nile_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &nile_game.key),
            &paths,
            &nile_game,
        );
        assert!(!nile_cfg.identity_changed);
        assert_eq!(nile_cfg.execution.platform, LaunchPlatform::Windows);
        assert_eq!(
            nile_cfg.tools.get("mangohud.launcher_requested"),
            Some(&SettingValue::Boolean(true))
        );
        assert!(
            nile_cfg
                .proton_configuration
                .iter()
                .any(|d| d.key == super::super::proton_config::Key::EnableWayland
                    && d.value.as_deref() == Some("1"))
        );

        let sl_game = by_id("sideload-linux");
        let sl_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &sl_game.key),
            &paths,
            &sl_game,
        );
        assert!(!sl_cfg.identity_changed);
        assert_eq!(sl_cfg.execution.platform, LaunchPlatform::NativeLinux);
        assert!(sl_cfg.prefix.is_none());

        // Mutating GOG install_path on disk must flag identity_changed cleanly
        write_test_file(
            &heroic_dir,
            "gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"1441974651","title":"Cyber GOG","install_path":"{}/games/gog-moved","executable":"bin/Gog.exe","platform":"windows","is_dlc":false}}]}}"#,
                home.display()
            ),
        );
        let changed_cfg = collect(
            &mut Collector::with_paths(&host, &paths, &by_id("1441974651").key),
            &paths,
            &by_id("1441974651"),
        );
        assert!(changed_cfg.identity_changed);
    }
}
