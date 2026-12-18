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

pub(crate) const MAX_LOCALCONFIG: u64 = 32 * 1024 * 1024;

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
    pub tool_environment_sources: BTreeMap<String, String>,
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
    // In-memory umu GAMEID hint for local protonfixes lookup; never serialized.
    pub umu_game_id: Option<String>,
}
impl Configuration {
    #[doc(hidden)]
    pub fn native_scope(&self) -> bool {
        self.execution.platform == LaunchPlatform::NativeLinux
    }
}
pub struct Collector<'a, H: ?Sized> {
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
}
impl<'a, H: Host + ?Sized> Collector<'a, H> {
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
                config
                    .tool_environment_sources
                    .insert(key.into(), source.into());
            }
            if matches!(key, "MANGOHUD" | "MANGOHUD_DLSYM" | "ENABLE_VKBASALT")
                && matches!(value, "0" | "1")
            {
                config
                    .game_declarations
                    .insert(format!("env.{key}"), SettingValue::Boolean(value == "1"));
            }
            if key == "GAMEID" {
                let trimmed = value.trim();
                config.tools.insert(
                    "umu.gameid_declared".into(),
                    SettingValue::Boolean(!trimmed.is_empty()),
                );
                if !trimmed.is_empty()
                    && trimmed.len() <= 64
                    && trimmed
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    config.umu_game_id = Some(trimmed.to_owned());
                }
            } else if key == "STORE" {
                let trimmed = value.trim();
                config.tools.insert(
                    "umu.store_declared".into(),
                    SettingValue::Boolean(!trimmed.is_empty()),
                );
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
pub(crate) fn path(value: Option<&str>) -> Option<PathBuf> {
    value
        .filter(|v| gsa_storage::physical_syntax(Path::new(v)) && v.len() <= 4096 && *v != "/")
        .map(PathBuf::from)
}
pub(crate) fn map_env(value: Option<&Value>) -> Result<Vec<String>, CollectionIssue> {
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
pub(crate) fn unclear(config: &mut Configuration) {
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
    let result = if let Some(provider) = crate::providers::for_launcher(game.instance.launcher) {
        let mut dyn_c = Collector::<dyn Host + '_> {
            host: c.host,
            observations: std::mem::take(&mut c.observations),
            gaps: std::mem::take(&mut c.gaps),
            config_dir: c.config_dir.clone(),
            home_dir: c.home_dir.clone(),
            game_key: c.game_key.clone(),
        };
        let res = provider.collect_config(&mut dyn_c, paths, game, &mut config, snapshot);
        c.observations = dyn_c.observations;
        c.gaps = dyn_c.gaps;
        res
    } else {
        Ok(())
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
    if !config.identity_changed
        && config.execution.platform == LaunchPlatform::Windows
        && let Some(prefix) = config.prefix.clone()
    {
        collect_prefix_proton_major(c, &prefix, &mut config);
    }
    config
}

fn parse_leading_proton_major(text: &str) -> Option<u32> {
    let trimmed = text.trim_start_matches(['v', 'V', '-', ' ']);
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let n = digits.parse::<u32>().ok()?;
    (3..=30).contains(&n).then_some(n)
}

pub(crate) fn parse_proton_major(bytes: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    for token in text.split_whitespace() {
        // Skip unix build timestamps (e.g. "1730000000 proton-10.0-1")
        if token.len() >= 6 && token.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Some(m) = parse_leading_proton_major(token) {
            return Some(m);
        }
        let low = token.to_ascii_lowercase();
        for prefix in ["ge-proton", "proton-", "experimental-", "cachyos-"] {
            if let Some(rest) = low.strip_prefix(prefix) {
                for part in rest.split(['-', '_']) {
                    if matches!(part, "v2" | "v3" | "v4" | "x86" | "64" | "slr") {
                        continue;
                    }
                    if let Some(m) = parse_leading_proton_major(part) {
                        return Some(m);
                    }
                }
            }
        }
    }
    None
}

fn collect_prefix_proton_major<H: Host>(
    c: &mut Collector<'_, H>,
    prefix: &Path,
    config: &mut Configuration,
) {
    let compat_version = prefix.parent().map(|p| p.join("version"));
    let fallback_version = prefix.join("version");
    let bytes = if let Some(path) = compat_version.as_deref() {
        match c.optional_bytes(path, Area::Prefix, "prefix.version") {
            Ok(Some(b)) => Some(b),
            Ok(None) => c
                .optional_bytes(&fallback_version, Area::Prefix, "prefix.version")
                .ok()
                .flatten(),
            Err(_) => None,
        }
    } else {
        c.optional_bytes(&fallback_version, Area::Prefix, "prefix.version")
            .ok()
            .flatten()
    };
    if let Some(bytes) = bytes
        && let Some(major) = parse_proton_major(&bytes)
    {
        config.game_declarations.insert(
            "prefix.proton_major".into(),
            SettingValue::Integer(major as i32),
        );
    }
}

pub(crate) fn active_steam_account_from_loginusers_value(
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

#[doc(hidden)]
pub fn parse_localconfig_launch_options(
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

pub(crate) fn find_runner_with_name<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    steam_root: &Path,
    name: &str,
) -> Result<Option<(PathBuf, LaunchPlatform, Option<String>)>, CollectionIssue> {
    let mut matches: Vec<(PathBuf, LaunchPlatform, Option<String>)> = Vec::new();
    let mut compat_dirs = vec![
        steam_root.join("compatibilitytools.d"),
        paths.share.join("steam/compatibilitytools.d"),
        PathBuf::from("/usr/local/share/steam/compatibilitytools.d"),
    ];
    // Include Flathub Flatpak Steam CompatibilityTool extensions (e.g. Proton-GE / Boxtron).
    for runtime_root in [
        paths.data.join("flatpak/runtime"),
        PathBuf::from("/var/lib/flatpak/runtime"),
    ] {
        let Ok(resolved_root) = c.host.resolve_root(&runtime_root) else {
            continue;
        };
        let Ok(exts) = c.host.list(&resolved_root) else {
            continue;
        };
        for ext in exts.into_iter().take(64) {
            let Some(ext_name) = ext.name.to_str() else {
                continue;
            };
            if !ext_name.starts_with("com.valvesoftware.Steam.CompatibilityTool.") {
                continue;
            }
            let ext_dir = resolved_root.join(ext_name);
            let Ok(arches) = c.host.list(&ext_dir) else {
                continue;
            };
            for arch in arches.into_iter().take(4) {
                let candidate = ext_dir.join(arch.name).join("stable/active");
                if c.host.resolve_root(&candidate).is_ok() {
                    compat_dirs.push(candidate);
                }
            }
        }
    }
    for directory in compat_dirs {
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

pub(crate) fn runner_metadata<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    root: &Path,
    config: &mut Configuration,
) {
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

    #[test]
    fn prefix_proton_major_and_overlay_present_env_routing() {
        assert_eq!(parse_proton_major(b"10.0-4\n"), Some(10));
        assert_eq!(parse_proton_major(b"GE-Proton9-27\n"), Some(9));
        assert_eq!(
            parse_proton_major(b"1730000000 cachyos-10.0-20260101-slr\n"),
            Some(10)
        );
        assert_eq!(parse_proton_major(b"proton-8.0-5\n"), Some(8));

        let mut cfg = Configuration::default();
        env(
            &mut cfg,
            &[
                "MANGOHUD=1".into(),
                "MANGOHUD_DLSYM=1".into(),
                "ENABLE_VKBASALT=1".into(),
                "MESA_VK_WSI_PRESENT_MODE=MAILBOX".into(),
                "DXVK_FILTER_DEVICE_NAME=NVIDIA GeForce RTX 4090".into(),
                "GAMEID=umu-271590".into(),
                "STORE=egs".into(),
            ],
            "steam.launch_options",
        );

        use super::super::graphics_config::Key as GKey;
        assert_eq!(
            cfg.game_declarations.get("env.MANGOHUD"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            cfg.game_declarations.get("env.MANGOHUD_DLSYM"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            cfg.game_declarations.get("env.ENABLE_VKBASALT"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            cfg.tools.get("umu.gameid_declared"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            cfg.tools.get("umu.store_declared"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(cfg.umu_game_id.as_deref(), Some("umu-271590"));

        let has_gkey = |k: GKey, v: &str| {
            cfg.graphics_configuration
                .iter()
                .any(|d| d.key == k && d.value.as_deref() == Some(v))
        };
        assert!(has_gkey(GKey::Mangohud, "1"));
        assert!(has_gkey(GKey::MangohudDlsym, "1"));
        assert!(has_gkey(GKey::EnableVkbasalt, "1"));
        assert!(has_gkey(GKey::MesaVkWsiPresentMode, "mailbox"));
        assert!(has_gkey(
            GKey::DxvkFilterDeviceName,
            "NVIDIA GeForce RTX 4090"
        ));

        // End-to-end compatdata/version -> prefix.proton_major
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let paths = test_paths(home);
        let host = ReadOnly::new(None);
        write_test_file(
            home,
            ".config/heroic/config.json",
            r#"{"version":"v0","defaultSettings":{}}"#,
        );
        write_test_file(
            home,
            ".config/heroic/gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"111","title":"Pfx Test","install_path":"{}/games/p","executable":"g.exe","platform":"windows","is_dlc":false}}]}}"#,
                home.display()
            ),
        );
        write_test_file(
            home,
            ".config/heroic/GamesConfig/111.json",
            &format!(
                r#"{{"version":"v0","111":{{"winePrefix":"{}/compat/111/pfx"}}}}"#,
                home.display()
            ),
        );
        write_test_file(home, "compat/111/version", "10.0-4\n");
        let policies: discovery::Policies = [("heroic-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let (games, _) = discovery::discover(&host, &paths, &policies);
        let game = &games[0];
        let collected = collect(
            &mut Collector::with_paths(&host, &paths, &game.key),
            &paths,
            game,
        );
        assert_eq!(
            collected.game_declarations.get("prefix.proton_major"),
            Some(&SettingValue::Integer(10))
        );
    }
}
