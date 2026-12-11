//! Literal policy declarations. Never execute daemon rules or scripts.
use super::*;

const SOURCE: &str = "C028 · ananicy-cpp configuration\nhttps://gitlab.com/ananicy-cpp/ananicy-cpp/-/blob/3554447c1ca495478bd00e002078847dfd2205d6/src/main.cpp\nhttps://gitlab.com/ananicy-cpp/ananicy-cpp/-/blob/3554447c1ca495478bd00e002078847dfd2205d6/include/config.hpp\nhttps://gitlab.com/ananicy-cpp/ananicy-cpp/-/blob/3554447c1ca495478bd00e002078847dfd2205d6/README.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AnanicySource {
    Standard,
    DocumentedAlternative,
}
impl AnanicySource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "/etc/ananicy.d/ananicy.conf",
            Self::DocumentedAlternative => "/etc/ananicy.d/ananicy-cpp.conf",
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::Standard => "controllers.ananicy_config",
            Self::DocumentedAlternative => "controllers.ananicy_alternative",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AnanicyConfig {
    pub source: AnanicySource,
    pub apply_nice: Option<bool>,
    pub rule_load: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_load: Option<bool>,
    pub issue: Option<CollectionIssue>,
}

pub(super) fn collect<H: Host>(c: &mut Collector<'_, H>, paths: &Paths) -> Vec<AnanicyConfig> {
    let mut result = Vec::new();
    for source in [
        AnanicySource::Standard,
        AnanicySource::DocumentedAlternative,
    ] {
        let filename = match source {
            AnanicySource::Standard => "ananicy.conf",
            AnanicySource::DocumentedAlternative => "ananicy-cpp.conf",
        };
        let parsed = match c.optional_bytes(
            &paths.etc.join("ananicy.d").join(filename),
            Area::System,
            source.id(),
        ) {
            Ok(None) => continue,
            Ok(Some(bytes)) => parse(&bytes),
            Err(issue) => Err(issue),
        };
        if let Err(issue) = parsed.as_ref()
            && !c.gaps.iter().any(|g| g.source == source.id())
        {
            gap(&mut c.gaps, Area::System, source.id(), *issue);
        }
        let (apply_nice, rule_load, type_load) = parsed.as_ref().copied().unwrap_or_default();
        result.push(AnanicyConfig {
            source,
            apply_nice,
            rule_load,
            type_load,
            issue: parsed.err(),
        });
    }
    result
}

/// Deliberately narrower than the daemon's format. Retain only explicit lowercase
/// booleans; do not guess defaults, trim quotes, or interpret scripts and escapes.
type Gates = (Option<bool>, Option<bool>, Option<bool>);
fn parse(bytes: &[u8]) -> Result<Gates, CollectionIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let mut nice = None;
    let mut rules = None;
    let mut types = None;
    if text.lines().count() > 4096 {
        return Err(CollectionIssue::TooLarge);
    }
    for line in text.split('\n') {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let slot = match key.trim_matches(' ') {
            "apply_nice" => &mut nice,
            "rule_load" => &mut rules,
            "type_load" => &mut types,
            // Near-matches must not silently become an absent/default setting.
            key if matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "apply_nice" | "rule_load" | "type_load"
            ) =>
            {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            _ => continue,
        };
        if slot.is_some() {
            return Err(CollectionIssue::Ambiguous);
        }
        *slot = Some(match value.trim_matches(' ') {
            "true" => true,
            "false" => false,
            _ => return Err(CollectionIssue::UnsupportedFormat),
        });
    }
    Ok((nice, rules, types))
}

pub(super) fn type_load(controllers: &Controllers) -> Option<bool> {
    let mut result = None;
    for config in &controllers.ananicy_configs {
        if config.issue.is_some() {
            return None;
        }
        let value = config.type_load?;
        if result.is_some_and(|prior| prior != value) {
            return None;
        }
        result = Some(value);
    }
    result
}

/// Highest explicit value among the collected layers, not the daemon's active
/// value. Missing working-directory/environment overrides remain a separate limit.
pub(super) fn renice(controllers: &Controllers) -> Option<(u8, ConfigSource)> {
    let configs = &controllers.gamemode_configs;
    if configs
        .iter()
        .any(|c| c.issue.is_some() || c.renice.is_some_and(|n| n > 20))
        || configs
            .iter()
            .map(|c| c.source)
            .collect::<BTreeSet<_>>()
            .len()
            != configs.len()
    {
        return None;
    }
    configs
        .iter()
        .filter_map(|c| c.renice.map(|value| (value, c.source)))
        .max_by_key(|(_, source)| *source)
}

pub(super) fn ananicy_priority(controllers: &Controllers) -> Option<bool> {
    let mut result = None;
    for config in &controllers.ananicy_configs {
        if config.issue.is_some() {
            return None;
        }
        let enabled = match (config.apply_nice, config.rule_load) {
            (Some(false), _) | (_, Some(false)) => false,
            (Some(true), Some(true)) => true,
            _ => return None,
        };
        if result.is_some_and(|prior| prior != enabled) {
            return None;
        }
        result = Some(enabled);
    }
    result
}

pub(super) fn gamemode_facts(controllers: &Controllers) -> Vec<String> {
    controllers
        .gamemode_configs
        .iter()
        .map(|config| {
            format!(
                "{}: {}",
                config.source.label(),
                if config.issue.is_some() || config.renice.is_some_and(|n| n > 20) {
                    "configuration unresolved".into()
                } else {
                    match config.renice {
                        Some(0) => "renice=0 (no niceness change declared)".into(),
                        Some(n) => format!("renice={n} (requests OS niceness -{n})"),
                        None => "no renice declaration".into(),
                    }
                }
            )
        })
        .collect()
}

pub struct SavedSetting {
    pub id: String,
    pub title: &'static str,
    pub option: &'static str,
    pub value: Option<String>,
    pub source: &'static str,
    pub description: &'static str,
    pub note: &'static str,
    pub facts: Vec<String>,
}

pub fn settings(report: &AutomaticReport) -> Vec<SavedSetting> {
    let Some(controllers) = &report.inspection.controllers else {
        return vec![];
    };
    let mut rows = Vec::new();
    if !controllers.gamemode_configs.is_empty() {
        let selected = renice(controllers);
        let mut facts = gamemode_facts(controllers);
        facts.extend([
            "Collected file order: distribution → system → user. Working-directory overrides and the daemon's environment are unverified. A saved value is not proof of activation.".into(),
            "C024 · GameMode configuration\nhttps://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/example/gamemode.ini\nhttps://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md".into(),
        ]);
        rows.push(SavedSetting {
            id: "gamemode-renice".into(), title: "GameMode · CPU priority", option: "renice",
            value: selected.map(|(value, _)| value.to_string()),
            source: selected.map_or("GameMode configuration", |(_, source)| source.label()),
            description: "Raises the game's CPU scheduling priority. GameMode uses a positive number; 0 leaves niceness unchanged.",
            note: "Saved configuration · daemon overrides unverified",
            facts,
        });
    }
    for (index, config) in controllers.ananicy_configs.iter().enumerate() {
        rows.push(SavedSetting {
            id: format!("ananicy-nice-{index}"), title: "ananicy-cpp · CPU priority", option: "apply_nice",
            value: config.issue.is_none().then_some(config.apply_nice).flatten().map(|v| v.to_string()),
            source: config.source.label(),
            description: "Allows ananicy-cpp rules to change process priority. The game's matching rules determine the requested priority.",
            note: if config.issue.is_some() { "Configuration could not be read completely" } else { match config.rule_load {
                Some(true) => "rule_load=true · Saved file; active selection unverified",
                Some(false) => "rule_load=false · Rule loading disabled in this file",
                None => "Rule loading not declared · No default assumed",
            } },
            facts: vec![format!("Read issue: {}", config.issue.map_or_else(|| "none".into(), |issue| gsa_core::reports::code(&issue))),
                "Standard-path candidate only. Upstream startup code uses ananicy.conf, while its README names ananicy-cpp.conf; both are shown separately. ANANICY_CPP_CONF can select another file. GSA does not choose a winner between them or inspect daemon environment variables.".into(),
                format!("type_load={}", config.type_load.map_or_else(|| "not declared".into(), |v| v.to_string())),
                "Per-game rule matches are listed separately when collected. The daemon's selected files, reload state and applied policy are not established by this declaration.".into(), SOURCE.into()],
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_gates_preserve_absence_and_reject_ambiguous_or_unsupported_syntax() {
        assert_eq!(
            parse(b"# comment\napply_nice = false\nrule_load=true\nSECRET=discard\n").unwrap(),
            (Some(false), Some(true), None)
        );
        assert_eq!(parse(b"check_freq=15\n").unwrap(), (None, None, None));
        for bytes in [
            b"apply_nice=1\n".as_slice(),
            b"apply_nice=TRUE\n",
            b"apply_nice=\"false\"\n",
            b"apply_nice=false # comment\n",
            b"apply_nice=true\r\n",
            b"\tapply_nice=false\n",
            b"APPLY_NICE=false\n",
            b"apply_nice=$PRIVATE\n",
            b"rule_load=unknown\n",
        ] {
            assert_eq!(parse(bytes), Err(CollectionIssue::UnsupportedFormat));
        }
        assert_eq!(
            parse(b"apply_nice=true\napply_nice=false\n"),
            Err(CollectionIssue::Ambiguous)
        );
    }

    #[test]
    fn gamemode_layer_order_does_not_depend_on_serialized_vector_order() {
        let mut controllers = Controllers {
            gamemode_configs: vec![
                PolicyDeclaration {
                    source: ConfigSource::User,
                    renice: Some(0),
                    issue: None,
                },
                PolicyDeclaration {
                    source: ConfigSource::Distribution,
                    renice: Some(10),
                    issue: None,
                },
                PolicyDeclaration {
                    source: ConfigSource::System,
                    renice: None,
                    issue: None,
                },
            ],
            ..Default::default()
        };
        assert_eq!(renice(&controllers), Some((0, ConfigSource::User)));
        controllers
            .gamemode_configs
            .push(controllers.gamemode_configs[0].clone());
        assert_eq!(renice(&controllers), None);
        controllers.gamemode_configs.pop();
        controllers.gamemode_configs[0].issue = Some(CollectionIssue::Unreadable);
        assert_eq!(renice(&controllers), None);
        controllers.gamemode_configs[0].issue = None;
        controllers.gamemode_configs[0].renice = Some(255);
        assert_eq!(renice(&controllers), None);
    }

    #[test]
    fn contradictory_ananicy_candidates_and_unspecified_gates_stay_unresolved() {
        let mut controllers = Controllers::default();
        assert_eq!(ananicy_priority(&controllers), None);
        controllers.ananicy_configs.push(AnanicyConfig {
            source: AnanicySource::Standard,
            apply_nice: Some(true),
            rule_load: None,
            type_load: None,
            issue: None,
        });
        assert_eq!(ananicy_priority(&controllers), None);
        controllers.ananicy_configs[0].rule_load = Some(true);
        assert_eq!(ananicy_priority(&controllers), Some(true));
        controllers.ananicy_configs.push(AnanicyConfig {
            source: AnanicySource::DocumentedAlternative,
            apply_nice: Some(false),
            rule_load: Some(true),
            type_load: None,
            issue: None,
        });
        assert_eq!(ananicy_priority(&controllers), None);
        controllers.ananicy_configs[0].apply_nice = Some(false);
        assert_eq!(ananicy_priority(&controllers), Some(false));
        controllers.ananicy_configs[0].issue = Some(CollectionIssue::Changed);
        assert_eq!(ananicy_priority(&controllers), None);
    }

    #[test]
    fn older_controller_captures_keep_their_canonical_shape() {
        let old = r#"{"observed":[],"scan_issue":null,"gamemode_configs":[]}"#;
        let restored: Controllers = serde_json::from_str(old).unwrap();
        assert!(restored.ananicy_configs.is_empty());
        assert_eq!(serde_json::to_string(&restored).unwrap(), old);
        let old = r#"{"source":"standard","apply_nice":true,"rule_load":true,"issue":null}"#;
        let restored: AnanicyConfig = serde_json::from_str(old).unwrap();
        assert_eq!(restored.type_load, None);
        assert_eq!(serde_json::to_string(&restored).unwrap(), old);
    }
}
