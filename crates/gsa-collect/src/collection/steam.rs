use super::{
    adapters::{self, Collector, Configuration},
    appinfo,
    discovery::{self, Paths},
    formats,
    io::{Host, MAX_CONFIG},
    model::*,
};
use gsa_core::model::FactKind;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

fn optional_string<'a>(
    mut value: &'a Value,
    keys: &[&str],
) -> Result<Option<&'a str>, CollectionIssue> {
    for key in keys {
        let map = value
            .as_object()
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let Some(next) = map.get(*key) else {
            return Ok(None);
        };
        value = next;
    }
    value
        .as_str()
        .map(|s| (!s.is_empty()).then_some(s))
        .ok_or(CollectionIssue::UnsupportedFormat)
}
fn name<'a>(value: &'a Value, id: &str) -> Result<Option<&'a str>, CollectionIssue> {
    optional_string(
        value,
        &[
            "installconfigstore",
            "software",
            "valve",
            "steam",
            "compattoolmapping",
            id,
            "name",
        ],
    )
}
pub(crate) fn sanitize_runner_display_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()
        && trimmed.len() <= 96
        && !trimmed
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '@' | '$' | '=' | '<' | '>')))
    .then(|| trimmed.to_owned())
}

pub(crate) fn label(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "proton-cachyos-slr" => "Proton-CachyOS SLR".into(),
        "proton-cachyos" => "Proton-CachyOS".into(),
        "proton_experimental" => "Proton Experimental".into(),
        "proton_hotfix" => "Proton Hotfix".into(),
        "proton-stable" => "Proton stable".into(),
        "native" => "Native (no compatibility tool)".into(),
        "steamlinuxruntime" => "Steam Linux Runtime 1.0 (scout)".into(),
        "steamlinuxruntime_soldier" => "Steam Linux Runtime 2.0 (soldier)".into(),
        "steamlinuxruntime_sniper" => "Steam Linux Runtime 3.0 (sniper)".into(),
        "steamlinuxruntime_4" => "Steam Linux Runtime 4.0".into(),
        _ => sanitize_runner_display_name(name)
            .unwrap_or_else(|| "Custom/other compatibility tool".into()),
    }
}
#[cfg_attr(not(test), allow(dead_code))]
pub fn resolve<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    settings: &Value,
) {
    resolve_with_cache(c, paths, game, config, settings, None);
}

pub(crate) fn resolve_with_cache<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    settings: &Value,
    cached_appinfo: Option<&(BTreeMap<u32, Value>, String)>,
) {
    let result = (|| {
        let explicit = name(settings, &game.local_id)?;
        // Preserve the declared choice even if its installation cannot be resolved.
        if let Some(tool) = explicit {
            config.runner_selection = Some(RunnerSelection {
                name: label(tool),
                source: "steam.per_game_mapping".into(),
                installation_found: false,
            });
            if tool == "native" {
                config.prefix = None;
                super::steam_execution::native(config, "steam.per_game_mapping");
                return Ok(None);
            }
            if let Some((root, platform, display_name)) =
                adapters::find_runner_with_name(c, paths, &game.launcher_root, tool)?
            {
                if let Some(display_name) = display_name
                    && let Some(selection) = &mut config.runner_selection
                {
                    selection.name = display_name;
                }
                super::steam_execution::apply_platform(config, platform, "steam.per_game_mapping");
                return Ok(Some(root));
            }
        }
        let id = game
            .local_id
            .parse::<u32>()
            .map_err(|_| CollectionIssue::UnsupportedFormat)?;
        let owned_cache;
        let (cache, sha) = if let Some((cache, hash)) = cached_appinfo
            && cache.contains_key(&appinfo::PLAY_MANIFEST)
            && (explicit.is_some() || cache.contains_key(&id))
        {
            (cache, hash.clone())
        } else {
            let (cache, data) = appinfo::read(
                c.host,
                &game.launcher_root.join("appcache/appinfo.vdf"),
                &BTreeSet::from([id, appinfo::PLAY_MANIFEST]),
            )?;
            owned_cache = cache;
            (&owned_cache, data.hash)
        };
        c.observations.push(Observation {
            source: "steam.appinfo".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some(sha),
        });
        let manifest = cache
            .get(&appinfo::PLAY_MANIFEST)
            .ok_or(CollectionIssue::Missing)?;
        let (tool, source) = if let Some(tool) = explicit {
            (tool.into(), "steam.per_game_mapping")
        } else {
            let app = cache.get(&id).ok_or(CollectionIssue::Missing)?;
            choose(c, paths, settings, app, manifest, &game.local_id)?
        };
        config.runner_selection = Some(RunnerSelection {
            name: label(&tool),
            source: source.into(),
            installation_found: false,
        });
        if tool == "native" {
            config.prefix = None;
            super::steam_execution::native(config, source);
            return Ok(None);
        }
        let custom = if explicit.is_some() {
            None
        } else {
            adapters::find_runner_with_name(c, paths, &game.launcher_root, &tool)?
        };
        let root = if let Some((root, platform, display_name)) = custom {
            if let Some(display_name) = display_name
                && let Some(selection) = &mut config.runner_selection
            {
                selection.name = display_name;
            }
            super::steam_execution::apply_platform(config, platform, source);
            Some(root)
        } else {
            let id = builtin_id(manifest, &tool)?;
            if let Some(runtime) = id.and_then(SteamRuntime::from_app_id) {
                super::steam_execution::native(config, source);
                config.execution.compatibility = CompatibilityKind::SteamLinuxRuntime;
                config.execution.steam_runtime = Some(RuntimeSelection {
                    runtime,
                    source: source.into(),
                    installation_found: false,
                });
                if let Some(selection) = config.runner_selection.as_mut() {
                    selection.name = runtime.name().into();
                }
                config.prefix = None;
            } else if let Some(entry) = matching_entry(manifest, &tool)? {
                super::steam_execution::platform(config, entry, source);
            }
            match id {
                Some(id) => installed_app_root(c, game, id)?,
                None => None,
            }
        };
        root.map(Some).ok_or(CollectionIssue::Missing)
    })();
    match result {
        Ok(root) => {
            if let Some(selection) = &mut config.runner_selection {
                selection.installation_found = root.is_some();
            }
            if let Some(runtime) = &mut config.execution.steam_runtime {
                runtime.installation_found = root.is_some();
            }
            config.runner = root;
        }
        Err(issue) => {
            gap(
                &mut c.gaps,
                Area::Runner,
                "steam.compatibility_resolution",
                issue,
            );
        }
    }
}
fn choose<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    settings: &Value,
    app: &Value,
    manifest: &Value,
    id: &str,
) -> Result<(String, &'static str), CollectionIssue> {
    if let Some(tool) = name(settings, id)? {
        return Ok((tool.into(), "steam.per_game_mapping"));
    }
    if let Some(tool) = optional_string(
        app,
        &[
            "appinfo",
            "common",
            "steam_deck_compatibility",
            "configuration",
            "recommended_runtime",
        ],
    )?
    .filter(|s| *s != "native")
    {
        // os-release may be a documented root alias; no arbitrary includes/shell.
        let os = c.host.resolve_root(&paths.etc.join("os-release"))?;
        let bytes = c.bytes(&os, Area::System, "system.os_release")?;
        let text = std::str::from_utf8(&bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
        let mut fields = BTreeMap::new();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=')
                && ["ID", "VARIANT_ID"].contains(&key)
                && fields
                    .insert(key, value.trim_matches(['\'', '"']))
                    .is_some()
            {
                return Err(CollectionIssue::Ambiguous);
            }
        }
        if fields.get("ID") == Some(&"steamos") && fields.get("VARIANT_ID") == Some(&"steamdeck") {
            return Ok((tool.into(), "steam.deck_recommendation"));
        }
        if !fields.contains_key("ID")
            || (fields.get("ID") == Some(&"steamos") && !fields.contains_key("VARIANT_ID"))
        {
            return Err(CollectionIssue::UnsupportedFormat);
        }
    }
    if let Some(tool) = optional_string(
        manifest,
        &["appinfo", "extended", "app_mappings", id, "tool"],
    )? {
        return Ok((tool.into(), "steam.app_default"));
    }
    let oslist = optional_string(app, &["appinfo", "common", "oslist"])?
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if oslist.split(',').any(|os| os == "linux") {
        return Ok(("native".into(), "steam.native_platform"));
    }
    if !oslist.split(',').any(|os| os == "windows") {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    if let Some(tool) = name(settings, "0")? {
        return Ok((tool.into(), "steam.global_mapping"));
    }
    for key in [id, "0"] {
        if let Some(tool) = optional_string(
            settings,
            &[
                "installconfigstore",
                "software",
                "valve",
                "steam",
                "toolmapping",
                key,
                "name",
            ],
        )? {
            return Ok((tool.into(), "steam.legacy_mapping"));
        }
    }
    Ok(("proton-stable".into(), "steam.stable_fallback"))
}
fn matching_entry<'a>(
    manifest: &'a Value,
    tool: &str,
) -> Result<Option<&'a Value>, CollectionIssue> {
    let entries = formats::at(manifest, &["appinfo", "extended", "compat_tools"])
        .and_then(Value::as_object)
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let mut found = None;
    for (key, value) in entries {
        if key.eq_ignore_ascii_case(tool)
            || formats::string(value, &["aliases"])
                .is_some_and(|s| s.split(',').any(|alias| alias.eq_ignore_ascii_case(tool)))
        {
            if found.is_some() {
                return Err(CollectionIssue::Ambiguous);
            }
            found = Some(value);
        }
    }
    Ok(found)
}
fn builtin_id(manifest: &Value, tool: &str) -> Result<Option<u32>, CollectionIssue> {
    matching_entry(manifest, tool)?
        .map(|entry| {
            entry
                .get("appid")
                .and_then(|v| {
                    v.as_str()
                        .and_then(|s| s.parse::<u32>().ok())
                        .or_else(|| v.as_u64().and_then(|n| u32::try_from(n).ok()))
                })
                .ok_or(CollectionIssue::UnsupportedFormat)
        })
        .transpose()
}
pub(super) fn installed_app_root<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    game: &Game,
    id: u32,
) -> Result<Option<PathBuf>, CollectionIssue> {
    let mut libraries = BTreeSet::from([game.launcher_root.clone()]);
    if let Some(root) = game.index.parent().and_then(|p| p.parent()) {
        libraries.insert(root.to_owned());
    }
    match discovery::document(
        c.host,
        &game.launcher_root.join("steamapps/libraryfolders.vdf"),
        "vdf",
    ) {
        Ok(value) => {
            let map = value
                .get("libraryfolders")
                .and_then(Value::as_object)
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            for (key, value) in map {
                if !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()) {
                    let path = formats::string(value, &["path"])
                        .or_else(|| value.as_str())
                        .ok_or(CollectionIssue::UnsupportedFormat)?;
                    match c.host.resolve_root(std::path::Path::new(path)) {
                        Ok(resolved) => {
                            libraries.insert(resolved);
                        }
                        Err(CollectionIssue::Missing) => {
                            gap(
                                &mut c.gaps,
                                Area::Launcher,
                                "steam.library",
                                CollectionIssue::Missing,
                            );
                            continue;
                        }
                        Err(issue) => return Err(issue),
                    }
                }
                if libraries.len() > 64 {
                    return Err(CollectionIssue::Limit);
                }
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => return Err(issue),
    }
    let mut found = BTreeSet::new();
    for root in libraries {
        let path = root.join(format!("steamapps/appmanifest_{id}.acf"));
        let data = match c.host.read(&path, MAX_CONFIG) {
            Ok(d) => d,
            Err(CollectionIssue::Missing) => continue,
            Err(e) => return Err(e),
        };
        let value = formats::vdf(&data.bytes)?;
        if formats::string(&value, &["appstate", "appid"]) != Some(id.to_string().as_str()) {
            return Err(CollectionIssue::Changed);
        }
        let dir = formats::string(&value, &["appstate", "installdir"])
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        if dir.is_empty() || dir.contains(['/', '\\']) || matches!(dir, "." | "..") {
            return Err(CollectionIssue::UnsafePath);
        }
        found.insert(
            c.host
                .resolve_root(&root.join("steamapps/common").join(dir))?,
        );
        c.observations.push(Observation {
            source: "steam.runner_manifest".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some(data.hash),
        });
    }
    if found.len() > 1 {
        return Err(CollectionIssue::Ambiguous);
    }
    Ok(found.into_iter().next())
}
