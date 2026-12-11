//! Per-user Cyberpunk graphics settings. The shipped options file contains menu defaults.
use super::{
    adapters::{Collector, Configuration},
    formats,
    io::{Host, Kind},
    *,
};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SOURCE: &str = "cyberpunk.user_settings";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", schemars(rename = "CyberpunkFrameGenerationMode"))]
pub enum Mode {
    Off,
    Dlss,
    Fsr3,
    Fsr4,
    Xess,
    Other,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dlss => "DLSS",
            Self::Fsr3 => "FSR 3",
            Self::Fsr4 => "FSR 4",
            Self::Xess => "XeSS",
            Self::Other => "Unrecognized mode",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "schema",
    schemars(rename = "CyberpunkFrameGenerationMultiplier")
)]
pub enum Multiplier {
    X2,
    X3,
    X4,
    X5,
    X6,
    Dynamic,
    Other,
}
impl Multiplier {
    pub fn label(self) -> &'static str {
        match self {
            Self::X2 => "2×",
            Self::X3 => "3×",
            Self::X4 => "4×",
            Self::X5 => "5×",
            Self::X6 => "6×",
            Self::Dynamic => "Dynamic",
            Self::Other => "Unrecognized multiplier",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "CyberpunkGraphicsSettings"))]
pub struct Settings {
    pub mode: Mode,
    pub multiplier: Option<Multiplier>,
    /// Known frame-generation replacement files found, absent, or directory unread.
    pub replacement_detected: Option<bool>,
}
impl Settings {
    pub fn value_for(&self, key: &str) -> Option<&'static str> {
        match key {
            "FrameGeneration" if self.mode != Mode::Other => Some(self.mode.label()),
            "DLSS_MultiFrameGeneration" if self.mode == Mode::Dlss => self
                .multiplier
                .filter(|m| *m != Multiplier::Other)
                .map(Multiplier::label),
            _ => None,
        }
    }
    pub fn display(&self) -> String {
        if self.mode == Mode::Dlss
            && let Some(multiplier) = self.multiplier
        {
            return format!("DLSS · {}", multiplier.label());
        }
        self.mode.label().into()
    }
}

fn selected_value(option: &Value) -> Result<&str, CollectionIssue> {
    if option["type"] != "string_list" {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let literal = option
        .get("value")
        .map(|v| v.as_str().ok_or(CollectionIssue::UnsupportedFormat))
        .transpose()?;
    let index = option
        .get("index")
        .map(|v| {
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(CollectionIssue::UnsupportedFormat)
        })
        .transpose()?;
    let indexed = match (index, option.get("values")) {
        (Some(i), Some(values)) => Some(
            values
                .as_array()
                .and_then(|v| v.get(i))
                .and_then(Value::as_str)
                .ok_or(CollectionIssue::UnsupportedFormat)?,
        ),
        _ => None,
    };
    if literal.zip(indexed).is_some_and(|(a, b)| a != b) {
        return Err(CollectionIssue::Ambiguous);
    }
    literal
        .or(indexed)
        .ok_or(CollectionIssue::UnsupportedFormat)
}

fn parse(bytes: &[u8]) -> Result<Settings, CollectionIssue> {
    let doc = formats::json(bytes)?;
    let mut groups = doc["data"]
        .as_array()
        .ok_or(CollectionIssue::UnsupportedFormat)?
        .iter()
        .filter(|g| g["group_name"] == "/graphics/presets");
    let group = groups.next().ok_or(CollectionIssue::UnsupportedFormat)?;
    if groups.next().is_some() {
        return Err(CollectionIssue::Ambiguous);
    }
    let options = group["options"]
        .as_array()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let get = |name: &str| {
        let mut found = options.iter().filter(|o| o["name"] == name);
        let first = found.next();
        if found.next().is_some() {
            return Err(CollectionIssue::Ambiguous);
        }
        first.map(selected_value).transpose()
    };
    let mode = match get("FrameGeneration")?
        .ok_or(CollectionIssue::UnsupportedFormat)?
        .to_ascii_lowercase()
        .as_str()
    {
        "off" | "none" | "ui-settings-video-qualitysetting-off" => Mode::Off,
        "dlss" | "ui-settings-video-advanced-dlss_framegeneration" => Mode::Dlss,
        "fsr3" | "ui-settings-video-advanced-fsr3_framegeneration" => Mode::Fsr3,
        "fsr4" | "ui-settings-video-advanced-fsr4_framegeneration" => Mode::Fsr4,
        "xess" | "ui-settings-video-advanced-xess_framegeneration" => Mode::Xess,
        _ => Mode::Other,
    };
    let multiplier = if mode == Mode::Dlss {
        get("DLSS_MultiFrameGeneration")?.map(|raw| {
            let raw = raw
                .strip_prefix("UI-Settings-Video-Advanced-DLSS_MultiFrameGeneration_")
                .unwrap_or(raw);
            match raw.to_ascii_lowercase().as_str() {
                "x2" => Multiplier::X2,
                "x3" => Multiplier::X3,
                "x4" => Multiplier::X4,
                "x5" => Multiplier::X5,
                "x6" => Multiplier::X6,
                "dynamic" => Multiplier::Dynamic,
                _ => Multiplier::Other,
            }
        })
    } else {
        None
    };
    Ok(Settings {
        mode,
        multiplier,
        replacement_detected: None,
    })
}

#[doc(hidden)]
pub fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, config: &mut Configuration) {
    let Some(spec) = super::tools::match_game_probe("cyberpunk", game) else {
        return;
    };
    if config.execution.platform != LaunchPlatform::Windows {
        return;
    }
    let rel_json = spec
        .probes
        .prefix_appdata_json
        .as_deref()
        .unwrap_or("CD Projekt Red/Cyberpunk 2077/UserSettings.json");
    let bin_dir = spec.probes.bin_dir.as_deref().unwrap_or("bin/x64");
    let result = (|| {
        let prefix = c
            .host
            .resolve_root(config.prefix.as_deref().ok_or(CollectionIssue::Missing)?)?;
        let steam_path = prefix
            .join("drive_c/users/steamuser/AppData/Local")
            .join(rel_json);
        let bytes = match c.optional_bytes(&steam_path, Area::Game, SOURCE)? {
            Some(bytes) => bytes,
            None if game.instance.launcher != Launcher::Steam => {
                let users_dir = prefix.join("drive_c/users");
                let mut found: Option<Vec<u8>> = None;
                if let Ok(users) = c.host.list(&users_dir) {
                    for user in users
                        .into_iter()
                        .filter(|e| e.kind == Kind::Directory && e.name != "Public")
                        .take(8)
                    {
                        let candidate = users_dir
                            .join(&user.name)
                            .join("AppData/Local")
                            .join(rel_json);
                        if let Some(b) = c.optional_bytes(&candidate, Area::Game, SOURCE)? {
                            if found.is_some() {
                                return Err(CollectionIssue::Ambiguous);
                            }
                            found = Some(b);
                        }
                    }
                }
                found.ok_or(CollectionIssue::Missing)?
            }
            None => return Err(CollectionIssue::Missing),
        };
        let mut saved = parse(&bytes)?;
        saved.replacement_detected =
            c.host
                .list(&game.installation.join(bin_dir))
                .ok()
                .map(|entries| {
                    entries.iter().any(|e| {
                        let name = e.name.to_string_lossy().to_ascii_lowercase();
                        name.contains("optiscaler")
                            || name.contains("dlss-enabler")
                            || name.contains("dlssg_to_fsr")
                            || name.contains("dlssg-to-fsr")
                            || name.contains("dlssg-transfusion")
                            || name == "dxgi.dll"
                            || name == "version.dll"
                            || name == "winmm.dll"
                    })
                });
        config
            .game_probes
            .insert("cyberpunk".into(), GameProbe::Cyberpunk(saved));
        Ok(())
    })();
    if let Err(issue) = result
        && !c
            .gaps
            .iter()
            .any(|g| g.source == SOURCE && g.issue == issue)
    {
        gap(&mut c.gaps, Area::Game, SOURCE, issue);
    }
}

pub fn saved(report: &AutomaticReport) -> Option<&Settings> {
    let game_matches = if report.integration.launcher == Launcher::Steam {
        report.assessment.advice_context.as_ref()?.steam_app_id == Some(1091500)
    } else {
        super::tools::match_report_game(report).is_some_and(|spec| spec.id == "cyberpunk")
    };
    let valid = game_matches
        && report.runner.execution.as_ref()?.platform == LaunchPlatform::Windows
        && !report.evidence.coverage.iter().any(|g| g.source == SOURCE)
        && report.evidence.observations.iter().any(|o| {
            o.source == SOURCE
                && o.method == Method::Configuration
                && o.kind == gsa_core::model::FactKind::Configured
                && o.sha256.is_some()
        });
    if !valid {
        return None;
    }
    match report.inspection.game_probes.get("cyberpunk") {
        Some(GameProbe::Cyberpunk(settings)) => Some(settings),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(options: Value) -> Vec<u8> {
        serde_json::to_vec(
            &json!({"version":152, "data":[{"group_name":"/graphics/presets","options": options}]}),
        )
        .unwrap()
    }

    #[test]
    fn reads_the_selected_menu_values_and_ignores_idle_multipliers_and_defaults() {
        let mult = json!({"name":"DLSS_MultiFrameGeneration","type":"string_list","is_dynamic":true,
            "value":"UI-Settings-Video-Advanced-DLSS_MultiFrameGeneration_X3","index":1});
        for (raw, mode) in [
            (
                "UI-Settings-Video-Advanced-DLSS_FrameGeneration",
                Mode::Dlss,
            ),
            ("DLSS", Mode::Dlss),
            ("UI-Settings-Video-QualitySetting-Off", Mode::Off),
            (
                "UI-Settings-Video-Advanced-FSR4_FrameGeneration",
                Mode::Fsr4,
            ),
            ("FSR3", Mode::Fsr3),
            (
                "UI-Settings-Video-Advanced-XeSS_FrameGeneration",
                Mode::Xess,
            ),
            ("DLSS_UNSUPPORTED", Mode::Other),
        ] {
            let saved = parse(&file(json!([{"name":"FrameGeneration","type":"string_list","values":["unused",raw],"index":1,"default_index":0}, mult]))).unwrap();
            assert_eq!(saved.mode, mode);
            assert_eq!(
                saved.multiplier,
                (mode == Mode::Dlss).then_some(Multiplier::X3)
            );
        }
    }

    #[test]
    fn inconsistent_dynamic_lists_missing_keys_and_packaged_defaults_supply_no_setting() {
        let item = json!({"name":"FrameGeneration","type":"string_list","value":"DLSS","index":0,"values":["Off"]});
        assert!(matches!(
            parse(&file(json!([item]))),
            Err(CollectionIssue::Ambiguous)
        ));
        assert!(matches!(
            parse(&file(json!([item, item]))),
            Err(CollectionIssue::Ambiguous)
        ));
        for entries in [
            json!([{"name":"FrameGeneration","type":"string_list","index":0,"default_index":0}]),
            json!([{"name":"DLSSFrameGen","type":"bool","value":true}]),
            json!([{"name":"FrameGeneration","type":"bool","value":true}]),
        ] {
            assert!(parse(&file(entries)).is_err());
        }
        assert!(parse(br#"{"groups":[{"name":"/graphics/presets","options":[]}]}"#).is_err());
    }
}
