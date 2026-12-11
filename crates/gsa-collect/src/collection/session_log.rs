//! Explicit, bounded imports. Log statements describe a past session, never current facts.
use super::{adapters::Collector, io::Host, *};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

const MAX_LINE: usize = 64 * 1024;

mod runtime;
pub use runtime::{
    CallResults, GraphicsModule, LogRuntime, ModuleKind, ModuleLoad, SoftwarePacer, Swapchain,
    Vkd3dDiagnostics,
};

/// Import failures describe collection, never the health of the game's setup.
pub fn import_problem(issue: CollectionIssue) -> (&'static str, &'static str) {
    match issue {
        CollectionIssue::GameMismatch => (
            "Log belongs to a different game",
            "Select this game's Proton log",
        ),
        CollectionIssue::UnexpectedLogHeader => (
            "Unexpected or repeated log header",
            "Select the original log for one session",
        ),
        CollectionIssue::Missing => ("Log file not found", "Select the log again"),
        CollectionIssue::Unreadable => ("Log file could not be read", "Check file read access"),
        CollectionIssue::UnsafePath => (
            "Path or file type unsupported",
            "Select a regular local file without symlinks",
        ),
        CollectionIssue::Changed => (
            "Log changed during import",
            "Exit the game, then import again",
        ),
        CollectionIssue::TooLarge => (
            "Log exceeds a parser limit",
            "Check for an unusually long log line",
        ),
        CollectionIssue::Limit => (
            "Import limit reached",
            "Check import duration and log contents",
        ),
        CollectionIssue::UnsupportedFormat => {
            ("Log format not supported", "Select a complete Proton log")
        }
        CollectionIssue::Cancelled => ("Import interrupted", "Exit the game, then import again"),
        CollectionIssue::Ambiguous => (
            "Game identity or session is ambiguous",
            "Select one Proton log for this game",
        ),
        _ => ("Log could not be imported", "Review the import evidence"),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SessionLog {
    pub app_id: u32,
    pub sha256: String,
    pub bytes: u64,
    /// File modification time is provenance, not a verified session start or end.
    pub modified_unix_ms: Option<u64>,
    pub components: Vec<Component>,
    pub waitable: Option<Waitable>,
    pub reflex: Reflex,
    /// Absent in older imports; reimport to collect the additional runtime statements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<LogRuntime>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Proton,
    Dxvk,
    DxvkNvapi,
    Vkd3dProton,
}
impl ComponentKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Proton => "Proton",
            Self::Dxvk => "DXVK",
            Self::DxvkNvapi => "DXVK-NVAPI",
            Self::Vkd3dProton => "VKD3D build",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub component: ComponentKind,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Waitable {
    pub samples: u32,
    pub minimum_tenths_percent: u16,
    pub maximum_tenths_percent: u16,
    pub largest_reported_frame_count: u64,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Reflex {
    pub enabled_call_seen: bool,
    pub disabled_call_seen: bool,
    pub unavailable_call_seen: bool,
    pub sleep_call_seen: bool,
}

impl SessionLog {
    pub fn valid(&self) -> bool {
        self.app_id > 0
            && self.bytes > 0
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            && self.components.len() <= 16
            && self.components.iter().all(|c| match c.component {
                ComponentKind::Proton => runner_label(&c.label),
                ComponentKind::DxvkNvapi => nvapi_label(&c.label),
                ComponentKind::Vkd3dProton => build_label(&c.label),
                ComponentKind::Dxvk => dxvk_label(&c.label),
            })
            && self.runtime.as_ref().is_none_or(LogRuntime::valid)
            && self.waitable.as_ref().is_none_or(|w| {
                w.samples > 0
                    && u64::from(w.samples) <= self.bytes
                    && w.minimum_tenths_percent <= w.maximum_tenths_percent
                    && w.maximum_tenths_percent <= 1000
                    && w.largest_reported_frame_count > 0
            })
    }
}

/// Only the explicit local file is opened. Its name and all unrecognized content are discarded.
#[doc(hidden)]
pub fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, path: &Path) -> Option<SessionLog> {
    let result = (|| {
        if game.instance.launcher != Launcher::Steam {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        let expected = game
            .local_id
            .parse::<u32>()
            .map_err(|_| CollectionIssue::UnsupportedFormat)?;
        let mut parser = Parser::new();
        let data = c.host.stream(path, &mut |chunk| parser.feed(chunk))?;
        parser.finish(expected, data)
    })();
    match result {
        Ok(log) => Some(log),
        Err(issue) => {
            gap(&mut c.gaps, Area::Game, "session_log.import", issue);
            None
        }
    }
}

fn version(token: &str) -> bool {
    let token = token.strip_prefix('v').unwrap_or(token);
    token.len() <= 64
        && token.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && token.split(['-', '+', '_']).all(|part| {
            !part.is_empty()
                && (part
                    .split('.')
                    .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
                    || part.bytes().all(|c| c.is_ascii_hexdigit())
                    || matches!(part, "git" | "dirty" | "slr" | "experimental"))
        })
}

fn runner_label(token: &str) -> bool {
    ["proton-", "cachyos-", "GE-Proton", "experimental-"]
        .iter()
        .any(|p| token.strip_prefix(p).is_some_and(version))
}

fn nvapi_label(token: &str) -> bool {
    // DXVK_NVAPI_VERSION is a build-supplied string, including runner labels.
    // Keep the '+' provenance marker, without interpreting it as a release version.
    let label = token.strip_suffix('+').unwrap_or(token);
    version(label) || runner_label(label) || graphics::described_revision(token).is_some()
}

fn dxvk_label(token: &str) -> bool {
    version(token) || graphics::described_revision(token).is_some()
}

fn enabled_interval(body: &str) -> Option<u32> {
    let value = body
        .strip_prefix("<-NvAPI_D3D_SetSleepMode (Enabled/")?
        .strip_suffix("us): OK")?;
    (!value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn build_label(label: &str) -> bool {
    let clean = label.strip_suffix('+').unwrap_or(label);
    clean.len() == 15
        && clean
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

// Match logger fields, not arbitrary quoted messages, paths or environment values.
fn message<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let (prefix, body) = line.split_once(marker)?;
    if !prefix.is_empty() {
        let fields: Vec<_> = prefix.strip_suffix(':')?.split(':').collect();
        if fields.is_empty()
            || fields.len() > 3
            || fields.iter().any(|f| {
                f.is_empty()
                    || f.len() > 24
                    || !f.bytes().all(|c| c.is_ascii_hexdigit() || c == b'.')
            })
        {
            return None;
        }
    }
    Some(body.trim())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Header,
    AfterHeader,
    Environment,
    Body,
}

// Only an unfinished line and allowlisted aggregates survive each chunk.
struct Parser {
    partial: Vec<u8>,
    first_line: bool,
    header_lines: usize,
    section: Section,
    app: Option<u32>,
    proton_seen: bool,
    components: BTreeSet<Component>,
    waitable: Option<Waitable>,
    reflex: Reflex,
    runtime: LogRuntime,
}
impl Parser {
    fn new() -> Self {
        Self {
            partial: Vec::new(),
            first_line: true,
            header_lines: 0,
            section: Section::Header,
            app: None,
            proton_seen: false,
            components: BTreeSet::new(),
            waitable: None,
            reflex: Reflex::default(),
            runtime: LogRuntime::default(),
        }
    }
    fn feed(&mut self, mut chunk: &[u8]) -> Result<(), CollectionIssue> {
        while let Some(end) = chunk.iter().position(|&b| b == b'\n') {
            let line = &chunk[..end];
            if self.partial.is_empty() {
                self.line(line)?;
            } else {
                self.append(line)?;
                let mut complete = std::mem::take(&mut self.partial);
                self.line(&complete)?;
                complete.clear();
                self.partial = complete;
            }
            chunk = &chunk[end + 1..];
        }
        self.append(chunk)
    }
    fn append(&mut self, bytes: &[u8]) -> Result<(), CollectionIssue> {
        // One extra byte permits CRLF at the line-length boundary.
        if self.partial.len() + bytes.len() > MAX_LINE + 1 {
            return Err(CollectionIssue::TooLarge);
        }
        self.partial.extend_from_slice(bytes);
        Ok(())
    }
    fn line(&mut self, bytes: &[u8]) -> Result<(), CollectionIssue> {
        let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        if bytes.len() > MAX_LINE {
            return Err(CollectionIssue::TooLarge);
        }
        let line = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
        if line.contains('\0') {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if self.first_line {
            self.first_line = false;
            return if line == "======================" {
                Ok(())
            } else {
                Err(CollectionIssue::UnsupportedFormat)
            };
        }
        if self.section == Section::Header {
            if self.header_lines >= 256 {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            self.header_lines += 1;
            if line == "======================" {
                self.section = Section::AfterHeader;
                return Ok(());
            }
            if let Some(value) = line.strip_prefix("SteamGameId: ") {
                if self.app.is_some() {
                    return Err(CollectionIssue::UnexpectedLogHeader);
                }
                self.app = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| CollectionIssue::UnsupportedFormat)?,
                );
            }
            if let Some(value) = line.strip_prefix("Proton: ") {
                if self.proton_seen {
                    return Err(CollectionIssue::UnexpectedLogHeader);
                }
                self.proton_seen = true;
                let mut words = value.split_whitespace();
                if let (Some(stamp), Some(label), None) = (words.next(), words.next(), words.next())
                    && stamp.parse::<u64>().is_ok()
                    && runner_label(label)
                {
                    self.components.insert(Component {
                        component: ComponentKind::Proton,
                        label: label.into(),
                    });
                }
            }
            return Ok(());
        }
        if self.section == Section::AfterHeader {
            self.section = Section::Body;
            // C020 adds an environment subsection between the header and body.
            // Its values can contain logger-looking text and must never be parsed
            // as runtime messages or exported as configuration evidence.
            if line == "Inherited environment" {
                self.section = Section::Environment;
                return Ok(());
            }
        }
        if self.section == Section::Environment {
            if line == "======================" {
                self.section = Section::Body;
                return Ok(());
            }
            self.header_lines += 1;
            if self.header_lines > 256 {
                return Err(CollectionIssue::Limit);
            }
            let (name, _) = line
                .split_once(": ")
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            if name == "Proton" || name == "SteamGameId" {
                return Err(CollectionIssue::UnexpectedLogHeader);
            }
            if name.len() > 128
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || !(matches!(
                    name,
                    "DISPLAY"
                        | "__NV_PRIME_RENDER_OFFLOAD"
                        | "__VK_LAYER_NV_optimus"
                        | "__GLX_VENDOR_LIBRARY_NAME"
                ) || ["PROTON", "WINE", "DXVK", "VKD3D", "MANGOHUD"]
                    .iter()
                    .any(|p| name.starts_with(p)))
            {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            return Ok(());
        }
        // Proton also prefixes ordinary launcher diagnostics with "Proton: ".
        // Those are not a second session header (C018's log() function).
        if line == "======================" || line.starts_with("SteamGameId: ") {
            return Err(CollectionIssue::UnexpectedLogHeader);
        }
        self.runtime.observe(line);
        if let Some(label) = line.strip_prefix("info:  DXVK: ")
            && dxvk_label(label)
        {
            self.components.insert(Component {
                component: ComponentKind::Dxvk,
                label: label.into(),
            });
        }
        if let Some(body) = message(line, "info:nvapi64:").or_else(|| message(line, "info:nvapi:"))
        {
            if let Some(rest) = body.strip_prefix("DXVK-NVAPI ")
                && let Some((label, _)) = rest.split_once(" NVAPI ")
                && nvapi_label(label)
            {
                self.components.insert(Component {
                    component: ComponentKind::DxvkNvapi,
                    label: label.into(),
                });
            }
            if enabled_interval(body).is_some() {
                self.reflex.enabled_call_seen = true;
            }
            self.reflex.disabled_call_seen |= body == "<-NvAPI_D3D_SetSleepMode (Disabled): OK";
            self.reflex.unavailable_call_seen |=
                body == "<-NvAPI_D3D_SetSleepMode: No implementation";
            self.reflex.sleep_call_seen |= body == "<-NvAPI_D3D_Sleep: OK";
        }
        if let Some(body) = message(line, "info:vkd3d-proton:")
            && let Some(label) = body
                .strip_prefix("vkd3d_instance_init: vkd3d-proton - build: ")
                .and_then(|s| s.strip_suffix('.'))
            && build_label(label)
        {
            self.components.insert(Component {
                component: ComponentKind::Vkd3dProton,
                label: label.into(),
            });
        }
        if let Some(body) = message(line, "info:vkd3d-proton:")
            && let Some(rest) =
                body.strip_prefix("sleep: waitable dxgi swapchain present percentage: ")
        {
            let (percentage, frames) = rest
                .split_once("%, total frames ")
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            let (whole, decimal) = percentage
                .split_once('.')
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            let whole: u16 = whole
                .parse()
                .map_err(|_| CollectionIssue::UnsupportedFormat)?;
            let decimal: u16 = decimal
                .parse()
                .map_err(|_| CollectionIssue::UnsupportedFormat)?;
            let frames: u64 = frames
                .trim()
                .parse()
                .map_err(|_| CollectionIssue::UnsupportedFormat)?;
            if whole > 100 || decimal > 9 || (whole == 100 && decimal != 0) || frames == 0 {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            let value = whole * 10 + decimal;
            if let Some(stats) = &mut self.waitable {
                stats.samples = stats.samples.checked_add(1).ok_or(CollectionIssue::Limit)?;
                stats.minimum_tenths_percent = stats.minimum_tenths_percent.min(value);
                stats.maximum_tenths_percent = stats.maximum_tenths_percent.max(value);
                stats.largest_reported_frame_count = stats.largest_reported_frame_count.max(frames);
            } else {
                self.waitable = Some(Waitable {
                    samples: 1,
                    minimum_tenths_percent: value,
                    maximum_tenths_percent: value,
                    largest_reported_frame_count: frames,
                });
            }
        }
        if self.components.len() > 16 {
            return Err(CollectionIssue::Limit);
        }
        Ok(())
    }
    fn finish(self, expected: u32, data: io::StreamData) -> Result<SessionLog, CollectionIssue> {
        // Reject incomplete final lines or sessions, never publish partial evidence.
        if !self.partial.is_empty()
            || matches!(self.section, Section::Header | Section::Environment)
            || !self.proton_seen
            || self.app != Some(expected)
        {
            return Err(if self.app.is_some_and(|id| id != expected) {
                CollectionIssue::GameMismatch
            } else {
                CollectionIssue::UnsupportedFormat
            });
        }
        Ok(SessionLog {
            app_id: expected,
            sha256: data.hash,
            bytes: data.bytes,
            modified_unix_ms: data.modified_unix_ms,
            components: self.components.into_iter().collect(),
            waitable: self.waitable,
            reflex: self.reflex,
            runtime: Some(self.runtime),
        })
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
#[doc(hidden)]
pub fn parse(
    bytes: &[u8],
    expected: u32,
    hash: String,
    modified_unix_ms: Option<u64>,
) -> Result<SessionLog, CollectionIssue> {
    let mut parser = Parser::new();
    parser.feed(bytes)?;
    parser.finish(
        expected,
        io::StreamData {
            bytes: bytes.len() as u64,
            hash,
            modified_unix_ms,
        },
    )
}

pub fn facts(log: &SessionLog) -> Vec<String> {
    if !log.valid() {
        return vec!["Imported log evidence is invalid; import the original file again.".into()];
    }
    let mut facts = vec![
        format!("Imported Proton log · Steam App ID {} · {} bytes · SHA-256 {}", log.app_id, log.bytes, log.sha256),
        "Historical log statements only. The game build, installation, loaded DLL hashes, session completeness and match to current settings are unverified. No performance or input-latency benefit is established.".into(),
        "Missing messages do not prove a feature is disabled or unsupported. Multiple processes or setting changes may contribute different observations; no final effective state is inferred.".into(),
    ];
    if let Some(time) = log.modified_unix_ms {
        facts.push(format!(
            "Log file modified: {time} Unix ms (not a verified session time)"
        ));
    }
    for component in &log.components {
        facts.push(format!(
            "Log-reported {}: {} (label, not exact binary identity)",
            component.component.label(),
            component.label
        ));
    }
    if let Some(w) = &log.waitable {
        facts.push(format!("Waitable samples: {}; largest reported frame counter: {}. Counters from different processes are not added.", w.samples, w.largest_reported_frame_count));
    }
    facts.push(format!("Reflex calls observed: enable accepted = {}; disable accepted = {}; no implementation returned = {}; sleep accepted = {}. An accepted call does not verify pacing execution or benefit.", log.reflex.enabled_call_seen, log.reflex.disabled_call_seen, log.reflex.unavailable_call_seen, log.reflex.sleep_call_seen));
    if let Some(runtime) = &log.runtime {
        facts.extend(runtime.facts());
    } else {
        facts.push("This older import did not retain DLL loads, marker results or pacing-path messages. Current configuration guidance does not depend on these log fields.".into());
    }
    facts.push("Proton log format: https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton\nWaitable counter: https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/framepacer/waitable_dxgi_swapchain.h\nNVAPI calls: https://github.com/jp7677/dxvk-nvapi/blob/9c0f214cb66b543ed6604ef04c29fde98832dc77/src/nvapi_d3d.cpp".into());
    facts.push("DLL load format (C021): https://github.com/wine-mirror/wine/blob/db11d0fe6a169c457e23d007e20404643d067aa8/dlls/ntdll/loader.c\nStandard VKD3D diagnostics (C022): https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/swapchain.c\nSoftware-pacer initialization (C023): https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/framepacer/framepacer.cpp\nSoftware-pacer driver-call bypass (C023): https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/swapchain.c".into());
    facts
}

/// Compare declared labels only; equality never identifies loaded bytes or the game build.
pub fn runner_comparison(
    log: &SessionLog,
    runner: &gsa_core::model::ComponentIdentity,
) -> &'static str {
    use gsa_core::{model::ComponentFamily, versions::VersionLabel};
    if !log.valid() {
        return "Runner match unverified";
    }
    let labels: Vec<_> = log
        .components
        .iter()
        .filter(|c| c.component == ComponentKind::Proton)
        .collect();
    let [component] = labels.as_slice() else {
        return "Runner match unverified";
    };
    let pair = component
        .label
        .strip_prefix("proton-")
        .map(|s| (ComponentFamily::ValveProton, s.to_owned()))
        .or_else(|| {
            component
                .label
                .strip_prefix("cachyos-")
                .map(|s| (ComponentFamily::CachyosProton, s.replacen('-', ".", 1)))
        })
        .or_else(|| {
            component
                .label
                .starts_with("GE-Proton")
                .then(|| (ComponentFamily::GeProton, component.label.clone()))
        })
        .or_else(|| {
            component
                .label
                .starts_with("experimental-")
                .then(|| (ComponentFamily::ProtonExperimental, component.label.clone()))
        });
    let Some((family, label)) = pair else {
        return "Runner match unverified";
    };
    match VersionLabel::new(&label)
        .ok()
        .and_then(|v| v.compare(family, &runner.version, runner.family))
    {
        Some(std::cmp::Ordering::Equal) => "Selected runner label matches",
        Some(_) => "Selected runner label differs",
        None => "Runner match unverified",
    }
}

pub fn waitable_value(log: &SessionLog) -> String {
    if !log.valid() {
        return "Unverified".into();
    }
    match &log.waitable {
        None => "No counter observed".into(),
        Some(w) if w.minimum_tenths_percent == w.maximum_tenths_percent => format!(
            "{}.{:01}% reported",
            w.minimum_tenths_percent / 10,
            w.minimum_tenths_percent % 10
        ),
        Some(w) => format!(
            "{}.{:01}–{}.{:01}% reported",
            w.minimum_tenths_percent / 10,
            w.minimum_tenths_percent % 10,
            w.maximum_tenths_percent / 10,
            w.maximum_tenths_percent % 10
        ),
    }
}
pub fn reflex_value(log: &SessionLog) -> &'static str {
    if !log.valid() {
        return "Unverified";
    }
    let r = &log.reflex;
    if let Some(runtime) = &log.runtime {
        if runtime.sleep_mode.error
            || runtime.sleep.unsuccessful()
            || runtime.markers.unsuccessful()
        {
            return "Mixed or unsuccessful calls";
        }
        if r.enabled_call_seen
            && !r.disabled_call_seen
            && !r.unavailable_call_seen
            && runtime.sleep.accepted
            && runtime.markers.accepted
        {
            return "Enable, sleep + markers accepted";
        }
        if !r.enabled_call_seen
            && !r.disabled_call_seen
            && !r.unavailable_call_seen
            && runtime.sleep_mode.accepted
        {
            return "Mode call accepted; value unknown";
        }
    }
    match (
        r.enabled_call_seen,
        r.disabled_call_seen,
        r.unavailable_call_seen,
    ) {
        (false, false, false) => "No mode result observed",
        (true, false, false) => "Enable call accepted",
        (false, true, false) => "Disable call accepted",
        (false, false, true) => "Unavailable call observed",
        _ => "Mixed call results",
    }
}

pub fn module_value(log: &SessionLog) -> String {
    if !log.valid() {
        return "Unverified".into();
    }
    match &log.runtime {
        None => "Not collected by this import".into(),
        Some(r) if r.modules.is_empty() => "No graphics DLL load observed".into(),
        Some(r) => format!("{} graphics DLL names reported", r.module_count()),
    }
}

pub fn path_value(log: &SessionLog) -> &'static str {
    if !log.valid() {
        return "Unverified";
    }
    log.runtime
        .as_ref()
        .map_or("Not collected by this import", LogRuntime::path_value)
}

#[cfg(test)]
mod tests;
