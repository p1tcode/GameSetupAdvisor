//! Static rule matching, not daemon emulation. Names and paths remain private.
use super::*;
use gsa_core::model::FactKind;
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
};

const MAX_FILES: usize = 512;
const MAX_BYTES: usize = 4 * 1024 * 1024;
const SOURCE: &str = "C032 · ananicy-cpp rule names and type inheritance\nhttps://gitlab.com/ananicy-cpp/ananicy-cpp/-/blob/3554447c1ca495478bd00e002078847dfd2205d6/README.md\nhttps://gitlab.com/ananicy-cpp/ananicy-cpp/-/blob/3554447c1ca495478bd00e002078847dfd2205d6/src/rules.cpp";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RuleScheduler {
    Normal,
    Batch,
    Idle,
    Fifo,
    Rr,
}
impl RuleScheduler {
    fn parse(value: &Value) -> Result<Self, CollectionIssue> {
        match value.as_str() {
            Some("normal") => Ok(Self::Normal),
            Some("batch") => Ok(Self::Batch),
            Some("idle") => Ok(Self::Idle),
            Some("fifo") => Ok(Self::Fifo),
            Some("rr") => Ok(Self::Rr),
            _ => Err(CollectionIssue::UnsupportedFormat),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Batch => "batch",
            Self::Idle => "idle",
            Self::Fifo => "fifo",
            Self::Rr => "rr",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleSource {
    pub file: u16,
    pub line: u32,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleMatch {
    /// One-based, capture-local match number. Never an executable name or PID.
    pub slot: u16,
    pub selected_executable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u32>,
    pub nice: Option<i8>,
    pub scheduler: Option<RuleScheduler>,
    pub inherited_nice: bool,
    pub rule: RuleSource,
    pub type_rule: Option<RuleSource>,
    pub issue: Option<CollectionIssue>,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GameRules {
    pub matches: Vec<RuleMatch>,
    pub files_read: u16,
    pub rules_issue: Option<CollectionIssue>,
    pub game_scan_issue: Option<CollectionIssue>,
}

/// A bounded inventory; directory and symlink failures cannot become "no match".
pub(super) fn files(
    host: &impl Host,
    root: &Path,
    rule_tree: bool,
) -> (Vec<PathBuf>, Option<CollectionIssue>) {
    let mut pending = VecDeque::from([(root.to_owned(), 0)]);
    let mut result = Vec::new();
    let (mut directories, mut entries_seen) = (0, 0);
    let mut issue = None;
    while let Some((directory, depth)) = pending.pop_front() {
        directories += 1;
        if directories > 256 {
            return (result, Some(CollectionIssue::SelectionLimit));
        }
        let entries = match host.list(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                issue = Some(error);
                if matches!(error, CollectionIssue::Cancelled | CollectionIssue::Limit) {
                    break;
                }
                continue;
            }
        };
        for entry in entries {
            entries_seen += 1;
            if entries_seen > 8192 {
                return (result, Some(CollectionIssue::SelectionLimit));
            }
            let path = directory.join(entry.name);
            match entry.kind {
                Kind::Directory if depth < 6 => pending.push_back((path, depth + 1)),
                Kind::Directory => issue = Some(CollectionIssue::SelectionLimit),
                Kind::Symlink => issue = Some(CollectionIssue::UnsafePath),
                Kind::File
                    if !rule_tree
                        || matches!(
                            path.extension().and_then(|v| v.to_str()),
                            Some("rules" | "types" | "cgroups")
                        ) =>
                {
                    result.push(path);
                    if rule_tree && result.len() > MAX_FILES {
                        return (result, Some(CollectionIssue::SelectionLimit));
                    }
                }
                _ => {}
            }
        }
    }
    result.sort();
    (result, issue)
}

#[derive(Clone, Debug)]
struct SavedRule {
    value: Value,
    source: RuleSource,
    steam_app_id: Option<u32>,
}

// An annotation is an association clue, not daemon syntax. Keep it only for a
// contiguous rule block headed by exactly one public Steam store URL.
fn annotated_app(line: &str) -> Option<u32> {
    let mut links = line
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("https://store.steampowered.com/app/"));
    let link = links.next()?;
    if links.next().is_some() {
        return None;
    }
    let (id, _) = link.split_once('/')?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    id.parse::<u32>().ok().filter(|id| *id > 0)
}

pub(super) fn associated(report: &AutomaticReport, rule: &RuleMatch) -> bool {
    rule.selected_executable
        || (report.integration.launcher == Launcher::Steam
            && rule.steam_app_id.is_some()
            && rule.steam_app_id
                == report
                    .assessment
                    .advice_context
                    .as_ref()
                    .and_then(|c| c.steam_app_id))
}

fn object(line: &str) -> Result<Option<Value>, CollectionIssue> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    if line.len() > 16_384 {
        return Err(CollectionIssue::TooLarge);
    }
    // The reviewed reader discards suffix text after the last closing brace.
    // Retain only the JSON object, never the discarded text. Arbitrary prefixes,
    // interpolation, includes and daemon regexes remain outside this reader.
    let end = line.rfind('}').ok_or(CollectionIssue::UnsupportedFormat)?;
    if !line.starts_with('{') {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let value = super::super::formats::json(&line.as_bytes()[..=end])?;
    if !value.is_object() {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    Ok(Some(value))
}

fn scalar_nice(value: &Value) -> Result<i8, CollectionIssue> {
    value
        .as_i64()
        .filter(|n| (-20..=19).contains(n))
        .map(|n| n as i8)
        .ok_or(CollectionIssue::UnsupportedFormat)
}

fn resolve(
    slot: u16,
    selected: bool,
    rule: &SavedRule,
    types: &BTreeMap<String, Vec<SavedRule>>,
    type_load: Option<bool>,
) -> RuleMatch {
    let mut result = RuleMatch {
        slot,
        selected_executable: selected,
        steam_app_id: rule.steam_app_id,
        nice: None,
        scheduler: None,
        inherited_nice: false,
        rule: rule.source.clone(),
        type_rule: None,
        issue: None,
    };
    let resolved = (|| {
        let kind = rule
            .value
            .get("type")
            .map(|v| v.as_str().ok_or(CollectionIssue::UnsupportedFormat))
            .transpose()?;
        let inherited = if let Some(kind) = kind.filter(|_| type_load != Some(false)) {
            let records = types.get(kind).ok_or(CollectionIssue::NotCollected)?;
            if records.len() != 1 {
                return Err(CollectionIssue::Ambiguous);
            }
            result.type_rule = Some(records[0].source.clone());
            Some(&records[0].value)
        } else {
            None
        };
        let field = |key| {
            if let Some(value) = rule.value.get(key) {
                return Ok(Some(value));
            }
            if inherited.is_some() && type_load.is_none() {
                return Err(CollectionIssue::NotCollected);
            }
            Ok(inherited.and_then(|v| v.get(key)))
        };
        result.nice = field("nice")?.map(scalar_nice).transpose()?;
        result.scheduler = field("sched")?.map(RuleScheduler::parse).transpose()?;
        result.inherited_nice = !rule
            .value
            .as_object()
            .is_some_and(|obj| obj.contains_key("nice"))
            && result.nice.is_some();
        Ok(())
    })();
    result.issue = resolved.err();
    result
}

#[allow(dead_code)]
pub(super) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    controllers: &Controllers,
) -> Option<GameRules> {
    collect_with_index(c, paths, game, controllers, None)
}

#[derive(Clone, Debug)]
pub(crate) struct CachedAnanicyIndex {
    programs: BTreeMap<String, Vec<SavedRule>>,
    types: BTreeMap<String, Vec<SavedRule>>,
    files_read: u16,
    rules_issue: Option<CollectionIssue>,
    present: bool,
}

/// Read and index `/etc/ananicy.d` once per host snapshot so batch scans match in memory.
pub(super) fn collect_host_index<H: Host>(
    host: &H,
    paths: &Paths,
    controllers: &Controllers,
) -> CachedAnanicyIndex {
    let root = paths.etc.join("ananicy.d");
    let (rule_files, mut rules_issue) = files(host, &root, true);
    if rule_files.is_empty()
        && rules_issue == Some(CollectionIssue::Missing)
        && controllers.ananicy_configs.is_empty()
    {
        return CachedAnanicyIndex {
            programs: BTreeMap::new(),
            types: BTreeMap::new(),
            files_read: 0,
            rules_issue,
            present: false,
        };
    }
    let mut programs = BTreeMap::<String, Vec<SavedRule>>::new();
    let mut types = BTreeMap::<String, Vec<SavedRule>>::new();
    let (mut files_read, mut bytes_read, mut lines_read) = (0u16, 0usize, 0usize);
    for (index, path) in rule_files.iter().take(MAX_FILES).enumerate() {
        let data = match host.read(path, 512 * 1024) {
            Ok(data) => data,
            Err(error) => {
                rules_issue = Some(error);
                if matches!(error, CollectionIssue::Limit | CollectionIssue::Cancelled) {
                    break;
                }
                continue;
            }
        };
        files_read += 1;
        bytes_read += data.bytes.len();
        if bytes_read > MAX_BYTES {
            rules_issue = Some(CollectionIssue::TooLarge);
            break;
        }
        let Ok(text) = std::str::from_utf8(&data.bytes) else {
            rules_issue = Some(CollectionIssue::UnsupportedFormat);
            continue;
        };
        let mut annotation = None;
        for (line, content) in text.lines().enumerate() {
            lines_read += 1;
            if lines_read > 65_536 {
                rules_issue = Some(CollectionIssue::Limit);
                break;
            }
            if content.trim().is_empty() {
                annotation = None;
            }
            if content.trim().starts_with('#') {
                annotation = annotated_app(content);
            }
            let value = match object(content) {
                Ok(Some(value)) => value,
                Ok(None) => continue,
                Err(error) => {
                    rules_issue = Some(error);
                    continue;
                }
            };
            let ext = path.extension().and_then(|v| v.to_str());
            let source = RuleSource {
                file: index as u16 + 1,
                line: line as u32 + 1,
                sha256: data.hash.clone(),
            };
            if let Some(name) = value.get("name") {
                let Some(name) = name.as_str().filter(|_| ext == Some("rules")) else {
                    rules_issue = Some(CollectionIssue::UnsupportedFormat);
                    continue;
                };
                let records = programs.entry(name.into()).or_default();
                if records.len() < 2 {
                    records.push(SavedRule {
                        value,
                        source,
                        steam_app_id: annotation,
                    });
                }
            } else if let Some(kind) = value.get("type") {
                let Some(kind) = kind.as_str().filter(|_| ext == Some("types")) else {
                    rules_issue = Some(CollectionIssue::UnsupportedFormat);
                    continue;
                };
                if types.len() >= 2048 {
                    rules_issue = Some(CollectionIssue::Limit);
                    break;
                }
                let records = types.entry(kind.into()).or_default();
                if records.len() < 2 {
                    records.push(SavedRule {
                        value,
                        source,
                        steam_app_id: None,
                    });
                }
            } else if ext != Some("cgroups") || !value.get("cgroup").is_some_and(Value::is_string) {
                rules_issue = Some(CollectionIssue::UnsupportedFormat);
            }
        }
        if lines_read > 65_536 {
            break;
        }
    }
    CachedAnanicyIndex {
        programs,
        types,
        files_read,
        rules_issue,
        present: true,
    }
}

pub(super) fn match_from_host_index<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    controllers: &Controllers,
    cached: &CachedAnanicyIndex,
    game_tree: &super::super::game_tree::GameTreeIndex,
) -> Option<GameRules> {
    if !cached.present {
        return None;
    }
    let mut result = GameRules {
        files_read: cached.files_read,
        rules_issue: cached.rules_issue,
        game_scan_issue: game_tree.first_issue,
        ..Default::default()
    };
    let app_id = (game.instance.launcher == Launcher::Steam)
        .then(|| game.local_id.parse::<u32>().ok())
        .flatten();
    let mut names = BTreeMap::<String, bool>::new();
    for path in &game_tree.files {
        if let Some(name) = path.file_name().and_then(|v| v.to_str()) {
            let selected = game.executable.as_deref() == Some(path.as_path());
            *names.entry(name.to_owned()).or_default() |= selected;
        }
    }
    let mut matched_programs = 0usize;
    for (name, selected) in &names {
        let Some(records) = cached.programs.get(name) else {
            continue;
        };
        if matched_programs >= 64 {
            result.rules_issue = Some(CollectionIssue::Limit);
            break;
        }
        matched_programs += 1;
        let mut first = records[0].clone();
        first.steam_app_id = first.steam_app_id.filter(|id| Some(*id) == app_id);
        let mut matched = resolve(
            result.matches.len() as u16 + 1,
            *selected,
            &first,
            &cached.types,
            config::type_load(controllers),
        );
        if records.len() != 1 {
            matched.issue = Some(CollectionIssue::Ambiguous);
        }
        for source in std::iter::once(&matched.rule).chain(matched.type_rule.iter()) {
            let id = format!("controllers.ananicy_rules.file_{}", source.file);
            if !c.observations.iter().any(|o| o.source == id) {
                c.observations.push(Observation {
                    source: id,
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some(source.sha256.clone()),
                });
            }
        }
        result.matches.push(matched);
    }
    for (id, issue) in [
        ("controllers.ananicy_rules", result.rules_issue),
        ("controllers.ananicy_game_files", result.game_scan_issue),
    ] {
        if let Some(issue) = issue {
            gap(&mut c.gaps, Area::System, id, issue);
        }
    }
    Some(result)
}

pub(super) fn collect_with_index<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    controllers: &Controllers,
    game_tree: Option<&super::super::game_tree::GameTreeIndex>,
) -> Option<GameRules> {
    let root = paths.etc.join("ananicy.d");
    let (rule_files, rules_issue) = files(c.host, &root, true);
    if rule_files.is_empty()
        && rules_issue == Some(CollectionIssue::Missing)
        && controllers.ananicy_configs.is_empty()
    {
        return None;
    }
    let mut result = GameRules {
        rules_issue,
        ..Default::default()
    };
    let app_id = (game.instance.launcher == Launcher::Steam)
        .then(|| game.local_id.parse::<u32>().ok())
        .flatten();
    let (game_files, game_scan_issue) = match game_tree {
        Some(index) => (index.files.clone(), index.first_issue),
        None => files(c.host, &game.installation, false),
    };
    result.game_scan_issue = game_scan_issue;
    let mut names = BTreeMap::<String, bool>::new();
    for path in game_files {
        if let Some(name) = path.file_name().and_then(|v| v.to_str()) {
            let selected = game.executable.as_deref() == Some(path.as_path());
            *names.entry(name.to_owned()).or_default() |= selected;
        }
    }
    let mut programs = BTreeMap::<String, Vec<SavedRule>>::new();
    let mut types = BTreeMap::<String, Vec<SavedRule>>::new();
    let (mut bytes_read, mut lines_read) = (0, 0);
    for (index, path) in rule_files.iter().take(MAX_FILES).enumerate() {
        let data = match c.host.read(path, 512 * 1024) {
            Ok(data) => data,
            Err(error) => {
                result.rules_issue = Some(error);
                if matches!(error, CollectionIssue::Limit | CollectionIssue::Cancelled) {
                    break;
                }
                continue;
            }
        };
        result.files_read += 1;
        bytes_read += data.bytes.len();
        if bytes_read > MAX_BYTES {
            result.rules_issue = Some(CollectionIssue::TooLarge);
            break;
        }
        let Ok(text) = std::str::from_utf8(&data.bytes) else {
            result.rules_issue = Some(CollectionIssue::UnsupportedFormat);
            continue;
        };
        let mut annotation = None;
        for (line, content) in text.lines().enumerate() {
            lines_read += 1;
            if lines_read > 65_536 {
                result.rules_issue = Some(CollectionIssue::Limit);
                break;
            }
            if content.trim().is_empty() {
                annotation = None;
            }
            if content.trim().starts_with('#') {
                annotation = annotated_app(content).filter(|id| Some(*id) == app_id);
            }
            let value = match object(content) {
                Ok(Some(value)) => value,
                Ok(None) => continue,
                Err(error) => {
                    result.rules_issue = Some(error);
                    continue;
                }
            };
            let ext = path.extension().and_then(|v| v.to_str());
            let source = RuleSource {
                file: index as u16 + 1,
                line: line as u32 + 1,
                sha256: data.hash.clone(),
            };
            if let Some(name) = value.get("name") {
                // Unusual cross-file-kind declarations have load-gate semantics
                // outside this reader. Do not guess which definition wins.
                let Some(name) = name.as_str().filter(|_| ext == Some("rules")) else {
                    result.rules_issue = Some(CollectionIssue::UnsupportedFormat);
                    continue;
                };
                if names.contains_key(name) {
                    if programs.len() >= 64 {
                        result.rules_issue = Some(CollectionIssue::Limit);
                        break;
                    }
                    let records = programs.entry(name.into()).or_default();
                    if records.len() >= 2 {
                        continue;
                    }
                    records.push(SavedRule {
                        value,
                        source,
                        steam_app_id: annotation,
                    });
                }
            } else if let Some(kind) = value.get("type") {
                let Some(kind) = kind.as_str().filter(|_| ext == Some("types")) else {
                    result.rules_issue = Some(CollectionIssue::UnsupportedFormat);
                    continue;
                };
                if types.len() >= 2048 {
                    result.rules_issue = Some(CollectionIssue::Limit);
                    break;
                }
                let records = types.entry(kind.into()).or_default();
                if records.len() < 2 {
                    records.push(SavedRule {
                        value,
                        source,
                        steam_app_id: None,
                    });
                }
            } else if ext != Some("cgroups") || !value.get("cgroup").is_some_and(Value::is_string) {
                result.rules_issue = Some(CollectionIssue::UnsupportedFormat);
            }
        }
        if lines_read > 65_536 {
            break;
        }
    }
    for (name, records) in programs {
        let mut matched = resolve(
            result.matches.len() as u16 + 1,
            names[&name],
            &records[0],
            &types,
            config::type_load(controllers),
        );
        if records.len() != 1 {
            matched.issue = Some(CollectionIssue::Ambiguous);
        }
        for source in std::iter::once(&matched.rule).chain(matched.type_rule.iter()) {
            let id = format!("controllers.ananicy_rules.file_{}", source.file);
            if !c.observations.iter().any(|o| o.source == id) {
                c.observations.push(Observation {
                    source: id,
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some(source.sha256.clone()),
                });
            }
        }
        result.matches.push(matched);
    }
    for (id, issue) in [
        ("controllers.ananicy_rules", result.rules_issue),
        ("controllers.ananicy_game_files", result.game_scan_issue),
    ] {
        if let Some(issue) = issue {
            gap(&mut c.gaps, Area::System, id, issue);
        }
    }
    Some(result)
}

pub fn rule_settings(report: &AutomaticReport) -> Vec<SavedSetting> {
    let Some(controllers) = &report.inspection.controllers else {
        return vec![];
    };
    let Some(rules) = &controllers.game_rules else {
        return vec![];
    };
    rules.matches.iter().filter(|rule| associated(report, rule)).take(64).map(|rule| {
        let value = rule.issue.is_none().then_some(rule.nice).flatten().filter(|n| (-20..=19).contains(n));
        let mut facts = vec![
            format!("Game-file match {}: {}.", rule.slot, if rule.selected_executable { "launcher-selected executable" } else { "an installed filename; process selection not established" }),
            format!("Steam App ID annotation: {}. An annotation is a rule author's association clue, not proof of runtime process selection.", rule.steam_app_id.map_or_else(|| "none".into(), |v| v.to_string())),
            "The match uses the exact, case-sensitive rule name and an installed filename. Runtime process names can differ. No game process was started or measured; private names and paths are omitted.".into(),
            format!("Requested niceness: {}. Scheduler declaration: {}. Niceness source: {}.", value.map_or_else(|| "unresolved".into(), |v| v.to_string()), rule.scheduler.map_or("not declared", RuleScheduler::label), if rule.inherited_nice { "inherited type" } else { "program rule" }),
            format!("Rule read issue: {}. Ruleset scan: {}. Game-file scan: {}.", rule.issue.map_or_else(|| "none".into(), |i| gsa_core::reports::code(&i)), rules.rules_issue.map_or_else(|| "complete".into(), |i| gsa_core::reports::code(&i)), rules.game_scan_issue.map_or_else(|| "complete".into(), |i| gsa_core::reports::code(&i))),
            "Saved rules under /etc/ananicy.d only. ANANICY_CPP_CONFDIR may select other rules; daemon reload state and policy application are unverified. Duplicate names/types have no assumed filesystem order. Regex-only matches are outside this check.".into(),
        ];
        for (label, source) in [("Program", Some(&rule.rule)), ("Type", rule.type_rule.as_ref())] {
            if let Some(source) = source { facts.push(format!("{label} rule: file {}, line {}, SHA-256 {}", source.file, source.line, if source.sha256.len() == 64 && source.sha256.bytes().all(|b| b.is_ascii_hexdigit()) { &source.sha256 } else { "unavailable" })); }
        }
        facts.push(SOURCE.into());
        SavedSetting {
            id: format!("ananicy-game-rule-{}", rule.slot), title: "ananicy-cpp · This game's priority", option: "nice", value: value.map(|v| v.to_string()),
            source: "ananicy-cpp · /etc/ananicy.d",
            description: "Saved CPU priority for a file in this game's installation. Lower nice values give a process higher priority for CPU time.",
            note: if rule.issue.is_some() { "Rule or type could not be resolved" } else if config::ananicy_priority(controllers) == Some(false) { "Niceness or rule loading disabled in the collected configuration" } else if matches!(rule.scheduler, Some(RuleScheduler::Fifo | RuleScheduler::Rr)) { "Realtime scheduler · nice does not control its priority" } else if rules.rules_issue.is_some() || rules.game_scan_issue.is_some() { "Saved rule · other rules or game files could not be checked" } else if rule.inherited_nice { "Inherited from a saved type · process use unverified" } else { "Saved rule · process use unverified" },
            facts,
        }
    }).collect()
}
