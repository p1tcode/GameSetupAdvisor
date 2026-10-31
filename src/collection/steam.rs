use super::{
    adapters::{self, Collector, Configuration},
    appinfo,
    discovery::{self, Paths},
    formats,
    io::{Host, MAX_CONFIG},
    model::*,
};
use crate::model::FactKind;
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
fn label(name: &str) -> String {
    match name {
        "proton-cachyos-slr" => "Proton-CachyOS SLR",
        "proton-cachyos" => "Proton-CachyOS",
        "proton_experimental" => "Proton Experimental",
        "proton_hotfix" => "Proton Hotfix",
        "proton-stable" => "Proton stable",
        "native" => "Native (no compatibility tool)",
        _ => "Custom/other compatibility tool",
    }
    .into()
}
pub fn resolve<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
    settings: &Value,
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
                return Ok(None);
            }
            if let Some(root) = adapters::find_runner(c, paths, &game.launcher_root, tool)? {
                return Ok(Some(root));
            }
        }
        let id = game
            .local_id
            .parse::<u32>()
            .map_err(|_| CollectionIssue::UnsupportedFormat)?;
        let (cache, data) = appinfo::read(
            c.host,
            &game.launcher_root.join("appcache/appinfo.vdf"),
            &BTreeSet::from([id, appinfo::PLAY_MANIFEST]),
        )?;
        c.observations.push(Observation {
            source: "steam.appinfo".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some(data.hash),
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
            return Ok(None);
        }
        let custom = if explicit.is_some() {
            None
        } else {
            adapters::find_runner(c, paths, &game.launcher_root, &tool)?
        };
        let root = if custom.is_some() {
            custom
        } else {
            builtin_root(c, game, manifest, &tool)?
        };
        root.map(Some).ok_or(CollectionIssue::Missing)
    })();
    match result {
        Ok(root) => {
            if let Some(selection) = &mut config.runner_selection {
                selection.installation_found = root.is_some();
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
fn choose<H: Host>(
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
fn builtin_root<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    manifest: &Value,
    tool: &str,
) -> Result<Option<PathBuf>, CollectionIssue> {
    let entries = formats::at(manifest, &["appinfo", "extended", "compat_tools"])
        .and_then(Value::as_object)
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let mut ids = BTreeSet::new();
    for (key, value) in entries {
        if key == tool
            || formats::string(value, &["aliases"])
                .is_some_and(|s| s.split(',').any(|alias| alias == tool))
        {
            let id = value
                .get("appid")
                .and_then(|v| {
                    v.as_str()
                        .and_then(|s| s.parse::<u32>().ok())
                        .or_else(|| v.as_u64().and_then(|n| u32::try_from(n).ok()))
                })
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            ids.insert(id);
        }
    }
    if ids.len() > 1 {
        return Err(CollectionIssue::Ambiguous);
    }
    let Some(id) = ids.first() else {
        return Ok(None);
    };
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
                    libraries.insert(c.host.resolve_root(std::path::Path::new(path))?);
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
