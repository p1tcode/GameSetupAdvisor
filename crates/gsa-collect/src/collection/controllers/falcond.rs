//! Narrow literal falcond configuration and installed-file profile matching.
//! Profile names, paths and scripts never leave collection; no profile is executed.
use super::*;
use gsa_core::model::FactKind;
use std::collections::{BTreeMap, BTreeSet};

pub const REVISION: &str = "98f92fb093fecc7cfa9d728fd015b1ef2942ac37";
const SOURCE: &str = "C035 · falcond configuration and profiles\nhttps://github.com/PikaOS-Linux/falcond/tree/98f92fb093fecc7cfa9d728fd015b1ef2942ac37\nReviewed README, config.zig, profiles.zig, matcher.zig and daemon_actions.zig. Upstream warns against combining falcond and GameMode. Saved files do not identify the running implementation or an active game profile.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProfileMode {
    None,
    Handheld,
    Htpc,
}
impl ProfileMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Handheld => "handheld",
            Self::Htpc => "htpc",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProfileSource {
    pub file: u16,
    pub user_override: bool,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProfileMatch {
    pub slot: u16,
    pub selected_executable: bool,
    pub performance_mode: Option<bool>,
    pub sources: Vec<ProfileSource>,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FalcondSetup {
    pub enable_performance_mode: Option<bool>,
    pub profile_mode: Option<ProfileMode>,
    pub config_issue: Option<CollectionIssue>,
    pub matches: Vec<ProfileMatch>,
    /// Generic Proton fallback remains a candidate: its parent/process exclusions need runtime identity.
    pub proton_fallback: Option<bool>,
    pub profiles_issue: Option<CollectionIssue>,
    pub game_scan_issue: Option<CollectionIssue>,
    pub files_read: u16,
}

// Deliberately support single-line assignments only. Unclosed strings, multiline
// arrays and duplicate keys block evaluation; they cannot become another setting.
fn literals(bytes: &[u8]) -> Result<BTreeMap<String, String>, CollectionIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let mut result = BTreeMap::new();
    if text.lines().count() > 512 {
        return Err(CollectionIssue::TooLarge);
    }
    for line in text.lines() {
        let mut quoted = false;
        let mut escaped = false;
        let mut end = line.len();
        for (i, ch) in line.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && quoted {
                escaped = true;
                continue;
            }
            if ch == '"' {
                quoted = !quoted;
            }
            if ch == '#' && !quoted {
                end = i;
                break;
            }
        }
        if quoted || escaped {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        let line = line[..end].trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            || value.is_empty()
        {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if value.starts_with('"') {
            let mut escaped = false;
            let mut closing = None;
            for (i, ch) in value.char_indices().skip(1) {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
                if ch == '"' {
                    closing = Some(i);
                    break;
                }
            }
            if closing != Some(value.len() - 1) {
                return Err(CollectionIssue::UnsupportedFormat);
            }
        } else if value.contains(['"', '\'', '[', ']', '{', '}', '\\', '`']) {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if result.insert(key.into(), value.into()).is_some() {
            return Err(CollectionIssue::Ambiguous);
        }
    }
    Ok(result)
}
fn boolean(values: &BTreeMap<String, String>, key: &str) -> Result<Option<bool>, CollectionIssue> {
    values
        .get(key)
        .map(|s| match s.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(CollectionIssue::UnsupportedFormat),
        })
        .transpose()
}
fn string(value: &str) -> Option<&str> {
    let value = if value.starts_with('"') {
        value.strip_prefix('"')?.strip_suffix('"')?
    } else {
        value
    };
    (!value.is_empty()
        && value.len() <= 128
        && !value.contains(['"', '\\', '/', '\0'])
        && !value.chars().any(char::is_control))
    .then_some(value)
}
#[derive(Clone, Debug)]
struct Profile {
    performance: Option<bool>,
    sources: Vec<ProfileSource>,
}

#[derive(Clone, Debug)]
pub(crate) struct CachedFalcondIndex {
    base: FalcondSetup,
    profiles: BTreeMap<String, Profile>,
}

pub(super) fn collect_host_index(
    c: &mut Collector<'_, impl Host>,
    paths: &Paths,
) -> Option<CachedFalcondIndex> {
    let mut result = FalcondSetup::default();
    let bytes = match c.optional_bytes(
        &paths.etc.join("falcond/config.conf"),
        Area::System,
        "controllers.falcond.config",
    ) {
        Ok(None) => return None,
        Ok(Some(bytes)) => bytes,
        Err(issue) => {
            result.config_issue = Some(issue);
            return Some(CachedFalcondIndex {
                base: result,
                profiles: BTreeMap::new(),
            });
        }
    };
    let parsed = (|| {
        let values = literals(&bytes)?;
        let enabled = boolean(&values, "enable_performance_mode")?;
        let mode = values
            .get("profile_mode")
            .map(|v| match string(v) {
                Some("none") => Ok(ProfileMode::None),
                Some("handheld") => Ok(ProfileMode::Handheld),
                Some("htpc") => Ok(ProfileMode::Htpc),
                _ => Err(CollectionIssue::UnsupportedFormat),
            })
            .transpose()?;
        Ok::<_, CollectionIssue>((enabled, mode))
    })();
    match parsed {
        Ok((enabled, mode)) => {
            result.enable_performance_mode = enabled;
            result.profile_mode = mode;
        }
        Err(issue) => {
            result.config_issue = Some(issue);
            return Some(CachedFalcondIndex {
                base: result,
                profiles: BTreeMap::new(),
            });
        }
    }
    let Some(mode) = result.profile_mode else {
        result.profiles_issue = Some(CollectionIssue::NotCollected);
        return Some(CachedFalcondIndex {
            base: result,
            profiles: BTreeMap::new(),
        });
    };
    let root = paths.share.join("falcond/profiles");
    let selected = if mode == ProfileMode::None {
        root.clone()
    } else {
        root.join(mode.name())
    };
    let mut found = match profiles(c, &selected, false, &mut result) {
        Ok(profiles) => profiles,
        Err(issue) => {
            result.profiles_issue = Some(issue);
            return Some(CachedFalcondIndex {
                base: result,
                profiles: BTreeMap::new(),
            });
        }
    };
    let overrides = match profiles(c, &root.join("user"), true, &mut result) {
        Ok(profiles) => profiles,
        Err(issue) => {
            result.profiles_issue = Some(issue);
            return Some(CachedFalcondIndex {
                base: result,
                profiles: BTreeMap::new(),
            });
        }
    };
    for (name, mut profile) in overrides {
        if let Some(base) = found.get_mut(&name) {
            if profile.performance.is_some() {
                base.performance = profile.performance;
            }
            base.sources.append(&mut profile.sources);
        } else {
            found.insert(name, profile);
        }
    }
    if found.len() > 64 {
        result.profiles_issue = Some(CollectionIssue::SelectionLimit);
        return Some(CachedFalcondIndex {
            base: result,
            profiles: BTreeMap::new(),
        });
    }
    result.proton_fallback = found.remove("proton").and_then(|p| p.performance);
    Some(CachedFalcondIndex {
        base: result,
        profiles: found,
    })
}

pub(super) fn match_from_host_index(
    game: &Game,
    cached: Option<&CachedFalcondIndex>,
    game_tree: &super::super::game_tree::GameTreeIndex,
) -> Option<FalcondSetup> {
    let cached = cached?;
    let mut result = cached.base.clone();
    if cached.profiles.is_empty() {
        return Some(result);
    }
    result.game_scan_issue = game_tree.first_issue;
    let names: BTreeSet<_> = game_tree
        .files
        .iter()
        .filter_map(|p| p.file_name()?.to_str().map(str::to_ascii_lowercase))
        .collect();
    let selected_name = game
        .executable
        .as_ref()
        .filter(|p| game_tree.files.contains(p))
        .and_then(|p| p.file_name()?.to_str())
        .map(str::to_ascii_lowercase);
    for (name, profile) in &cached.profiles {
        if !names.contains(name) {
            continue;
        }
        result.matches.push(ProfileMatch {
            slot: (result.matches.len() + 1) as u16,
            selected_executable: selected_name.as_ref() == Some(name),
            performance_mode: profile.performance,
            sources: profile.sources.clone(),
        });
    }
    Some(result)
}

fn profiles(
    c: &mut Collector<'_, impl Host>,
    root: &Path,
    user: bool,
    result: &mut FalcondSetup,
) -> Result<BTreeMap<String, Profile>, CollectionIssue> {
    let mut entries = match c.host.list(root) {
        Ok(entries) => entries,
        Err(CollectionIssue::Missing) if user => return Ok(BTreeMap::new()),
        Err(issue) => return Err(issue),
    };
    entries.retain(|e| Path::new(&e.name).extension().is_some_and(|e| e == "conf"));
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    if entries.len() > 512 {
        return Err(CollectionIssue::SelectionLimit);
    }
    let mut found = BTreeMap::new();
    for entry in entries {
        if entry.kind != Kind::File {
            return Err(CollectionIssue::UnsafePath);
        }
        let data = c.host.read(&root.join(entry.name), 65_536)?;
        result.files_read += 1;
        let values = literals(&data.bytes)?;
        let name = values
            .get("name")
            .and_then(|s| string(s))
            .ok_or(CollectionIssue::UnsupportedFormat)?
            .to_ascii_lowercase();
        let source = ProfileSource {
            file: result.files_read,
            user_override: user,
            sha256: data.hash.clone(),
        };
        c.observations.push(Observation {
            source: format!("controllers.falcond.profile.{}", result.files_read),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some(data.hash),
        });
        if found
            .insert(
                name,
                Profile {
                    performance: boolean(&values, "performance_mode")?,
                    sources: vec![source],
                },
            )
            .is_some()
        {
            return Err(CollectionIssue::Ambiguous);
        }
    }
    Ok(found)
}

#[allow(dead_code)]
pub(super) fn collect(
    c: &mut Collector<'_, impl Host>,
    paths: &Paths,
    game: &Game,
) -> Option<FalcondSetup> {
    collect_with_index(c, paths, game, None)
}

pub(super) fn collect_with_index(
    c: &mut Collector<'_, impl Host>,
    paths: &Paths,
    game: &Game,
    game_tree: Option<&super::super::game_tree::GameTreeIndex>,
) -> Option<FalcondSetup> {
    let mut result = FalcondSetup::default();
    let bytes = match c.optional_bytes(
        &paths.etc.join("falcond/config.conf"),
        Area::System,
        "controllers.falcond.config",
    ) {
        Ok(None) => return None,
        Ok(Some(bytes)) => bytes,
        Err(issue) => {
            result.config_issue = Some(issue);
            return Some(result);
        }
    };
    let parsed = (|| {
        let values = literals(&bytes)?;
        let enabled = boolean(&values, "enable_performance_mode")?;
        let mode = values
            .get("profile_mode")
            .map(|v| match string(v) {
                Some("none") => Ok(ProfileMode::None),
                Some("handheld") => Ok(ProfileMode::Handheld),
                Some("htpc") => Ok(ProfileMode::Htpc),
                _ => Err(CollectionIssue::UnsupportedFormat),
            })
            .transpose()?;
        Ok::<_, CollectionIssue>((enabled, mode))
    })();
    match parsed {
        Ok((enabled, mode)) => {
            result.enable_performance_mode = enabled;
            result.profile_mode = mode;
        }
        Err(issue) => {
            result.config_issue = Some(issue);
            return Some(result);
        }
    }
    let Some(mode) = result.profile_mode else {
        result.profiles_issue = Some(CollectionIssue::NotCollected);
        return Some(result);
    };
    let root = paths.share.join("falcond/profiles");
    let selected = if mode == ProfileMode::None {
        root.clone()
    } else {
        root.join(mode.name())
    };
    let mut found = match profiles(c, &selected, false, &mut result) {
        Ok(profiles) => profiles,
        Err(issue) => {
            result.profiles_issue = Some(issue);
            return Some(result);
        }
    };
    let overrides = match profiles(c, &root.join("user"), true, &mut result) {
        Ok(profiles) => profiles,
        Err(issue) => {
            result.profiles_issue = Some(issue);
            return Some(result);
        }
    };
    for (name, mut profile) in overrides {
        if let Some(base) = found.get_mut(&name) {
            // Reviewed code merges explicit fields by case-insensitive profile name.
            // The README's filename description is not used to guess precedence.
            if profile.performance.is_some() {
                base.performance = profile.performance;
            }
            base.sources.append(&mut profile.sources);
        } else {
            found.insert(name, profile);
        }
    }
    if found.len() > 64 {
        result.profiles_issue = Some(CollectionIssue::SelectionLimit);
        return Some(result);
    }
    result.proton_fallback = found.remove("proton").and_then(|p| p.performance);
    if found.is_empty() {
        return Some(result);
    }
    let (files, issue) = match game_tree {
        Some(index) => (index.files.clone(), index.first_issue),
        None => super::rules::files(c.host, &game.installation, false),
    };
    result.game_scan_issue = issue;
    let names: BTreeSet<_> = files
        .iter()
        .filter_map(|p| p.file_name()?.to_str().map(str::to_ascii_lowercase))
        .collect();
    let selected_name = game
        .executable
        .as_ref()
        .filter(|p| files.contains(p))
        .and_then(|p| p.file_name()?.to_str())
        .map(str::to_ascii_lowercase);
    for (name, profile) in found {
        if !names.contains(&name) {
            continue;
        }
        result.matches.push(ProfileMatch {
            slot: (result.matches.len() + 1) as u16,
            selected_executable: selected_name.as_ref() == Some(&name),
            performance_mode: profile.performance,
            sources: profile.sources,
        });
    }
    Some(result)
}

pub fn overlap(report: &AutomaticReport) -> Option<&FalcondSetup> {
    let controllers = report.inspection.controllers.as_ref()?;
    let config = controllers.falcond.as_ref()?;
    let seen = controllers.observed.contains(&Controller::Falcond)
        || controllers.name_only.contains(&Controller::Falcond);
    (seen
        && config.enable_performance_mode == Some(true)
        && config.profile_mode.is_some()
        && config.config_issue.is_none()
        && config.profiles_issue.is_none()
        && config.game_scan_issue.is_none()
        && !config.matches.is_empty()
        && config
            .matches
            .iter()
            .all(|m| m.performance_mode == Some(true)))
    .then_some(config)
}
pub fn facts(report: &AutomaticReport) -> Vec<String> {
    let Some(config) = report
        .inspection
        .controllers
        .as_ref()
        .and_then(|c| c.falcond.as_ref())
    else {
        return vec![];
    };
    let mut facts = vec![format!(
        "falcond: enable_performance_mode={} · profile_mode={}. {} profile files read.",
        config
            .enable_performance_mode
            .map_or("not declared", |v| if v { "true" } else { "false" }),
        config
            .profile_mode
            .map_or("not declared", ProfileMode::name),
        config.files_read
    )];
    for m in &config.matches {
        facts.push(format!("Matching installed-file profile {}: performance_mode={} · launcher-selected executable: {}. A filename match does not establish the runtime process name or activation.",m.slot,m.performance_mode.map_or("not declared",|v| if v {"true"} else {"false"}),m.selected_executable));
        for source in &m.sources {
            facts.push(format!(
                "Profile file {} · {} · SHA-256 {}",
                source.file,
                if source.user_override {
                    "User override"
                } else {
                    "System profile"
                },
                source.sha256
            ));
        }
    }
    for (label, issue) in [
        ("Config", config.config_issue),
        ("Profiles", config.profiles_issue),
        ("Installed files", config.game_scan_issue),
    ] {
        if let Some(issue) = issue {
            facts.push(format!("{label}: {}", gsa_core::reports::code(&issue)));
        }
    }
    if let Some(value) = config.proton_fallback {
        facts.push(format!("Generic Proton fallback: performance_mode={value}. Its runtime parent-chain test and system-process exclusions are not established, so it does not enable overlap advice."));
    }
    facts.push("Standard build paths only. The selected mode controls the system profile directory; explicit user fields override matching profile names. Unspecified values remain unknown because the README and implementation differ on defaults. Scripts and private names are discarded. Installed daemon version, reload state, matching process use, permissions and successful profile activation remain conditions.".into());
    facts.push(SOURCE.into());
    facts
}
pub fn settings(report: &AutomaticReport) -> Vec<SavedSetting> {
    let Some(config) = report
        .inspection
        .controllers
        .as_ref()
        .and_then(|c| c.falcond.as_ref())
    else {
        return vec![];
    };
    let mut rows = vec![SavedSetting {
        id: "falcond-enable-performance".into(),
        title: "falcond · Power profile",
        option: "enable_performance_mode",
        value: config
            .config_issue
            .is_none()
            .then_some(config.enable_performance_mode)
            .flatten()
            .map(|v| v.to_string()),
        source: "falcond global config",
        description: "Allows falcond to request a power profile for matching games. The matching profile must also request performance mode.",
        note: "Saved configuration · profile activation unverified",
        facts: facts(report),
    }];
    for m in &config.matches {
        rows.push(SavedSetting {
            id: format!("falcond-performance-{}", m.slot),
            title: "falcond · Matching game profile",
            option: "performance_mode",
            value: m.performance_mode.map(|v| v.to_string()),
            source: "falcond installed-file profile match",
            description: "Requests the performance power profile when falcond activates this profile. A matching installed filename is a configuration clue.",
            note: if config.enable_performance_mode == Some(false) {
                "Global enable_performance_mode=false blocks power-profile requests"
            } else {
                "Saved profile · game process use unverified"
            },
            facts: facts(report),
        });
    }
    rows
}
