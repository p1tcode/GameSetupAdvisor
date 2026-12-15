use super::{
    adapters::{Collector, Configuration},
    io::{Host, Kind},
    model::*,
};
use gsa_core::model::SettingValue;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path, sync::OnceLock};

const UNREAL_ENGINE_TOML: &str = include_str!("../../../../data/engines/unreal.toml");
const BODYCAM_GAME_TOML: &str = include_str!("../../../../data/games/bodycam.toml");
const CS2_GAME_TOML: &str = include_str!("../../../../data/games/cs2.toml");
const CYBERPUNK_GAME_TOML: &str = include_str!("../../../../data/games/cyberpunk.toml");
const DARKTIDE_GAME_TOML: &str = include_str!("../../../../data/games/darktide.toml");
const SPACE_MARINE_2_GAME_TOML: &str = include_str!("../../../../data/games/space_marine_2.toml");

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameIdentifiers {
    #[serde(default)]
    pub steam: Vec<u32>,
    #[serde(default)]
    pub gog: Vec<String>,
    #[serde(default)]
    pub epic: Vec<String>,
    #[serde(default)]
    pub executables: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameProbes {
    #[serde(default)]
    pub steam_userdata_cfg: Option<String>,
    #[serde(default)]
    pub game_relative_cfgs: Vec<String>,
    #[serde(default)]
    pub prefix_appdata_json: Option<String>,
    #[serde(default)]
    pub bin_dir: Option<String>,
    #[serde(default)]
    pub prefix_appdata_user_cfg: Option<String>,
    #[serde(default)]
    pub user_cfg_suffix: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub requires_d3d12: bool,
    #[serde(default)]
    pub knowledge_source_id: Option<String>,
    #[serde(default)]
    pub identifiers: GameIdentifiers,
    #[serde(default)]
    pub probes: GameProbes,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnrealLocation {
    label: String,
    relative: String,
    #[serde(default)]
    windows_only: bool,
}

#[derive(Clone, Debug, Deserialize)]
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

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnrealEngineSpec {
    #[allow(dead_code)]
    id: String,
    #[allow(dead_code)]
    name: String,
    probes: UnrealProbes,
}

static GAME_CATALOG: OnceLock<Result<Vec<GameSpec>, &'static str>> = OnceLock::new();
static UNREAL_SPEC: OnceLock<Result<UnrealEngineSpec, &'static str>> = OnceLock::new();

#[doc(hidden)]
pub fn game_catalog() -> Option<&'static [GameSpec]> {
    GAME_CATALOG
        .get_or_init(|| {
            let mut specs = Vec::new();
            for raw in [
                BODYCAM_GAME_TOML,
                CS2_GAME_TOML,
                CYBERPUNK_GAME_TOML,
                DARKTIDE_GAME_TOML,
                SPACE_MARINE_2_GAME_TOML,
            ] {
                let parsed: GameSpec =
                    toml::from_str(raw).map_err(|_| "invalid builtin game catalog")?;
                specs.push(parsed);
            }
            Ok(specs)
        })
        .as_deref()
        .ok()
}

fn unreal_spec() -> Option<&'static UnrealEngineSpec> {
    UNREAL_SPEC
        .get_or_init(|| {
            toml::from_str(UNREAL_ENGINE_TOML).map_err(|_| "invalid builtin unreal catalog")
        })
        .as_ref()
        .ok()
}

fn exe_basename_matches(path: Option<&Path>, candidates: &[String]) -> bool {
    let Some(name) = path
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
    else {
        return false;
    };
    candidates.iter().any(|c| c.eq_ignore_ascii_case(&name))
}

fn matches_game_spec(
    spec: &GameSpec,
    launcher: Launcher,
    local_id: &str,
    steam_app_id: Option<u32>,
    executable: Option<&Path>,
    title: Option<&str>,
) -> bool {
    let bare_id = local_id
        .rsplit_once(':')
        .map(|(_, r)| r)
        .unwrap_or(local_id);
    if launcher == Launcher::Steam {
        if let Some(app_id) = steam_app_id
            && spec.identifiers.steam.contains(&app_id)
        {
            return true;
        }
        if let Ok(parsed) = bare_id.parse::<u32>()
            && spec.identifiers.steam.contains(&parsed)
        {
            return true;
        }
    }
    if matches!(
        launcher,
        Launcher::Heroic | Launcher::Lutris | Launcher::Faugus | Launcher::Bottles | Launcher::Itch
    ) && !bare_id.is_empty()
        && (spec
            .identifiers
            .gog
            .iter()
            .any(|id| id.eq_ignore_ascii_case(bare_id))
            || spec
                .identifiers
                .epic
                .iter()
                .any(|id| id.eq_ignore_ascii_case(bare_id)))
    {
        return true;
    }
    if exe_basename_matches(executable, &spec.identifiers.executables) {
        return true;
    }
    title.is_some_and(|t| t.eq_ignore_ascii_case(&spec.name))
}

#[doc(hidden)]
pub fn match_game_probe(id: &str, game: &Game) -> Option<&'static GameSpec> {
    game_catalog()?.iter().find(|spec| {
        spec.id == id
            && matches_game_spec(
                spec,
                game.instance.launcher,
                &game.local_id,
                None,
                game.executable.as_deref(),
                None,
            )
    })
}

#[doc(hidden)]
pub fn match_report_game(report: &AutomaticReport) -> Option<&'static GameSpec> {
    let steam_app_id = report
        .assessment
        .advice_context
        .as_ref()
        .and_then(|c| c.steam_app_id);
    game_catalog()?.iter().find(|spec| {
        matches_game_spec(
            spec,
            report.integration.launcher,
            &report.integration.id,
            steam_app_id,
            None,
            Some(report.game.title.as_str()),
        )
    })
}

#[doc(hidden)]
pub fn documented_d3d12_game(report: &AutomaticReport) -> Option<(&'static str, &'static str)> {
    let spec = match_report_game(report)?;
    if !spec.requires_d3d12 {
        return None;
    }
    Some((spec.name.as_str(), spec.knowledge_source_id.as_deref()?))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IniMode {
    Strict,
    Goverlay,
    Unreal,
}

#[doc(hidden)]
pub fn ini(bytes: &[u8]) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, IniMode::Strict)
}

#[doc(hidden)]
pub fn goverlay_ini(bytes: &[u8]) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, IniMode::Goverlay)
}

#[doc(hidden)]
pub fn unreal_ini(bytes: &[u8]) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, IniMode::Unreal)
}

fn parse_ini(
    bytes: &[u8],
    mode: IniMode,
) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let goverlay = mode == IniMode::Goverlay;
    let unreal = mode == IniMode::Unreal;
    let mut section = String::new();
    let mut result = BTreeMap::new();
    let mut array_seq = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].into();
            continue;
        }
        let goverlay_raw_section = goverlay
            && matches!(
                section.to_ascii_lowercase().as_str(),
                "wrappers"
                    | "customwrappers"
                    | "args"
                    | "customarguments"
                    | "prelaunch"
                    | "customprelaunch"
                    | "postlaunch"
                    | "custompostlaunch"
            );
        let (key, value) = if goverlay_raw_section {
            // GOverlay 2.0 stores wrapper/pre/post/arg entries as `<cmd>=1` (where `<cmd>`
            // itself can contain `=`, e.g. `systemd-inhibit --what=idle:sleep=1`) or bare lines.
            match line.rsplit_once('=') {
                Some((k, v)) if matches!(v.trim(), "0" | "1") => (k, v),
                _ => (line, "1"),
            }
        } else {
            match line.split_once('=') {
                Some(pair) => pair,
                // C006 explicitly handles bare [Env] wrapper controls.
                None if goverlay
                    && section.eq_ignore_ascii_case("Env")
                    && (line.eq_ignore_ascii_case("game-performance")
                        || line.eq_ignore_ascii_case("gamemoderun")) =>
                {
                    (line, "1")
                }
                None => return Err(CollectionIssue::UnsupportedFormat),
            }
        };
        let trimmed_key = key.trim();
        let trimmed_val = value.trim().trim_matches('"').into();
        if result.len() >= 4096 {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if unreal && trimmed_key.starts_with(['+', '-', '.', '!']) {
            // Unreal Engine config array mutations (+ArrayKey=..., -ArrayKey=...) may appear
            // multiple times under the same key; retain them distinctly without failing parse.
            array_seq += 1;
            result.insert(
                (section.clone(), format!("{trimmed_key}#{array_seq}")),
                trimmed_val,
            );
        } else if unreal {
            result.insert((section.clone(), trimmed_key.into()), trimmed_val);
        } else if result
            .insert((section.clone(), trimmed_key.into()), trimmed_val)
            .is_some()
        {
            return Err(CollectionIssue::UnsupportedFormat);
        }
    }
    Ok(result)
}

fn scalar(value: &str) -> SettingValue {
    match value.to_ascii_lowercase().as_str() {
        "true" | "on" => SettingValue::Boolean(true),
        "false" | "off" => SettingValue::Boolean(false),
        _ => value
            .parse::<i32>()
            .map(SettingValue::Integer)
            .unwrap_or(SettingValue::Unknown),
    }
}

fn collect_unreal_file<H: Host>(
    c: &mut Collector<'_, H>,
    path: &std::path::Path,
    label: &str,
    spec: &UnrealEngineSpec,
    config: &mut Configuration,
) {
    if let Ok(Some(bytes)) = c.optional_bytes(path, Area::Game, label) {
        match unreal_ini(&bytes) {
            Ok(values) => {
                for ((section, key), value) in values {
                    if section == spec.probes.ini_section
                        && spec.probes.keys.iter().any(|k| k == &key)
                    {
                        let value = if key == "FrameRateLimit" {
                            value
                                .parse::<f64>()
                                .ok()
                                .filter(|n| {
                                    n.is_finite() && *n >= 0.0 && *n <= 1000.0 && n.fract() == 0.0
                                })
                                .map(|n| SettingValue::Integer(n as i32))
                                .unwrap_or(SettingValue::Unknown)
                        } else {
                            scalar(&value)
                        };
                        config
                            .game_declarations
                            .insert(format!("{label}.{key}"), value);
                    }
                }
            }
            Err(issue) => gap(&mut c.gaps, Area::Game, label, issue),
        }
    }
}

fn probe_prefix_unreal<H: Host>(
    c: &mut Collector<'_, H>,
    prefix: &std::path::Path,
    spec: &UnrealEngineSpec,
    config: &mut Configuration,
) {
    let resolved_prefix = c
        .host
        .resolve_root(prefix)
        .unwrap_or_else(|_| prefix.to_path_buf());
    let users_dir = resolved_prefix.join("drive_c/users");
    let Ok(users) = c.host.list(&users_dir) else {
        return;
    };
    for user in users
        .into_iter()
        .filter(|e| e.kind == Kind::Directory && e.name != "Public")
        .take(8)
    {
        let local_app_data = users_dir.join(&user.name).join("AppData/Local");
        let Ok(projects) = c.host.list(&local_app_data) else {
            continue;
        };
        for project in projects
            .into_iter()
            .filter(|e| e.kind == Kind::Directory)
            .take(32)
        {
            let saved_config = local_app_data
                .join(&project.name)
                .join(&spec.probes.saved_appdata_subdir);
            let Ok(platforms) = c.host.list(&saved_config) else {
                continue;
            };
            for platform in platforms
                .into_iter()
                .filter(|e| {
                    e.kind == Kind::Directory
                        && e.name
                            .to_str()
                            .is_some_and(|s| s.starts_with(&spec.probes.windows_platform_prefix))
                })
                .take(4)
            {
                let ini_path = saved_config
                    .join(&platform.name)
                    .join(&spec.probes.saved_ini_name);
                collect_unreal_file(c, &ini_path, "unreal.saved_windows", spec, config);
            }
        }
    }
}

#[doc(hidden)]
pub fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, config: &mut Configuration) {
    // Frame-pacing files are handled separately with source and precedence metadata.
    if !config.tool_paths.contains_key("GSA_BGMOD_CONFIG")
        && let Ok(bytes) = c.bytes(
            &game.installation.join("bgmod.conf"),
            Area::Tools,
            "goverlay",
        )
    {
        match goverlay_ini(&bytes) {
            Ok(values) => {
                for ((section, key), value) in values {
                    if (section == "Config" && key == "GOVERLAY_TWEAKS")
                        || (section == "Env"
                            && matches!(
                                key.as_str(),
                                "PROTON_VKD3D_LOWLATENCY"
                                    | "PROTON_USE_WINED3D"
                                    | "VKD3D_LOW_LATENCY_OFFSET"
                            ))
                    {
                        config
                            .tools
                            .insert(format!("goverlay.{key}"), scalar(&value));
                    }
                }
            }
            Err(issue) => gap(&mut c.gaps, Area::Tools, "goverlay", issue),
        }
    }
    if let Some(spec) = unreal_spec() {
        for loc in &spec.probes.locations {
            if config.native_scope() && loc.windows_only {
                continue;
            }
            collect_unreal_file(
                c,
                &game.installation.join(&loc.relative),
                &loc.label,
                spec,
                config,
            );
        }
        if !config.native_scope()
            && let Some(prefix) = config.prefix.clone()
        {
            probe_prefix_unreal(c, &prefix, spec, config);
        }
    }
    gap(
        &mut c.gaps,
        Area::Tools,
        "wrapper_participation_config_precedence_and_versions",
        CollectionIssue::NotCollected,
    );
    gap(
        &mut c.gaps,
        Area::Game,
        "game_specific_renderer_and_frame_generation_settings",
        CollectionIssue::NotCollected,
    );
}
