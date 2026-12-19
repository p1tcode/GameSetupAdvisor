use super::LauncherProvider;
use crate::collection::{
    adapters::{
        self, Collector, Configuration, MAX_LOCALCONFIG, active_steam_account_from_loginusers_value,
    },
    appinfo,
    discovery::{self, Candidate, Paths, Policies},
    formats,
    host_snapshot::HostSnapshot,
    io::{Host, Kind, MAX_CONFIG, ReadOnly},
    model::*,
    steam, steam_execution,
};
use gsa_core::model::FactKind;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const MAX_SHORTCUTS_VDF: u64 = 4 * 1024 * 1024;

pub struct SteamProvider;

#[cfg(feature = "desktop")]
fn steam_cache_candidates(
    host: &dyn Host,
    root: &Path,
    id: &str,
    names: &[&str],
    legacy_suffix: &str,
) -> Vec<PathBuf> {
    let cache = root.join("appcache/librarycache");
    let app = cache.join(id);
    let mut candidates: Vec<PathBuf> = names.iter().map(|name| app.join(name)).collect();
    if let Ok(entries) = host.list(&app) {
        for entry in entries
            .iter()
            .filter(|entry| {
                let bytes = entry.name.as_encoded_bytes();
                entry.kind == Kind::Directory
                    && bytes.len() == 40
                    && bytes.iter().all(u8::is_ascii_hexdigit)
            })
            .take(64)
        {
            let revision = app.join(&entry.name);
            candidates.extend(names.iter().map(|name| revision.join(name)));
        }
    }
    candidates.push(cache.join(format!("{id}_{legacy_suffix}")));
    candidates
}

impl LauncherProvider for SteamProvider {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn discover(
        &self,
        host: &dyn Host,
        paths: &Paths,
        policies: &Policies,
        games: &mut Vec<Game>,
        instances: &mut Vec<Instance>,
        gaps: &mut Vec<Gap>,
    ) {
        for (installation, id) in [
            (InstallationKind::Native, "steam-native"),
            (InstallationKind::Flatpak, "steam-flatpak"),
            (InstallationKind::Snap, "steam-snap"),
        ] {
            let policy = policies.get(id).copied().unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id: id.into(),
                launcher: Launcher::Steam,
                installation,
                policy,
                detected: false,
                format: "steam-keyvalues1-subset".into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let mut seen = BTreeSet::new();
            for candidate in discovery::steam_roots(paths, installation) {
                let root = match host.resolve_root(&candidate) {
                    Ok(root) => root,
                    Err(CollectionIssue::Missing) => continue,
                    Err(issue) => {
                        gap(gaps, Area::Discovery, &instance.id, issue);
                        continue;
                    }
                };
                if !seen.insert(root.clone()) {
                    continue;
                }
                instance.detected = true;
                if let Err(issue) = discover_root(host, &instance, &root, games, gaps) {
                    gap(gaps, Area::Discovery, &instance.id, issue);
                }
            }
            if !instance.detected && policy == IntegrationPolicy::Enabled {
                gap(
                    gaps,
                    Area::Discovery,
                    &instance.id,
                    CollectionIssue::Missing,
                );
            }
            instances.push(instance);
        }
    }

    fn collect_config<'a>(
        &self,
        c: &mut Collector<'a, dyn Host + 'a>,
        paths: &Paths,
        game: &Game,
        config: &mut Configuration,
        snapshot: Option<&HostSnapshot>,
    ) -> Result<(), CollectionIssue> {
        if game.index.ends_with("shortcuts.vdf") {
            collect_steam_shortcut(c, paths, game, config, snapshot)
        } else {
            steam_with_snapshot(c, paths, game, config, snapshot)
        }
    }

    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        const NAMES: [&str; 3] = [
            "library_capsule.jpg",
            "library_600x900.jpg",
            "library_capsule_2x.jpg",
        ];
        steam_cache_candidates(host, root, id, &NAMES, "library_600x900.jpg")
    }

    #[cfg(feature = "desktop")]
    fn banner_candidates(&self, host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        const BANNER_NAMES: [&str; 3] = ["header.jpg", "header_2x.jpg", "library_header.jpg"];
        let mut candidates = steam_cache_candidates(host, root, id, &BANNER_NAMES, "header.jpg");
        candidates.extend(self.artwork_candidates(host, root, id));
        candidates
    }
}

#[doc(hidden)]
pub fn resolve_single_or_active_account_readonly(steam_root: &Path) -> Option<String> {
    let host = ReadOnly::new(None);
    resolve_single_or_active_account(&host, steam_root)
}

fn valid_steam_accounts(host: &(impl Host + ?Sized), steam_root: &Path) -> Vec<String> {
    let Ok(entries) = host.list(&steam_root.join("userdata")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        if entry.kind != Kind::Directory
            || entry.name == "0"
            || !entry.name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
        {
            continue;
        }
        if let Some(name) = entry.name.to_str() {
            out.push(name.to_owned());
        }
    }
    out.sort();
    out
}

fn resolve_single_or_active_account(
    host: &(impl Host + ?Sized),
    steam_root: &Path,
) -> Option<String> {
    let accounts = valid_steam_accounts(host, steam_root);
    match accounts.as_slice() {
        [] => None,
        [single] => Some(single.clone()),
        many => {
            let data = host
                .read(&steam_root.join("config/loginusers.vdf"), MAX_CONFIG)
                .ok()?;
            let doc = formats::vdf(&data.bytes).ok()?;
            active_steam_account_from_loginusers_value(&doc, many)
        }
    }
}

fn strip_vdf_quotes(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(trimmed)
}

fn discover_root(
    host: &dyn Host,
    instance: &Instance,
    root: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let mut libraries = BTreeSet::from([root.to_owned()]);
    match discovery::document(host, &root.join("steamapps/libraryfolders.vdf"), "vdf") {
        Ok(value) => {
            let entries = value
                .get("libraryfolders")
                .and_then(Value::as_object)
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            for (id, value) in entries {
                if !id.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let path = value
                    .get("path")
                    .and_then(Value::as_str)
                    .or_else(|| value.as_str())
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                match host.resolve_root(Path::new(path)) {
                    Ok(path) => {
                        libraries.insert(path);
                    }
                    Err(issue) => gap(gaps, Area::Discovery, "steam.library", issue),
                }
                if libraries.len() > 64 {
                    return Err(CollectionIssue::Limit);
                }
            }
        }
        Err(issue) => gap(gaps, Area::Discovery, "steam.libraries", issue),
    }
    for library in libraries {
        let directory = library.join("steamapps");
        let entries = match host.list(&directory) {
            Ok(entries) => entries,
            Err(issue) => {
                gap(gaps, Area::Discovery, "steam.manifests", issue);
                continue;
            }
        };
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            let Some(id) = name
                .strip_prefix("appmanifest_")
                .and_then(|n| n.strip_suffix(".acf"))
            else {
                continue;
            };
            if entry.kind != Kind::File
                || id.is_empty()
                || id.len() > 12
                || !id.bytes().all(|b| b.is_ascii_digit())
            {
                continue;
            }
            let index = directory.join(name);
            let result = (|| {
                let value = discovery::document(host, &index, "vdf")?;
                let state = value
                    .get("appstate")
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                if formats::string(state, &["appid"]) != Some(id) {
                    return Err(CollectionIssue::UnsupportedFormat);
                }
                let install = formats::string(state, &["installdir"])
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                if Path::new(install).components().count() != 1
                    || install.contains(['/', '\\'])
                    || install == "."
                    || install == ".."
                {
                    return Err(CollectionIssue::UnsafePath);
                }
                let build = formats::string(state, &["buildid"])
                    .filter(|v| v.len() <= 20 && v.bytes().all(|b| b.is_ascii_digit()))
                    .map(str::to_owned);
                discovery::add(
                    games,
                    instance,
                    root,
                    root,
                    &index,
                    Candidate {
                        id,
                        name: formats::string(state, &["name"]).unwrap_or("Steam game"),
                        installation: directory.join("common").join(install),
                        executable: None,
                        build,
                    },
                )
            })();
            if let Err(issue) = result {
                gap(gaps, Area::Discovery, "steam.manifest", issue);
            }
        }
    }

    // Non-Steam shortcuts (`userdata/<uid>/config/shortcuts.vdf`)
    discover_shortcuts(host, instance, root, games, gaps);

    let ids = games
        .iter()
        .filter(|g| {
            g.launcher_root == root
                && g.instance.id == instance.id
                && !g.index.ends_with("shortcuts.vdf")
        })
        .filter_map(|g| g.local_id.parse().ok())
        .collect();
    let cache = match appinfo::read(host, &root.join("appcache/appinfo.vdf"), &ids) {
        Ok((cache, _)) => cache,
        Err(issue) => {
            gap(gaps, Area::Discovery, "steam.application_types", issue);
            BTreeMap::new()
        }
    };
    for game in games.iter_mut().filter(|g| {
        g.launcher_root == root
            && g.instance.id == instance.id
            && !g.index.ends_with("shortcuts.vdf")
    }) {
        let id = game.local_id.parse::<u32>().unwrap_or(0);
        game.support_tool = cache
            .get(&id)
            .and_then(|v| formats::string(v, &["appinfo", "common", "type"]))
            .map(|kind| kind.eq_ignore_ascii_case("tool"))
            .unwrap_or_else(|| {
                is_known_steam_support_tool_fallback(
                    id,
                    &game.title,
                    game.installation.file_name().and_then(|n| n.to_str()),
                )
            });
    }
    Ok(())
}

fn is_valve_runtime_or_proton_label(label: &str) -> bool {
    let lower = label.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "steamworks shared"
            | "steamworks common redistributables"
            | "steamlinuxruntime"
            | "proton - experimental"
            | "proton experimental"
            | "proton hotfix"
            | "proton easyanticheat runtime"
            | "proton battleye runtime"
    ) || lower.starts_with("steamlinuxruntime_")
        || lower.starts_with("steam linux runtime ")
    {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("proton ") {
        let version = rest
            .strip_suffix(" (beta)")
            .or_else(|| rest.strip_suffix(" - beta"))
            .unwrap_or(rest)
            .trim();
        if let Some((major, minor)) = version.split_once('.') {
            return !major.is_empty()
                && !minor.is_empty()
                && major.bytes().all(|b| b.is_ascii_digit())
                && minor.bytes().all(|b| b.is_ascii_digit());
        }
    }
    false
}

fn is_known_steam_support_tool_fallback(
    id: u32,
    title: &str,
    install_dir_name: Option<&str>,
) -> bool {
    if matches!(
        id,
        228_980     // Steamworks Common Redistributables
        | 1_070_560 // Steam Linux Runtime 1.0 (scout)
        | 1_161_040 // Proton BattlEye Runtime
        | 1_245_040 // Proton 5.0
        | 1_391_110 // Steam Linux Runtime 2.0 (soldier)
        | 1_420_170 // Proton 5.13
        | 1_493_710 // Proton Experimental
        | 1_580_130 // Proton 6.3
        | 1_628_350 // Steam Linux Runtime 3.0 (sniper)
        | 1_826_330 // Proton EasyAntiCheat Runtime
        | 1_887_720 // Proton 7.0
        | 2_180_100 // Proton Hotfix
        | 2_348_590 // Proton 8.0
        | 2_805_730 // Proton 9.0
        | 3_658_110 // Proton 10.0
        | 4_183_110 // Steam Linux Runtime 4.0
        | 4_628_710 // Proton 11.0
    ) {
        return true;
    }
    is_valve_runtime_or_proton_label(title)
        || install_dir_name.is_some_and(is_valve_runtime_or_proton_label)
}

fn discover_shortcuts(
    host: &dyn Host,
    instance: &Instance,
    root: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) {
    let valid_accounts = valid_steam_accounts(host, root);
    if valid_accounts.is_empty() {
        return;
    }
    let accounts = if valid_accounts.len() > 1 {
        if let Some(active) = resolve_single_or_active_account(host, root) {
            vec![active]
        } else {
            valid_accounts
        }
    } else {
        valid_accounts
    };

    for uid in accounts.into_iter().take(16) {
        let shortcuts_path = root
            .join("userdata")
            .join(&uid)
            .join("config/shortcuts.vdf");
        let data = match host.read(&shortcuts_path, MAX_SHORTCUTS_VDF) {
            Ok(data) => data,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(gaps, Area::Discovery, "steam.shortcuts", issue);
                continue;
            }
        };
        let doc = match formats::binary_vdf(&data.bytes) {
            Ok(doc) => doc,
            Err(issue) => {
                gap(gaps, Area::Discovery, "steam.shortcuts", issue);
                continue;
            }
        };
        let Some(entries) = doc.get("shortcuts").and_then(Value::as_object) else {
            continue;
        };
        if entries.is_empty() {
            continue;
        }
        let localconfig_path = root
            .join("userdata")
            .join(&uid)
            .join("config/localconfig.vdf");
        let hidden_ids = hidden_shortcut_app_ids(host, &localconfig_path);
        for (slot, entry) in entries {
            if entry.get("ishidden").and_then(Value::as_i64) == Some(1) {
                continue;
            }
            let raw_app_id = entry
                .get("appid")
                .and_then(Value::as_i64)
                .map(|raw| (raw as i32) as u32);
            if raw_app_id.is_some_and(|id| hidden_ids.contains(&id)) {
                continue;
            }
            let Some(app_name) = formats::string(entry, &["appname"])
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let exe_raw = formats::string(entry, &["exe"])
                .map(strip_vdf_quotes)
                .unwrap_or("");
            let start_dir_raw = formats::string(entry, &["startdir"])
                .map(strip_vdf_quotes)
                .unwrap_or("");
            let exe_path = (!exe_raw.is_empty()).then(|| PathBuf::from(exe_raw));
            if is_non_game_installer_shortcut(app_name, exe_path.as_deref()) {
                continue;
            }
            let dir_path = if !start_dir_raw.is_empty() {
                PathBuf::from(start_dir_raw)
            } else if let Some(parent) = exe_path.as_deref().and_then(Path::parent)
                && !parent.as_os_str().is_empty()
            {
                parent.to_path_buf()
            } else {
                continue;
            };
            let resolved_exe = exe_path.as_ref().map(|p| {
                if p.is_absolute() {
                    p.clone()
                } else {
                    dir_path.join(p)
                }
            });
            if let Some(ref target_exe) = resolved_exe {
                if matches!(host.file_info(target_exe), Err(CollectionIssue::Missing)) {
                    continue;
                }
            } else if matches!(host.list(&dir_path), Err(CollectionIssue::Missing)) {
                continue;
            }
            let executable = resolved_exe.filter(|candidate| candidate.starts_with(&dir_path));
            let local_id = if let Some(app_id) = raw_app_id {
                format!("shortcut:{app_id}")
            } else {
                format!("shortcut:idx-{slot}")
            };
            if let Err(issue) = discovery::add(
                games,
                instance,
                root,
                root,
                &shortcuts_path,
                Candidate {
                    id: &local_id,
                    name: app_name,
                    installation: dir_path,
                    executable,
                    build: None,
                },
            ) {
                gap(gaps, Area::Discovery, "steam.shortcuts", issue);
            }
        }
    }
}

fn collect_steam_shortcut<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    snapshot: Option<&HostSnapshot>,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    let bytes = c.bytes(&game.index, Area::Launcher, "steam.shortcuts")?;
    let doc = formats::binary_vdf(&bytes)?;
    let entries = doc
        .get("shortcuts")
        .and_then(Value::as_object)
        .ok_or(CollectionIssue::UnsupportedFormat)?;

    let matched = entries.iter().find(|(slot, entry)| {
        let candidate_id = if let Some(raw_id) = entry.get("appid").and_then(Value::as_i64) {
            format!("shortcut:{}", (raw_id as i32) as u32)
        } else {
            format!("shortcut:idx-{slot}")
        };
        candidate_id == game.local_id
    });
    let Some((_, entry)) = matched else {
        return Err(CollectionIssue::Changed);
    };

    let exe_raw = formats::string(entry, &["exe"])
        .map(strip_vdf_quotes)
        .unwrap_or("");
    let start_dir_raw = formats::string(entry, &["startdir"])
        .map(strip_vdf_quotes)
        .unwrap_or("");
    let dir_path = if !start_dir_raw.is_empty() {
        PathBuf::from(start_dir_raw)
    } else if !exe_raw.is_empty()
        && let Some(parent) = Path::new(exe_raw).parent()
    {
        parent.to_path_buf()
    } else {
        return Err(CollectionIssue::Changed);
    };
    if dir_path != game.installation {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;

    let launch_options = formats::string(entry, &["launchoptions"]).unwrap_or("");
    crate::collection::chain::collect(
        c,
        config,
        launch_options,
        &game.installation,
        "steam.shortcuts_launch_options",
    );

    let numeric_id = game
        .local_id
        .strip_prefix("shortcut:")
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    if let Some(id_str) = numeric_id {
        config.prefix = Some(
            game.launcher_root
                .join("steamapps/compatdata")
                .join(id_str)
                .join("pfx"),
        );
    }

    let steam_snap = snapshot.and_then(|s| s.steam_roots.get(&game.launcher_root));
    let owned_config_vdf;
    let config_vdf_ref = if let Some((val, hash)) = steam_snap.and_then(|s| s.config_vdf.as_ref()) {
        c.observations.push(Observation {
            source: "steam.compatibility_mapping".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some(hash.clone()),
        });
        Some(val)
    } else {
        match c.doc(
            &game.launcher_root.join("config/config.vdf"),
            Area::Launcher,
            "steam.compatibility_mapping",
            "vdf",
        ) {
            Ok(val) => {
                owned_config_vdf = val;
                Some(&owned_config_vdf)
            }
            Err(_) => None,
        }
    };

    let is_windows_exe = game
        .executable
        .as_deref()
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "exe" | "bat" | "msi"));

    let explicit_tool = numeric_id.and_then(|id_str| {
        config_vdf_ref.and_then(|cfg| {
            formats::string(
                cfg,
                &[
                    "installconfigstore",
                    "software",
                    "valve",
                    "steam",
                    "compattoolmapping",
                    id_str,
                    "name",
                ],
            )
            .filter(|s| !s.is_empty())
        })
    });
    let global_tool = if explicit_tool.is_none() && is_windows_exe {
        config_vdf_ref.and_then(|cfg| {
            formats::string(
                cfg,
                &[
                    "installconfigstore",
                    "software",
                    "valve",
                    "steam",
                    "compattoolmapping",
                    "0",
                    "name",
                ],
            )
            .filter(|s| !s.is_empty())
        })
    } else {
        None
    };

    if let Some((tool, mapping_source)) = explicit_tool
        .map(|t| (t, "steam.per_game_mapping"))
        .or_else(|| global_tool.map(|t| (t, "steam.global_mapping")))
    {
        config.runner_selection = Some(RunnerSelection {
            name: crate::collection::steam::label(tool),
            source: mapping_source.into(),
            installation_found: false,
        });
        if tool == "native" {
            steam_execution::native(config, mapping_source);
            config.prefix = None;
        } else if let Some((root, platform, display_name)) =
            adapters::find_runner_with_name(c, paths, &game.launcher_root, tool)?
        {
            if let Some(display_name) = display_name
                && let Some(sel) = &mut config.runner_selection
            {
                sel.name = display_name;
            }
            steam_execution::apply_platform(config, platform, mapping_source);
            config.runner = Some(root);
            if let Some(sel) = &mut config.runner_selection {
                sel.installation_found = true;
            }
        } else {
            config.execution = Execution {
                platform: LaunchPlatform::Windows,
                compatibility: CompatibilityKind::WindowsCompatibility,
                source: Some(mapping_source.into()),
                steam_runtime: None,
            };
        }
    } else if is_windows_exe {
        config.execution = Execution {
            platform: LaunchPlatform::Windows,
            compatibility: CompatibilityKind::WindowsCompatibility,
            source: Some("steam.shortcuts".into()),
            steam_runtime: None,
        };
    } else {
        steam_execution::native(config, "steam.shortcuts");
        config.prefix = None;
    }
    Ok(())
}

fn active_steam_account_from_loginusers<H: Host + ?Sized>(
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

fn steam_with_snapshot<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    snapshot: Option<&HostSnapshot>,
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
        crate::collection::chain::collect(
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
    steam::resolve_with_cache(
        c,
        paths,
        game,
        config,
        config_vdf_ref,
        steam_snap.and_then(|s| s.appinfo.as_ref()),
    );
    Ok(())
}

/// Reads Steam's modern `WebStorage.user-collections` hidden list from
/// `userdata/<uid>/config/localconfig.vdf` (where Steam records hidden non-Steam
/// shortcuts instead of setting `IsHidden = 1` in `shortcuts.vdf`).
fn hidden_shortcut_app_ids(host: &dyn Host, localconfig_path: &Path) -> BTreeSet<u32> {
    let Ok(data) = host.read(localconfig_path, MAX_LOCALCONFIG) else {
        return BTreeSet::new();
    };
    parse_hidden_shortcut_app_ids(&data.bytes)
}

fn parse_hidden_shortcut_app_ids(localconfig_bytes: &[u8]) -> BTreeSet<u32> {
    let Ok(doc) = formats::vdf(localconfig_bytes) else {
        return BTreeSet::new();
    };
    let Some(raw_json) = formats::string(
        &doc,
        &["userlocalconfigstore", "webstorage", "user-collections"],
    ) else {
        return BTreeSet::new();
    };
    let Ok(collections) = serde_json::from_str::<Value>(raw_json) else {
        return BTreeSet::new();
    };
    let Some(hidden) = collections.get("hidden").and_then(Value::as_object) else {
        return BTreeSet::new();
    };
    let mut ids: BTreeSet<u32> = hidden
        .get("added")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .or_else(|| v.as_i64().map(|n| (n as i32) as u32))
        })
        .collect();
    if let Some(removed) = hidden.get("removed").and_then(Value::as_array) {
        for v in removed {
            if let Some(id) = v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .or_else(|| v.as_i64().map(|n| (n as i32) as u32))
            {
                ids.remove(&id);
            }
        }
    }
    ids
}

/// Returns `true` for Steam non-Steam shortcuts that point to Windows/Linux
/// installers, uninstallers, or redistributable setup binaries rather than
/// installed games (e.g. `Battle.net-Setup.exe`, `setup.exe`, `unins000.exe`).
fn is_non_game_installer_shortcut(app_name: &str, exe_path: Option<&Path>) -> bool {
    let exe_name = exe_path
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase);
    if let Some(name) = exe_name.as_deref()
        && is_installer_filename(name)
    {
        return true;
    }
    let trimmed = app_name.trim().to_ascii_lowercase();
    is_installer_filename(&trimmed)
}

fn is_installer_filename(lower: &str) -> bool {
    if lower.ends_with(".msi") {
        return true;
    }
    let stem = lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".bat"))
        .or_else(|| lower.strip_suffix(".cmd"))
        .or_else(|| lower.strip_suffix(".sh"))
        .unwrap_or(lower)
        .trim();
    if stem.is_empty() {
        return false;
    }
    matches!(
        stem,
        "setup"
            | "install"
            | "installer"
            | "uninstall"
            | "uninstaller"
            | "updater"
            | "dxsetup"
            | "dotnetfx"
            | "vcredist"
            | "vc_redist"
    ) || stem.ends_with("-setup")
        || stem.ends_with("_setup")
        || stem.ends_with(" setup")
        || stem.ends_with("-installer")
        || stem.ends_with("_installer")
        || stem.ends_with(" installer")
        || stem.ends_with("-uninstall")
        || stem.ends_with("_uninstall")
        || stem.ends_with(" uninstall")
        || stem.starts_with("unins")
        || stem.starts_with("vcredist")
        || stem.starts_with("vc_redist")
        || stem.starts_with("setup_")
        || stem.starts_with("setup-")
        || stem.starts_with("install_")
        || stem.starts_with("install-")
}

#[cfg(test)]
mod shortcut_filter_tests {
    use super::{
        is_known_steam_support_tool_fallback, is_non_game_installer_shortcut,
        parse_hidden_shortcut_app_ids,
    };
    use std::path::Path;

    #[test]
    fn classifies_proton_and_steam_runtime_fallbacks_without_false_positives() {
        assert!(is_known_steam_support_tool_fallback(
            4_628_710,
            "Proton 11.0",
            Some("Proton 11.0")
        ));
        assert!(is_known_steam_support_tool_fallback(
            9_999_991,
            "Proton 12.0",
            Some("Proton 12.0")
        ));
        assert!(is_known_steam_support_tool_fallback(
            9_999_992,
            "Proton 12.0 (Beta)",
            None
        ));
        assert!(is_known_steam_support_tool_fallback(
            9_999_993,
            "Custom Title",
            Some("SteamLinuxRuntime_5")
        ));
        assert!(is_known_steam_support_tool_fallback(
            9_999_994,
            "Steam Linux Runtime 5.0 (trixie)",
            None
        ));
        assert!(is_known_steam_support_tool_fallback(
            9_999_995,
            "Steamworks Shared",
            Some("Steamworks Shared")
        ));

        assert!(!is_known_steam_support_tool_fallback(
            1_091_500,
            "Cyberpunk 2077",
            Some("Cyberpunk 2077")
        ));
        assert!(!is_known_steam_support_tool_fallback(
            555_001,
            "Proton Racer",
            Some("Proton Racer")
        ));
        assert!(!is_known_steam_support_tool_fallback(
            555_002,
            "Proton 2099",
            Some("Proton 2099")
        ));
        assert!(!is_known_steam_support_tool_fallback(
            555_003,
            "Proton",
            Some("Proton")
        ));
    }

    #[test]
    fn parses_steam_webstorage_hidden_shortcut_collections() {
        let vdf = br#"
"UserLocalConfigStore"
{
    "WebStorage"
    {
        "user-collections" "{\"hidden\":{\"id\":\"hidden\",\"added\":[2522525708,2508029475,12345],\"removed\":[12345]}}"
    }
}
"#;
        let hidden = parse_hidden_shortcut_app_ids(vdf);
        assert!(hidden.contains(&2_522_525_708));
        assert!(hidden.contains(&2_508_029_475));
        assert!(!hidden.contains(&12_345));
    }

    #[test]
    fn filters_setup_installers_and_preserves_real_games() {
        assert!(is_non_game_installer_shortcut(
            "Battle.net-Setup.exe",
            Some(Path::new("/tmp/Battle.net-Setup.exe"))
        ));
        assert!(is_non_game_installer_shortcut(
            "My Game",
            Some(Path::new("/tmp/setup.exe"))
        ));
        assert!(is_non_game_installer_shortcut(
            "Installer",
            Some(Path::new("/tmp/foo_installer.exe"))
        ));
        assert!(is_non_game_installer_shortcut(
            "Uninstall",
            Some(Path::new("/tmp/unins000.exe"))
        ));
        assert!(is_non_game_installer_shortcut(
            "Redist",
            Some(Path::new("/tmp/package.msi"))
        ));
        assert!(!is_non_game_installer_shortcut(
            "Cyberpunk 2077",
            Some(Path::new("/games/Cyberpunk/bin/x64/Cyberpunk2077.exe"))
        ));
        assert!(!is_non_game_installer_shortcut(
            "Non-Steam Shortcut",
            Some(Path::new("/games/shortcut/game.exe"))
        ));
    }
}
