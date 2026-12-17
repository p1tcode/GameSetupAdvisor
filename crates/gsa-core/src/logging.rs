//! Bounded, path-redacted `tracing` subscriber and user-initiated diagnostics bundle export.
//!
//! Zero telemetry is ever sent automatically. All log records and exported bundles
//! scrub `$HOME`, `$XDG_*`, `$USER`, `$LOGNAME`, `file://`, `~/`, and `/.../...` path tokens.

use crate::error::DiagnosticsError;
use gsa_storage::{TOOL_ID, atomic, open_user_dir_pinned, physical_syntax};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span,
};

pub const MAX_LOG_ENTRIES: usize = 512;
pub const MAX_LOG_MESSAGE_CHARS: usize = 512;
pub const DIAGNOSTICS_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LogEntry {
    pub timestamp_ms: u64,
    pub level: String,
    pub target: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DiagnosticsEnvironment {
    pub session_type: Option<String>,
    pub desktop_env: Option<String>,
    pub in_flatpak: bool,
    pub in_appimage: bool,
    pub os_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DiagnosticsBundle {
    pub schema_version: u32,
    pub tool: String,
    pub tool_version: String,
    pub generated_unix_ms: u64,
    pub environment: DiagnosticsEnvironment,
    pub logs: Vec<LogEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

static GLOBAL_RING: OnceLock<Mutex<VecDeque<LogEntry>>> = OnceLock::new();
static INITIALIZED: OnceLock<bool> = OnceLock::new();

fn ring() -> &'static Mutex<VecDeque<LogEntry>> {
    GLOBAL_RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)))
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn replace_token_bounded(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let mut result = String::with_capacity(haystack.len());
    let mut cursor = 0;
    while let Some(rel) = haystack[cursor..].find(needle) {
        let start = cursor + rel;
        let end = start + needle.len();
        let prev_ok = haystack[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident_char(c));
        let next_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !is_ident_char(c));
        if prev_ok && next_ok {
            result.push_str(&haystack[cursor..start]);
            result.push_str(replacement);
            cursor = end;
        } else {
            let step = haystack[start..].chars().next().map_or(1, char::len_utf8);
            result.push_str(&haystack[cursor..start + step]);
            cursor = start + step;
        }
    }
    result.push_str(&haystack[cursor..]);
    result
}

/// Scrub private user identifiers and filesystem paths from free-form log/panic text.
pub fn redact_sensitive_text(raw: &str) -> String {
    let env_paths: Vec<String> = [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
    ]
    .into_iter()
    .filter_map(|key| std::env::var(key).ok())
    .collect();
    let env_users: Vec<String> = ["USER", "LOGNAME"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .collect();
    let path_refs: Vec<&str> = env_paths.iter().map(String::as_str).collect();
    let user_refs: Vec<&str> = env_users.iter().map(String::as_str).collect();
    redact_sensitive_text_with(raw, &path_refs, &user_refs)
}

fn redact_sensitive_text_with(raw: &str, env_paths: &[&str], env_users: &[&str]) -> String {
    let sanitized: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();

    // Redact full filesystem paths (including quoted paths containing spaces) BEFORE
    // substituting $HOME / $XDG_* so subpaths under $HOME are completely scrubbed.
    let mut path_scrubbed = String::with_capacity(sanitized.len());
    let bytes = sanitized.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &sanitized[i..];
        let at_boundary = i == 0
            || matches!(
                bytes[i - 1],
                b' ' | b'\t' | b'\'' | b'"' | b'=' | b'(' | b'[' | b':' | b','
            );
        let opening_quote = if i > 0 && matches!(bytes[i - 1], b'\'' | b'"') {
            Some(bytes[i - 1] as char)
        } else {
            None
        };
        let token_end = if let Some(q) = opening_quote {
            rest.find(q).unwrap_or(rest.len())
        } else {
            rest.find(|c: char| {
                c.is_whitespace() || matches!(c, '\'' | '"' | ')' | ']' | ',' | ';')
            })
            .unwrap_or(rest.len())
        };
        let token = &rest[..token_end];
        let is_path_prefix = at_boundary
            && (token.starts_with("file://")
                || token.starts_with("~/")
                || (token.starts_with('/') && token.len() > 1 && token[1..].contains('/')));
        if is_path_prefix {
            let mut end = token_end;
            if opening_quote.is_none() {
                end = extend_unquoted_path_end(rest, token_end);
            }
            path_scrubbed.push_str("<redacted-path>");
            i += end;
        } else if let Some(ch) = rest.chars().next() {
            path_scrubbed.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    let mut out = path_scrubbed;
    for val in env_paths {
        if val.len() >= 2 {
            out = out.replace(val, "<redacted>");
        }
    }
    for val in env_users {
        if val.len() >= 2 {
            out = replace_token_bounded(&out, val, "<redacted>");
        }
    }

    let mut truncated = String::new();
    for ch in out.chars().take(MAX_LOG_MESSAGE_CHARS) {
        truncated.push(ch);
    }
    if out.chars().count() > MAX_LOG_MESSAGE_CHARS {
        truncated.push_str("...");
    }
    truncated.trim().to_owned()
}

fn extend_unquoted_path_end(rest: &str, token_end: usize) -> usize {
    if rest[..token_end].ends_with(':') {
        return token_end;
    }
    let mut best_end = token_end;
    let mut cursor = token_end;
    let mut words_since_slash = 0usize;
    let bytes = rest.as_bytes();
    while cursor < bytes.len() && bytes[cursor] == b' ' {
        let word_start = cursor + 1;
        if word_start >= bytes.len() {
            break;
        }
        let tail = &rest[word_start..];
        let word_len = tail
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '\'' | '"' | '(' | ')' | '[' | ']' | ',' | ';' | ':' | '='
                    )
            })
            .unwrap_or(tail.len());
        if word_len == 0 {
            break;
        }
        let word = &tail[..word_len];
        if word.starts_with('/')
            || word.starts_with("~/")
            || word.starts_with("file://")
            || [
                "home/", "usr/", "var/", "etc/", "opt/", "tmp/", "proc/", "sys/", "dev/",
            ]
            .iter()
            .any(|prefix| word.starts_with(prefix))
        {
            break;
        }
        let word_end = word_start + word_len;
        if bytes.get(word_end) == Some(&b'=') {
            break;
        }
        if word.contains('/') {
            best_end = word_end;
            words_since_slash = 0;
        } else {
            words_since_slash += 1;
            if words_since_slash > 3 {
                break;
            }
        }
        cursor = word_end;
    }
    best_end
}

fn sanitize_target(target: &str) -> String {
    let cleaned: String = target
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
        .take(96)
        .collect();
    if cleaned.is_empty() {
        "gsa".to_owned()
    } else {
        cleaned
    }
}

fn push_to_ring(ring_buf: &Mutex<VecDeque<LogEntry>>, entry: LogEntry) {
    let mut guard = ring_buf.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= MAX_LOG_ENTRIES {
        guard.pop_front();
    }
    guard.push_back(entry);
}

pub fn push_redacted_entry(level: &str, target: &str, message: &str) {
    let redacted = redact_sensitive_text(message);
    if redacted.is_empty() {
        return;
    }
    push_to_ring(
        ring(),
        LogEntry {
            timestamp_ms: now_unix_ms(),
            level: level.to_owned(),
            target: sanitize_target(target),
            message: redacted,
        },
    );
}

/// Record a panic report (already sanitized by the panic hook) into the bounded ring buffer.
pub fn record_redacted_panic(report: &str) {
    push_redacted_entry("ERROR", "panic", report);
}

/// Snapshot all currently buffered path-redacted log entries in chronological order.
pub fn recent_entries() -> Vec<LogEntry> {
    let guard = ring().lock().unwrap_or_else(|e| e.into_inner());
    guard.iter().cloned().collect()
}

struct RedactedFieldVisitor {
    message: Option<String>,
    fields: String,
}

impl RedactedFieldVisitor {
    fn new() -> Self {
        Self {
            message: None,
            fields: String::new(),
        }
    }

    fn push_field(&mut self, name: &str, raw_value: &str) {
        if name == "message" {
            self.message = Some(redact_sensitive_text(raw_value));
            return;
        }
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let clean_name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
            .take(48)
            .collect();
        let _ = write!(
            self.fields,
            "{}={}",
            clean_name,
            redact_sensitive_text(raw_value)
        );
    }

    fn finish(self) -> String {
        match (self.message, self.fields.is_empty()) {
            (Some(msg), true) => msg,
            (Some(msg), false) => redact_sensitive_text(&format!("{msg} [{}]", self.fields)),
            (None, false) => redact_sensitive_text(&self.fields),
            (None, true) => String::new(),
        }
    }
}

impl Visit for RedactedFieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.push_field(field.name(), &format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.push_field(field.name(), value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.push_field(field.name(), &value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.push_field(field.name(), &value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.push_field(field.name(), &value.to_string());
    }
}

/// Lightweight in-memory `tracing::Subscriber` storing bounded path-redacted entries.
pub struct RingBufferSubscriber {
    max_level: Level,
}

impl RingBufferSubscriber {
    pub fn new(max_level: Level) -> Self {
        Self { max_level }
    }
}

impl Default for RingBufferSubscriber {
    fn default() -> Self {
        Self::new(configured_level())
    }
}

fn configured_level() -> Level {
    match std::env::var("GSA_LOG")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "error" => Level::ERROR,
        "warn" => Level::WARN,
        "debug" => Level::DEBUG,
        "trace" => Level::TRACE,
        _ => Level::INFO,
    }
}

impl Subscriber for RingBufferSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= self.max_level
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let meta = event.metadata();
        if !self.enabled(meta) {
            return;
        }
        let mut visitor = RedactedFieldVisitor::new();
        event.record(&mut visitor);
        let msg = visitor.finish();
        if msg.is_empty() {
            return;
        }
        push_to_ring(
            ring(),
            LogEntry {
                timestamp_ms: now_unix_ms(),
                level: meta.level().as_str().to_owned(),
                target: sanitize_target(meta.target()),
                message: msg,
            },
        );
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

/// Initialize the global `tracing` subscriber once per process.
/// Returns `true` if installed by this process (or already installed by `init_global`).
pub fn init_global() -> bool {
    *INITIALIZED.get_or_init(|| {
        tracing::subscriber::set_global_default(RingBufferSubscriber::default()).is_ok()
    })
}

fn read_os_id() -> Option<String> {
    let raw = if std::path::Path::new("/.flatpak-info").exists() {
        std::fs::read_to_string("/run/host/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/run/host/os-release"))
            .or_else(|_| std::fs::read_to_string("/etc/os-release"))
            .ok()?
    } else {
        std::fs::read_to_string("/etc/os-release").ok()?
    };
    for line in raw.lines() {
        if let Some(val) = line.strip_prefix("ID=") {
            let clean = val.trim().trim_matches('"').trim_matches('\'');
            if !clean.is_empty()
                && clean.len() <= 64
                && clean
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            {
                return Some(clean.to_owned());
            }
        }
    }
    None
}

fn safe_env_token(key: &str) -> Option<String> {
    let raw = std::env::var(key).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
    {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

/// Build a strictly path-redacted diagnostics bundle from the in-memory ring buffer.
pub fn build_diagnostics_bundle(notes: &[String]) -> DiagnosticsBundle {
    DiagnosticsBundle {
        schema_version: DIAGNOSTICS_SCHEMA_VERSION,
        tool: TOOL_ID.to_owned(),
        tool_version: crate::VERSION.to_owned(),
        generated_unix_ms: now_unix_ms(),
        environment: DiagnosticsEnvironment {
            session_type: safe_env_token("XDG_SESSION_TYPE"),
            desktop_env: safe_env_token("XDG_CURRENT_DESKTOP"),
            in_flatpak: Path::new("/.flatpak-info").exists(),
            in_appimage: std::env::var_os("APPIMAGE").is_some(),
            os_id: read_os_id(),
        },
        logs: recent_entries(),
        notes: notes
            .iter()
            .map(|n| redact_sensitive_text(n))
            .filter(|n| !n.is_empty())
            .collect(),
    }
}

/// User-initiated export of a path-redacted [`DiagnosticsBundle`] to `dest_dir/filename`
/// using pinned directory opens (`O_NOFOLLOW`) and atomic file publication (`0o600`).
pub fn export_diagnostics_bundle(
    dest_dir: &Path,
    filename: &str,
    bundle: &DiagnosticsBundle,
) -> Result<PathBuf, DiagnosticsError> {
    if !physical_syntax(dest_dir) {
        return Err(DiagnosticsError::InvalidDestination);
    }
    if filename.is_empty()
        || filename.len() > 128
        || filename.starts_with('.')
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains('\0')
        || !filename.ends_with(".json")
    {
        return Err(DiagnosticsError::InvalidFilename);
    }
    let dir_fd = open_user_dir_pinned(dest_dir, &[], true)
        .map_err(|_| DiagnosticsError::WriteFailed("cannot open destination directory"))?;
    let bytes = serde_json::to_vec_pretty(bundle)?;
    atomic::publish(&dir_fd, filename, &bytes, true).map_err(DiagnosticsError::WriteFailed)?;
    Ok(dest_dir.join(filename))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_sensitive_text_scrubs_paths_and_user_vars() {
        let redacted = redact_sensitive_text(
            "failed to read '/home/alice/.config/gamesetupadvisor/global.json' or ~/Games/Foo or file:///var/home/alice/bar",
        );
        assert!(!redacted.contains("alice"), "{redacted}");
        assert!(!redacted.contains("global.json"), "{redacted}");
        assert!(!redacted.contains("Games/Foo"), "{redacted}");
        assert!(redacted.contains("<redacted-path>"), "{redacted}");

        // Live $HOME subpath and quoted path with spaces must be completely scrubbed.
        if let Ok(home) = std::env::var("HOME")
            && home.starts_with('/')
            && home.len() > 1
        {
            let sample =
                format!("cannot open '{home}/My Games/Secret Title/save.dat' at {home}/Games/Foo");
            let scrubbed = redact_sensitive_text(&sample);
            assert!(!scrubbed.contains("My Games"), "{scrubbed}");
            assert!(!scrubbed.contains("Secret Title"), "{scrubbed}");
            assert!(!scrubbed.contains("save.dat"), "{scrubbed}");
            assert!(!scrubbed.contains("Games/Foo"), "{scrubbed}");
            assert!(!scrubbed.contains(&home), "{scrubbed}");
        }
    }

    #[test]
    fn ring_buffer_bounds_capacity_and_exports_redacted_bundle() {
        let local_ring = Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES));
        for i in 0..(MAX_LOG_ENTRIES + 25) {
            push_to_ring(
                &local_ring,
                LogEntry {
                    timestamp_ms: i as u64,
                    level: "INFO".to_owned(),
                    target: "test".to_owned(),
                    message: format!("entry {i}"),
                },
            );
        }
        let guard = local_ring.lock().unwrap();
        assert_eq!(guard.len(), MAX_LOG_ENTRIES);
        assert_eq!(guard.front().unwrap().message, "entry 25");

        let tmp = tempfile::tempdir().unwrap();
        let bundle =
            build_diagnostics_bundle(&["note mentioning /home/secretuser/Games/Title".to_owned()]);
        assert!(!bundle.notes[0].contains("secretuser"));
        let out = export_diagnostics_bundle(tmp.path(), "gsa-diag.json", &bundle).unwrap();
        assert!(out.is_file());
        let parsed: DiagnosticsBundle =
            serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(parsed.schema_version, DIAGNOSTICS_SCHEMA_VERSION);
        assert!(!parsed.notes[0].contains("secretuser"));
    }

    #[test]
    fn user_redaction_respects_token_boundaries_and_preserves_substrings() {
        let out = redact_sensitive_text_with(
            "nvidia vulkan driver valid id_token user=id \"id\" /home/id/Games home/id/saves",
            &["/home/id"],
            &["id"],
        );
        assert!(out.contains("nvidia"), "{out}");
        assert!(out.contains("valid"), "{out}");
        assert!(out.contains("id_token"), "{out}");
        assert!(out.contains("user=<redacted>"), "{out}");
        assert!(out.contains("\"<redacted>\""), "{out}");
        assert!(out.contains("<redacted-path>"), "{out}");
        assert!(out.contains("home/<redacted>/saves"), "{out}");
        assert!(!out.contains("/home/id"), "{out}");
        assert!(!out.contains("user=id"), "{out}");
    }

    #[test]
    fn redact_sensitive_text_scrubs_unquoted_paths_with_spaces() {
        let out = redact_sensitive_text_with(
            "failed to open /home/alice/Games/My Secret Title/save.dat: permission denied",
            &["/home/alice"],
            &["alice"],
        );
        assert_eq!(out, "failed to open <redacted-path>: permission denied");

        // Must NOT swallow subsequent KEY=/path assignments or prose after a trailing colon.
        let env_line = redact_sensitive_text_with(
            "WINEPREFIX=/home/alice/pfx DXVK_HUD=1 PROTONPATH=/home/alice/proton",
            &["/home/alice"],
            &["alice"],
        );
        assert_eq!(
            env_line,
            "WINEPREFIX=<redacted-path> DXVK_HUD=1 PROTONPATH=<redacted-path>"
        );

        let colon_prose = redact_sensitive_text_with(
            "failed to read /home/alice/config.json: invalid read/write mode",
            &["/home/alice"],
            &["alice"],
        );
        assert_eq!(
            colon_prose,
            "failed to read <redacted-path> invalid read/write mode"
        );
    }
}
