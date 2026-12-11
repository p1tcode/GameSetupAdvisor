use super::{
    adapters::{Collector, Configuration},
    io::{Host, Kind},
    model::*,
};
use crate::model::SettingValue;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum IniMode {
    Strict,
    Goverlay,
    Unreal,
}

pub(super) fn ini(bytes: &[u8]) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, IniMode::Strict)
}

pub(crate) fn goverlay_ini(
    bytes: &[u8],
) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, IniMode::Goverlay)
}

pub(super) fn unreal_ini(
    bytes: &[u8],
) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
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
    config: &mut Configuration,
) {
    if let Ok(Some(bytes)) = c.optional_bytes(path, Area::Game, label) {
        match unreal_ini(&bytes) {
            Ok(values) => {
                for ((section, key), value) in values {
                    if section == "/Script/Engine.GameUserSettings"
                        && matches!(key.as_str(), "bUseVSync" | "FrameRateLimit")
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
    config: &mut Configuration,
) {
    let users_dir = prefix.join("drive_c/users");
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
            let saved_config = local_app_data.join(&project.name).join("Saved/Config");
            let Ok(platforms) = c.host.list(&saved_config) else {
                continue;
            };
            for platform in platforms
                .into_iter()
                .filter(|e| {
                    e.kind == Kind::Directory
                        && e.name.to_str().is_some_and(|s| s.starts_with("Windows"))
                })
                .take(4)
            {
                let ini_path = saved_config
                    .join(&platform.name)
                    .join("GameUserSettings.ini");
                collect_unreal_file(c, &ini_path, "unreal.saved_windows", config);
            }
        }
    }
}

pub(crate) fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, config: &mut Configuration) {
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
    // A narrow Unreal config subset. These are declarations, never a claim about
    // which profile or hierarchy the game loads; custom classes stay unknown.
    // These locations are optional probes, not an established engine identity or
    // required configuration. Only absence is quiet; read/parse failures stay gaps.
    for (label, relative) in [
        ("unreal.default", "Config/DefaultGameUserSettings.ini"),
        (
            "unreal.saved_windows",
            "Saved/Config/Windows/GameUserSettings.ini",
        ),
        (
            "unreal.saved_windows_no_editor",
            "Saved/Config/WindowsNoEditor/GameUserSettings.ini",
        ),
        (
            "unreal.saved_linux",
            "Saved/Config/Linux/GameUserSettings.ini",
        ),
    ] {
        if config.native_scope() && label.starts_with("unreal.saved_windows") {
            continue;
        }
        collect_unreal_file(c, &game.installation.join(relative), label, config);
    }
    if !config.native_scope()
        && let Some(prefix) = config.prefix.clone()
    {
        probe_prefix_unreal(c, &prefix, config);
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
