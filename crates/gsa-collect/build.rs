use serde::Deserialize;
use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GameIdentifiers {
    #[serde(default)]
    steam: Vec<u32>,
    #[serde(default)]
    gog: Vec<String>,
    #[serde(default)]
    epic: Vec<String>,
    #[serde(default)]
    executables: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GameProbes {
    #[serde(default)]
    steam_userdata_cfg: Option<String>,
    #[serde(default)]
    game_relative_cfgs: Vec<String>,
    #[serde(default)]
    prefix_appdata_json: Option<String>,
    #[serde(default)]
    bin_dir: Option<String>,
    #[serde(default)]
    prefix_appdata_user_cfg: Option<String>,
    #[serde(default)]
    user_cfg_suffix: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GameSpec {
    id: String,
    name: String,
    #[serde(default)]
    source_id: Option<String>,
    #[serde(default)]
    requires_d3d12: bool,
    #[serde(default)]
    knowledge_source_id: Option<String>,
    #[serde(default)]
    identifiers: Option<GameIdentifiers>,
    #[serde(default)]
    probes: Option<GameProbes>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnrealLocation {
    label: String,
    relative: String,
    #[serde(default)]
    windows_only: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnrealProbes {
    ini_section: String,
    keys: Vec<String>,
    saved_appdata_subdir: String,
    windows_platform_prefix: String,
    saved_ini_name: String,
    #[serde(default)]
    locations: Vec<UnrealLocation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnrealEngineSpec {
    id: String,
    name: String,
    probes: UnrealProbes,
}

fn collect_sorted_toml_files(
    dir: &Path,
    rerun_prefix: &str,
) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    println!("cargo:rerun-if-changed={rerun_prefix}");
    let mut paths: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return Err(format!("non-UTF-8 filename in {}", dir.display()).into());
        };
        paths.push((name.to_owned(), path));
    }
    paths.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = Vec::with_capacity(paths.len());
    for (name, path) in paths {
        println!("cargo:rerun-if-changed={rerun_prefix}/{name}");
        let raw = fs::read_to_string(&path)?;
        out.push((name, raw));
    }
    Ok(out)
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR").ok_or("CARGO_MANIFEST_DIR not set")?;
    let games_dir = Path::new(&manifest_dir).join("../../data/games");
    let engines_dir = Path::new(&manifest_dir).join("../../data/engines");

    let game_files = collect_sorted_toml_files(&games_dir, "../../data/games")?;
    if game_files.is_empty() {
        return Err("data/games must contain at least one .toml file".into());
    }
    let mut seen_game_ids = BTreeSet::new();
    for (name, raw) in &game_files {
        let spec: GameSpec =
            toml::from_str(raw).map_err(|e| format!("invalid game probe TOML {name}: {e}"))?;
        if spec.id.trim().is_empty() || spec.name.trim().is_empty() {
            return Err(format!("game probe {name} has empty id or name").into());
        }
        if !seen_game_ids.insert(spec.id.clone()) {
            return Err(format!("duplicate game probe id '{}' in {name}", spec.id).into());
        }
        let _ = (
            spec.source_id,
            spec.requires_d3d12,
            spec.knowledge_source_id,
            spec.identifiers
                .map(|i| (i.steam, i.gog, i.epic, i.executables)),
            spec.probes.map(|p| {
                (
                    p.steam_userdata_cfg,
                    p.game_relative_cfgs,
                    p.prefix_appdata_json,
                    p.bin_dir,
                    p.prefix_appdata_user_cfg,
                    p.user_cfg_suffix,
                )
            }),
        );
    }

    let engine_files = collect_sorted_toml_files(&engines_dir, "../../data/engines")?;
    if engine_files.is_empty() {
        return Err("data/engines must contain at least one .toml file".into());
    }
    let mut seen_engine_ids = BTreeSet::new();
    for (name, raw) in &engine_files {
        if name == "unreal.toml" {
            let spec: UnrealEngineSpec = toml::from_str(raw)
                .map_err(|e| format!("invalid unreal engine probe TOML {name}: {e}"))?;
            if spec.id.trim().is_empty() || spec.name.trim().is_empty() {
                return Err(format!("engine probe {name} has empty id or name").into());
            }
            if !seen_engine_ids.insert(spec.id.clone()) {
                return Err(format!("duplicate engine probe id '{}' in {name}", spec.id).into());
            }
            let _ = (
                spec.probes.ini_section,
                spec.probes.keys,
                spec.probes.saved_appdata_subdir,
                spec.probes.windows_platform_prefix,
                spec.probes.saved_ini_name,
                spec.probes
                    .locations
                    .into_iter()
                    .map(|l| (l.label, l.relative, l.windows_only))
                    .collect::<Vec<_>>(),
            );
        } else {
            let value: toml::Value = toml::from_str(raw)
                .map_err(|e| format!("invalid engine probe TOML {name}: {e}"))?;
            let id = value
                .get("id")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("engine probe {name} missing string 'id'"))?;
            let engine_name = value
                .get("name")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("engine probe {name} missing string 'name'"))?;
            if id.trim().is_empty() || engine_name.trim().is_empty() {
                return Err(format!("engine probe {name} has empty id or name").into());
            }
            if !seen_engine_ids.insert(id.to_owned()) {
                return Err(format!("duplicate engine probe id '{id}' in {name}").into());
            }
        }
    }

    let mut out = String::from("pub static GAME_TOML_FILES: &[(&str, &str)] = &[\n");
    for (name, raw) in &game_files {
        writeln!(out, "    ({name:?}, {raw:?}),")?;
    }
    out.push_str("];\n\npub static ENGINE_TOML_FILES: &[(&str, &str)] = &[\n");
    for (name, raw) in &engine_files {
        writeln!(out, "    ({name:?}, {raw:?}),")?;
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR not set")?);
    fs::write(out_dir.join("game_probes_gen.rs"), out)?;
    Ok(())
}
