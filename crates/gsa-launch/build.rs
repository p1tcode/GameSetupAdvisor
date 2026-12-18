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
struct TomlRegistry {
    version: String,
    vars: Vec<TomlVarEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlVarEntry {
    key: String,
    tier: String,
    scope: String,
    #[serde(default)]
    windows_only: bool,
    #[serde(default)]
    private_path: bool,
    #[serde(default)]
    advice_key: bool,
    #[serde(default)]
    nvapi: bool,
    #[serde(default)]
    conflict_group: Option<String>,
    #[serde(default)]
    grammar: String,
    #[serde(default)]
    default_value: Option<String>,
}

fn validate_env_key(key: &str) -> Result<(), String> {
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!("invalid env var key '{key}'"));
    }
    Ok(())
}

fn map_tier(raw: &str, key: &str) -> Result<&'static str, String> {
    match raw {
        "tier1" => Ok("EnvTier::Tier1"),
        "collect_only" => Ok("EnvTier::CollectOnly"),
        other => Err(format!("unknown tier '{other}' for '{key}'")),
    }
}

fn map_scope(raw: &str, key: &str) -> Result<&'static str, String> {
    match raw {
        "graphics" => Ok("EnvScope::Graphics"),
        "proton" => Ok("EnvScope::Proton"),
        "nvapi" => Ok("EnvScope::Nvapi"),
        "pacing" => Ok("EnvScope::Pacing"),
        "wine" => Ok("EnvScope::Wine"),
        "wsi" => Ok("EnvScope::Wsi"),
        "overlay" => Ok("EnvScope::Overlay"),
        other => Err(format!("unknown scope '{other}' for '{key}'")),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=../../data/knowledge/env_vars.toml");

    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR").ok_or("CARGO_MANIFEST_DIR not set")?;
    let toml_path = Path::new(&manifest_dir).join("../../data/knowledge/env_vars.toml");
    let raw = fs::read_to_string(&toml_path)?;
    let parsed: TomlRegistry = toml::from_str(&raw)?;

    if parsed.version.trim().is_empty() {
        return Err("env_vars.toml top-level 'version' must not be empty".into());
    }
    if parsed.vars.is_empty() {
        return Err("env_vars.toml must contain at least one [[vars]] entry".into());
    }

    let mut seen_keys = BTreeSet::new();
    let mut out = String::from("pub static REGISTRY: &[EnvVarEntry] = &[\n");

    for entry in &parsed.vars {
        validate_env_key(&entry.key)?;
        if !seen_keys.insert(entry.key.as_str()) {
            return Err(format!("duplicate env var key '{}' in env_vars.toml", entry.key).into());
        }
        let tier = map_tier(&entry.tier, &entry.key)?;
        let scope = map_scope(&entry.scope, &entry.key)?;
        let conflict_group = match &entry.conflict_group {
            Some(group) => format!("Some({group:?})"),
            None => "None".to_owned(),
        };
        let default_value = match &entry.default_value {
            Some(val) => format!("Some({val:?})"),
            None => "None".to_owned(),
        };

        writeln!(
            out,
            "    EnvVarEntry {{\n        key: {:?},\n        tier: {},\n        scope: {},\n        windows_only: {},\n        private_path: {},\n        advice_key: {},\n        nvapi: {},\n        conflict_group: {},\n        grammar: {:?},\n        default_value: {},\n    }},",
            entry.key,
            tier,
            scope,
            entry.windows_only,
            entry.private_path,
            entry.advice_key,
            entry.nvapi,
            conflict_group,
            entry.grammar,
            default_value,
        )?;
    }

    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR not set")?);
    fs::write(out_dir.join("env_registry_gen.rs"), out)?;
    Ok(())
}
