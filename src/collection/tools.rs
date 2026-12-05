use super::{
    adapters::{Collector, Configuration},
    io::Host,
    model::*,
};
use crate::model::SettingValue;
use std::collections::BTreeMap;

pub(super) fn ini(bytes: &[u8]) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, false)
}

pub(crate) fn goverlay_ini(
    bytes: &[u8],
) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    parse_ini(bytes, true)
}

fn parse_ini(
    bytes: &[u8],
    goverlay: bool,
) -> Result<BTreeMap<(String, String), String>, CollectionIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let mut section = String::new();
    let mut result = BTreeMap::new();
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
        if result.len() >= 4096
            || result
                .insert(
                    (section.clone(), key.trim().into()),
                    value.trim().trim_matches('"').into(),
                )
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
        if let Ok(Some(bytes)) =
            c.optional_bytes(&game.installation.join(relative), Area::Game, label)
        {
            match ini(&bytes) {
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
                                        n.is_finite()
                                            && *n >= 0.0
                                            && *n <= 1000.0
                                            && n.fract() == 0.0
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
