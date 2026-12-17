use super::LauncherProvider;
use crate::{
    collection::{
        adapters::{self, Collector, Configuration},
        discovery::{self, Candidate, Paths, Policies},
        formats,
        host_snapshot::HostSnapshot,
        io::Host,
        launcher_config::{
            self, ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
        },
        model::*,
    },
    guard::physical_syntax,
    launcher_setup::LauncherTarget,
};
use serde_json::Value;
#[cfg(feature = "desktop")]
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub struct HeroicProvider;

impl LauncherProvider for HeroicProvider {
    fn launcher(&self) -> Launcher {
        Launcher::Heroic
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
        for flatpak in [false, true] {
            let id = if flatpak {
                "heroic-flatpak"
            } else {
                "heroic-native"
            };
            let policy = policies.get(id).copied().unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id: id.into(),
                launcher: Launcher::Heroic,
                installation: if flatpak {
                    InstallationKind::Flatpak
                } else {
                    InstallationKind::Native
                },
                policy,
                detected: false,
                format: "heroic-2.22.4-multi-store-subset".into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let base = paths.home.join(".var/app/com.heroicgameslauncher.hgl");
            let config = if flatpak {
                base.join("config")
            } else {
                paths.config.clone()
            };
            let mut seen = BTreeSet::new();
            for candidate in [config.join("heroic")] {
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
        _paths: &Paths,
        game: &Game,
        config: &mut Configuration,
        _snapshot: Option<&HostSnapshot>,
    ) -> Result<(), CollectionIssue> {
        collect_heroic(c, game, config)
    }

    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        let cache_for_url = |url: &str| -> Option<PathBuf> {
            (url.starts_with("https://") || url.starts_with("http://")).then(|| {
                root.join("images-cache")
                    .join(format!("{:x}", Sha256::digest(url.as_bytes())))
            })
        };

        let metadata = root
            .join("legendaryConfig/legendary/metadata")
            .join(format!("{id}.json"));
        if let Ok(game) = discovery::document(host, &metadata, "json")
            && let Some(images) = game
                .pointer("/metadata/keyImages")
                .and_then(|v| v.as_array())
        {
            let candidates: Vec<_> = images
                .iter()
                .filter(|image| {
                    matches!(
                        image["type"].as_str(),
                        Some("DieselGameBoxTall" | "OfferImageTall")
                    )
                })
                .filter_map(|image| image["url"].as_str())
                .filter_map(cache_for_url)
                .take(8)
                .collect();
            if !candidates.is_empty() {
                return candidates;
            }
        }

        let mut candidates = Vec::new();
        fn push_unique(candidates: &mut Vec<PathBuf>, path: PathBuf) {
            if !candidates.contains(&path) && candidates.len() < 8 {
                candidates.push(path);
            }
        }

        if let Ok(gog_lib) = discovery::document(host, &root.join("gog_store/library.json"), "json")
            && let Some(entries) = gog_lib
                .get("games")
                .and_then(|v| v.as_array())
                .or_else(|| gog_lib.as_array())
            && let Some(entry) = entries.iter().find(|item| {
                formats::string(item, &["app_name"]).or_else(|| formats::string(item, &["appName"]))
                    == Some(id)
            })
        {
            for field in ["art_cover", "art_square"] {
                if let Some(url) = formats::string(entry, &[field])
                    && let Some(cached) = cache_for_url(url)
                {
                    push_unique(&mut candidates, cached);
                }
            }
        }
        if !candidates.is_empty() {
            return candidates;
        }

        for rel in ["nile_config/library.json", "nile_config/nile/library.json"] {
            let Ok(nile_lib) = discovery::document(host, &root.join(rel), "json") else {
                continue;
            };
            let Some(entries) = nile_lib
                .as_array()
                .or_else(|| nile_lib.get("games").and_then(|v| v.as_array()))
            else {
                continue;
            };
            let Some(entry) = entries.iter().find(|item| {
                formats::string(item, &["id"])
                    .or_else(|| formats::string(item, &["app_name"]))
                    .or_else(|| formats::string(item, &["appName"]))
                    .or_else(|| formats::string(item, &["product", "id"]))
                    == Some(id)
            }) else {
                continue;
            };
            for path in [
                &["art_cover"][..],
                &["art_square"][..],
                &["product", "productDetail", "details", "logoUrl"][..],
                &["product", "productDetail", "details", "backgroundUrl1"][..],
            ] {
                if let Some(url) = formats::string(entry, path)
                    && let Some(cached) = cache_for_url(url)
                {
                    push_unique(&mut candidates, cached);
                }
            }
            if !candidates.is_empty() {
                return candidates;
            }
        }

        if let Ok(sideload_lib) =
            discovery::document(host, &root.join("sideload_apps/library.json"), "json")
            && let Some(entries) = sideload_lib
                .get("games")
                .and_then(|v| v.as_array())
                .or_else(|| sideload_lib.as_array())
            && let Some(entry) = entries.iter().find(|item| {
                formats::string(item, &["app_name"]).or_else(|| formats::string(item, &["appName"]))
                    == Some(id)
            })
        {
            for field in ["art_cover", "art_square"] {
                if let Some(art) = formats::string(entry, &[field]) {
                    if let Some(cached) = cache_for_url(art) {
                        push_unique(&mut candidates, cached);
                    } else if physical_syntax(Path::new(art)) {
                        push_unique(&mut candidates, PathBuf::from(art));
                    }
                }
            }
        }

        candidates
    }

    #[cfg(feature = "desktop")]
    fn banner_candidates(&self, host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        let cache_for_url = |url: &str| -> Option<PathBuf> {
            (url.starts_with("https://") || url.starts_with("http://")).then(|| {
                root.join("images-cache")
                    .join(format!("{:x}", Sha256::digest(url.as_bytes())))
            })
        };
        let mut candidates = Vec::new();
        let metadata = root
            .join("legendaryConfig/legendary/metadata")
            .join(format!("{id}.json"));
        if let Ok(game) = discovery::document(host, &metadata, "json")
            && let Some(images) = game
                .pointer("/metadata/keyImages")
                .and_then(|v| v.as_array())
        {
            for image in images.iter().filter(|image| {
                matches!(
                    image["type"].as_str(),
                    Some("DieselGameBox" | "OfferImageWide" | "Thumbnail")
                )
            }) {
                if let Some(url) = image["url"].as_str()
                    && let Some(path) = cache_for_url(url)
                    && !candidates.contains(&path)
                    && candidates.len() < 8
                {
                    candidates.push(path);
                }
            }
        }
        for fallback in self.artwork_candidates(host, root, id) {
            if !candidates.contains(&fallback) {
                candidates.push(fallback);
            }
        }
        candidates
    }

    fn setup_gsa_run(&self, game: &Game) -> Option<LauncherTarget> {
        if game.instance.installation != InstallationKind::Native {
            return None;
        }
        if game.local_id.is_empty()
            || game.local_id.contains(['/', '\\'])
            || game.local_id == "."
            || game.local_id == ".."
        {
            return None;
        }
        let game_json = game
            .config_root
            .join("GamesConfig")
            .join(format!("{}.json", game.local_id));
        let global_json = game.config_root.join("config.json");
        if physical_syntax(&game_json) && physical_syntax(&global_json) {
            Some(LauncherTarget::Heroic {
                local_id: game.local_id.clone(),
                game_json,
                global_json,
            })
        } else {
            None
        }
    }
}

fn discover_root(
    host: &dyn Host,
    instance: &Instance,
    root: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let mut any_store_present = false;

    // 1. Epic Games (Legendary)
    let legendary_index = root.join("legendaryConfig/legendary/installed.json");
    match discovery::document(host, &legendary_index, "json") {
        Ok(value) => {
            any_store_present = true;
            if let Some(entries) = value.as_object() {
                for (id, game) in entries {
                    if game.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                        continue;
                    }
                    let result = (|| {
                        validate_heroic_id(id)?;
                        let directory = PathBuf::from(
                            formats::string(game, &["install_path"])
                                .filter(|p| !p.is_empty())
                                .ok_or(CollectionIssue::UnsupportedFormat)?,
                        );
                        let executable = formats::string(game, &["executable"])
                            .filter(|exe| !exe.is_empty())
                            .map(|exe| directory.join(exe));
                        discovery::add(
                            games,
                            instance,
                            root,
                            root,
                            &legendary_index,
                            Candidate {
                                id,
                                name: formats::string(game, &["title"]).unwrap_or("Heroic game"),
                                installation: directory,
                                executable,
                                build: None,
                            },
                        )
                    })();
                    if let Err(issue) = result {
                        gap(gaps, Area::Discovery, "heroic.game", issue);
                    }
                }
            } else {
                gap(
                    gaps,
                    Area::Discovery,
                    "heroic.legendary",
                    CollectionIssue::UnsupportedFormat,
                );
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.legendary", issue);
        }
    }

    // 2. GOG
    let gog_index = root.join("gog_store/installed.json");
    match discovery::document(host, &gog_index, "json") {
        Ok(value) => {
            any_store_present = true;
            match heroic_gog_entries(&value) {
                Ok(entries) => {
                    let mut titles: Option<BTreeMap<String, String>> = None;
                    for entry in entries {
                        if entry.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                            continue;
                        }
                        let result = (|| {
                            let id = formats::string(entry, &["appName"])
                                .or_else(|| formats::string(entry, &["app_name"]))
                                .ok_or(CollectionIssue::UnsupportedFormat)?;
                            validate_heroic_id(id)?;
                            let directory = PathBuf::from(
                                formats::string(entry, &["install_path"])
                                    .filter(|p| !p.is_empty())
                                    .ok_or(CollectionIssue::UnsupportedFormat)?,
                            );
                            let executable = formats::string(entry, &["executable"])
                                .filter(|exe| !exe.is_empty())
                                .map(|exe| directory.join(exe));
                            let inline_title =
                                formats::string(entry, &["title"]).filter(|t| !t.is_empty());
                            let name = match inline_title {
                                Some(t) => t,
                                None => {
                                    let map = titles
                                        .get_or_insert_with(|| heroic_gog_titles(host, root, gaps));
                                    map.get(id).map(String::as_str).unwrap_or("Heroic GOG game")
                                }
                            };
                            discovery::add(
                                games,
                                instance,
                                root,
                                root,
                                &gog_index,
                                Candidate {
                                    id,
                                    name,
                                    installation: directory,
                                    executable,
                                    build: None,
                                },
                            )
                        })();
                        if let Err(issue) = result {
                            gap(gaps, Area::Discovery, "heroic.game", issue);
                        }
                    }
                }
                Err(issue) => gap(gaps, Area::Discovery, "heroic.gog", issue),
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.gog", issue);
        }
    }

    // 3. Amazon Games via Nile
    let nile_primary = root.join("nile_config/installed.json");
    let nile_fallback = root.join("nile_config/nile/installed.json");
    let (nile_index, nile_doc) = match discovery::document(host, &nile_primary, "json") {
        Err(CollectionIssue::Missing) => (
            nile_fallback.clone(),
            discovery::document(host, &nile_fallback, "json"),
        ),
        other => (nile_primary, other),
    };
    match nile_doc {
        Ok(value) => {
            any_store_present = true;
            match heroic_nile_entries(&value) {
                Ok(entries) => {
                    let mut titles: Option<BTreeMap<String, String>> = None;
                    for entry in entries {
                        if entry.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                            continue;
                        }
                        let result = (|| {
                            let id = formats::string(entry, &["id"])
                                .or_else(|| formats::string(entry, &["appName"]))
                                .or_else(|| formats::string(entry, &["app_name"]))
                                .ok_or(CollectionIssue::UnsupportedFormat)?;
                            validate_heroic_id(id)?;
                            let directory = PathBuf::from(
                                formats::string(entry, &["path"])
                                    .or_else(|| formats::string(entry, &["install_path"]))
                                    .filter(|p| !p.is_empty())
                                    .ok_or(CollectionIssue::UnsupportedFormat)?,
                            );
                            let executable = formats::string(entry, &["executable"])
                                .filter(|exe| !exe.is_empty())
                                .map(|exe| directory.join(exe));
                            let inline_title =
                                formats::string(entry, &["title"]).filter(|t| !t.is_empty());
                            let name = match inline_title {
                                Some(t) => t,
                                None => {
                                    let map = titles.get_or_insert_with(|| {
                                        heroic_nile_titles(host, root, gaps)
                                    });
                                    map.get(id)
                                        .map(String::as_str)
                                        .unwrap_or("Heroic Amazon game")
                                }
                            };
                            discovery::add(
                                games,
                                instance,
                                root,
                                root,
                                &nile_index,
                                Candidate {
                                    id,
                                    name,
                                    installation: directory,
                                    executable,
                                    build: None,
                                },
                            )
                        })();
                        if let Err(issue) = result {
                            gap(gaps, Area::Discovery, "heroic.game", issue);
                        }
                    }
                }
                Err(issue) => gap(gaps, Area::Discovery, "heroic.nile", issue),
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.nile", issue);
        }
    }

    // 4. Sideloaded apps
    let sideload_index = root.join("sideload_apps/library.json");
    match discovery::document(host, &sideload_index, "json") {
        Ok(value) => {
            any_store_present = true;
            match heroic_sideload_entries(&value) {
                Ok(entries) => {
                    for entry in entries {
                        if entry.get("is_installed").and_then(Value::as_bool) == Some(false) {
                            continue;
                        }
                        let install = entry.get("install").unwrap_or(entry);
                        if install.get("is_dlc").and_then(Value::as_bool) == Some(true)
                            || entry.get("is_dlc").and_then(Value::as_bool) == Some(true)
                        {
                            continue;
                        }
                        if formats::string(install, &["platform"])
                            .or_else(|| formats::string(entry, &["platform"]))
                            .is_some_and(|p| p.eq_ignore_ascii_case("browser"))
                        {
                            continue;
                        }
                        let result = (|| {
                            let id = formats::string(entry, &["app_name"])
                                .or_else(|| formats::string(entry, &["appName"]))
                                .ok_or(CollectionIssue::UnsupportedFormat)?;
                            validate_heroic_id(id)?;
                            let exe_raw = formats::string(install, &["executable"])
                                .or_else(|| formats::string(entry, &["executable"]))
                                .filter(|s| !s.is_empty());
                            let folder_raw = formats::string(entry, &["folder_name"])
                                .or_else(|| formats::string(install, &["install_path"]))
                                .or_else(|| formats::string(entry, &["install_path"]))
                                .filter(|s| !s.is_empty());
                            let (directory, executable) = if let Some(folder) = folder_raw {
                                let dir = PathBuf::from(folder);
                                let exe = exe_raw.map(|e| dir.join(e));
                                (dir, exe)
                            } else {
                                let exe = PathBuf::from(
                                    exe_raw.ok_or(CollectionIssue::UnsupportedFormat)?,
                                );
                                if !physical_syntax(&exe) {
                                    return Err(CollectionIssue::UnsafePath);
                                }
                                let dir =
                                    exe.parent().ok_or(CollectionIssue::UnsafePath)?.to_owned();
                                (dir, Some(exe))
                            };
                            discovery::add(
                                games,
                                instance,
                                root,
                                root,
                                &sideload_index,
                                Candidate {
                                    id,
                                    name: formats::string(entry, &["title"])
                                        .filter(|t| !t.is_empty())
                                        .unwrap_or("Heroic sideloaded app"),
                                    installation: directory,
                                    executable,
                                    build: None,
                                },
                            )
                        })();
                        if let Err(issue) = result {
                            gap(gaps, Area::Discovery, "heroic.game", issue);
                        }
                    }
                }
                Err(issue) => gap(gaps, Area::Discovery, "heroic.sideload", issue),
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.sideload", issue);
        }
    }

    if !any_store_present {
        return Err(CollectionIssue::Missing);
    }
    Ok(())
}

fn validate_heroic_id(id: &str) -> Result<(), CollectionIssue> {
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\']) {
        return Err(CollectionIssue::UnsafePath);
    }
    Ok(())
}

fn heroic_gog_entries(value: &Value) -> Result<&[Value], CollectionIssue> {
    if let Some(arr) = value.as_array() {
        return Ok(arr);
    }
    let obj = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if let Some(installed) = obj.get("installed") {
        installed
            .as_array()
            .map(Vec::as_slice)
            .ok_or(CollectionIssue::UnsupportedFormat)
    } else if obj.is_empty() {
        Ok(&[])
    } else {
        Err(CollectionIssue::UnsupportedFormat)
    }
}

fn heroic_nile_entries(value: &Value) -> Result<&[Value], CollectionIssue> {
    if let Some(arr) = value.as_array() {
        return Ok(arr);
    }
    let obj = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if let Some(installed) = obj.get("installed") {
        installed
            .as_array()
            .map(Vec::as_slice)
            .ok_or(CollectionIssue::UnsupportedFormat)
    } else if obj.is_empty() {
        Ok(&[])
    } else {
        Err(CollectionIssue::UnsupportedFormat)
    }
}

fn heroic_sideload_entries(value: &Value) -> Result<&[Value], CollectionIssue> {
    if let Some(arr) = value.as_array() {
        return Ok(arr);
    }
    let obj = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if let Some(games) = obj.get("games") {
        games
            .as_array()
            .map(Vec::as_slice)
            .ok_or(CollectionIssue::UnsupportedFormat)
    } else if obj.is_empty() {
        Ok(&[])
    } else {
        Err(CollectionIssue::UnsupportedFormat)
    }
}

fn heroic_gog_titles(
    host: &dyn Host,
    root: &Path,
    gaps: &mut Vec<Gap>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let doc = match discovery::document(host, &root.join("gog_store/library.json"), "json") {
        Ok(doc) => doc,
        Err(CollectionIssue::Missing) => return map,
        Err(issue) => {
            gap(gaps, Area::Discovery, "heroic.gog_library", issue);
            return map;
        }
    };
    let entries = doc
        .get("games")
        .and_then(Value::as_array)
        .or_else(|| doc.as_array());
    let Some(entries) = entries else {
        return map;
    };
    for item in entries {
        if let Some(id) =
            formats::string(item, &["app_name"]).or_else(|| formats::string(item, &["appName"]))
            && let Some(title) = formats::string(item, &["title"]).filter(|t| !t.is_empty())
        {
            map.insert(id.to_owned(), title.to_owned());
        }
    }
    map
}

fn heroic_nile_titles(
    host: &dyn Host,
    root: &Path,
    gaps: &mut Vec<Gap>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let doc = match discovery::document(host, &root.join("nile_config/library.json"), "json") {
        Ok(doc) => doc,
        Err(CollectionIssue::Missing) => {
            match discovery::document(host, &root.join("nile_config/nile/library.json"), "json") {
                Ok(doc) => doc,
                Err(CollectionIssue::Missing) => return map,
                Err(issue) => {
                    gap(gaps, Area::Discovery, "heroic.nile_library", issue);
                    return map;
                }
            }
        }
        Err(issue) => {
            gap(gaps, Area::Discovery, "heroic.nile_library", issue);
            return map;
        }
    };
    let entries = doc
        .as_array()
        .or_else(|| doc.get("games").and_then(Value::as_array));
    let Some(entries) = entries else {
        return map;
    };
    for item in entries {
        let id = formats::string(item, &["id"])
            .or_else(|| formats::string(item, &["app_name"]))
            .or_else(|| formats::string(item, &["appName"]))
            .or_else(|| formats::string(item, &["product", "id"]));
        let title = formats::string(item, &["title"])
            .or_else(|| formats::string(item, &["product", "title"]))
            .filter(|t| !t.is_empty());
        if let (Some(id), Some(title)) = (id, title) {
            map.insert(id.to_owned(), title.to_owned());
        }
    }
    map
}

fn collect_heroic<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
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
                && !crate::collection::chain::collect_prefix_wrappers(
                    c,
                    config,
                    &wrapper_tokens,
                    &game.installation,
                    source_for("wrapperOptions"),
                ))
        {
            adapters::unclear(config);
        }
    }
    if get("beforeLaunchScriptPath")
        .and_then(Value::as_str)
        .is_some_and(|v| !v.is_empty())
    {
        adapters::unclear(config);
    }
    config.prefix = adapters::path(get("winePrefix").and_then(Value::as_str));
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
            if let Some(mut inv) = crate::collection::gamescope::parse(&tokens, &mut at) {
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
            if crate::collection::chain::safe_trailing_arg(&tok.text, tok.plain)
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
                .insert(tool_key.into(), gsa_core::model::SettingValue::Boolean(b));
        }
    }
    let wine_version_obj = get("wineVersion").and_then(Value::as_object);
    config.runner = adapters::path(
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
            name: crate::collection::steam::sanitize_runner_display_name(name)
                .unwrap_or_else(|| "Custom/other runner".into()),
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

    if !is_native_linux {
        if is_proton_runner {
            if get("enableWineWayland").and_then(Value::as_bool) == Some(true) {
                adapters::env(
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
                adapters::env(config, &["PROTON_ENABLE_HDR=1".into()], src);
            }
            if get("enableWoW64").and_then(Value::as_bool) == Some(true) {
                adapters::env(
                    config,
                    &["PROTON_USE_WOW64=1".into()],
                    source_for("enableWoW64"),
                );
            }
            if get("enableFsync").and_then(Value::as_bool) == Some(false) {
                adapters::env(
                    config,
                    &["PROTON_NO_FSYNC=1".into()],
                    source_for("enableFsync"),
                );
            }
            if get("enableEsync").and_then(Value::as_bool) == Some(false) {
                adapters::env(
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
            adapters::env(
                config,
                &[format!("DXVK_FRAME_RATE={cap}")],
                source_for("enableDXVKFpsLimit"),
            );
        }
    }
    if get("nvidiaPrime").and_then(Value::as_bool) == Some(true) {
        adapters::env(
            config,
            &[
                "__NV_PRIME_RENDER_OFFLOAD=1".into(),
                "__GLX_VENDOR_LIBRARY_NAME=nvidia".into(),
            ],
            source_for("nvidiaPrime"),
        );
    }
    if !env_assignments.is_empty() {
        adapters::env(config, &env_assignments, source_for("enviromentOptions"));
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
            install_path: adapters::path(formats::string(entry, &["install_path"])),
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
            install_path: adapters::path(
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
                formats::string(entry, &["app_name"])
                    .or_else(|| formats::string(entry, &["appName"]))
                    == Some(game.local_id.as_str())
            })
            .collect();
        let entry = match matches.as_slice() {
            [] => return Err(CollectionIssue::Changed),
            [single] => *single,
            _ => return Err(CollectionIssue::Ambiguous),
        };
        if entry.get("is_installed").and_then(Value::as_bool) == Some(false) {
            return Err(CollectionIssue::Changed);
        }
        let install = entry.get("install").unwrap_or(entry);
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
            adapters::path(Some(folder))
        } else {
            adapters::path(exe_raw).and_then(|p| p.parent().map(Path::to_owned))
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
        install_path: adapters::path(formats::string(entry, &["install_path"])),
        executable: formats::string(entry, &["executable"])
            .filter(|exe| !exe.is_empty())
            .map(|exe| game.installation.join(exe)),
        platform: formats::string(entry, &["platform"]),
    })
}
