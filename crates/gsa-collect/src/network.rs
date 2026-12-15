//! Strictly opt-in network lookups for upstream `umu-protonfixes` and ProtonDB summaries.
//! Zero network requests or `curl` invocations ever occur unless explicitly opted in.
use crate::collection::{
    ProtonfixSummary,
    protonfixes::{parse_protonfix_script, sanitize_summary},
};
use gsa_storage::{atomic, dir_entry_kind, open_user_dir_pinned, physical_syntax};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, Dir, FileType, FlockOperation, Mode, OFlags, flock, fstat, openat, statat,
        unlinkat,
    },
    io::Errno,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_PREFS_BYTES: u64 = 4096;
pub const MAX_REMOTE_BYTES: usize = 64 * 1024;
pub const POSITIVE_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
pub const NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const CACHE_SCHEMA_VERSION: u32 = 1;
const MAX_CACHE_ENTRIES: usize = 256;
const MAX_CACHE_ENTRY_BYTES: u64 = 128 * 1024;
const MAX_CACHE_TOTAL_BYTES: u64 = 4 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;
const ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "www.protondb.com",
    "protondb.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
];
pub const TITLE_ONLY_NOTE: &str =
    "Steam AppID unavailable for automated lookup; use the search links below.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkPreferences {
    pub schema_version: u32,
    pub enabled: bool,
}

impl Default for NetworkPreferences {
    fn default() -> Self {
        Self {
            schema_version: 1,
            enabled: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkError {
    Disabled,
    InvalidUrl(String),
    NotFound,
    HttpStatus(u16),
    TooLarge,
    Timeout,
    Transport(String),
    Parse(String),
    Config(String),
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => write!(
                f,
                "Online lookups are disabled. Enable opt-in network access first."
            ),
            Self::InvalidUrl(msg) => write!(f, "Invalid HTTPS URL: {msg}"),
            Self::NotFound => write!(f, "Resource not found (HTTP 404)"),
            Self::HttpStatus(code) => write!(f, "HTTP request failed with status {code}"),
            Self::TooLarge => write!(f, "Remote response exceeded the maximum size limit"),
            Self::Timeout => write!(f, "Network request timed out"),
            Self::Transport(msg) => write!(f, "Transport error: {msg}"),
            Self::Parse(msg) => write!(f, "Response parse error: {msg}"),
            Self::Config(msg) => write!(f, "Network preferences error: {msg}"),
        }
    }
}

impl Error for NetworkError {}

fn xdg_config_dir() -> Result<PathBuf, NetworkError> {
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".config")))
        .ok_or_else(|| NetworkError::Config("HOME or XDG_CONFIG_HOME is required".into()))?;
    if !config.is_absolute() || !physical_syntax(&config) {
        return Err(NetworkError::Config(
            "XDG_CONFIG_HOME / HOME must be an absolute physical path".into(),
        ));
    }
    Ok(config)
}

fn xdg_cache_dir() -> Result<PathBuf, NetworkError> {
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".cache")))
        .ok_or_else(|| NetworkError::Config("HOME or XDG_CACHE_HOME is required".into()))?;
    if !cache.is_absolute() || !physical_syntax(&cache) {
        return Err(NetworkError::Config(
            "XDG_CACHE_HOME / HOME must be an absolute physical path".into(),
        ));
    }
    Ok(cache)
}

fn verify_user_dir_permissions(dir_fd: &OwnedFd, label: &str) -> Result<(), NetworkError> {
    let meta = File::from(
        dir_fd
            .try_clone()
            .map_err(|_| NetworkError::Config(format!("Cannot inspect {label}")))?,
    )
    .metadata()
    .map_err(|_| NetworkError::Config(format!("Cannot stat {label}")))?;
    let uid = rustix::process::getuid().as_raw();
    if meta.uid() != uid {
        return Err(NetworkError::Config(format!(
            "{label} must be owned by the current user"
        )));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(NetworkError::Config(format!(
            "{label} must not be group- or world-writable"
        )));
    }
    Ok(())
}

fn open_app_config_dir(config_dir: &Path, create: bool) -> Result<Option<OwnedFd>, NetworkError> {
    if !config_dir.is_absolute() || !physical_syntax(config_dir) {
        return Err(NetworkError::Config(
            "Config directory path must be an absolute physical path".into(),
        ));
    }
    match open_user_dir_pinned(config_dir, &[gsa_core::TOOL_ID], create) {
        Ok(fd) => {
            verify_user_dir_permissions(&fd, "Application config directory")?;
            Ok(Some(fd))
        }
        Err(Errno::NOENT) if !create => Ok(None),
        Err(_) => Err(NetworkError::Config(
            "Application config directory is unsafe or unavailable".into(),
        )),
    }
}

fn open_app_cache_dir(cache_dir: &Path, create: bool) -> Result<Option<OwnedFd>, NetworkError> {
    if !cache_dir.is_absolute() || !physical_syntax(cache_dir) {
        return Err(NetworkError::Config(
            "Cache directory path must be an absolute physical path".into(),
        ));
    }
    match open_user_dir_pinned(cache_dir, &[gsa_core::TOOL_ID, "online-cache"], create) {
        Ok(fd) => {
            verify_user_dir_permissions(&fd, "Application cache directory")?;
            Ok(Some(fd))
        }
        Err(Errno::NOENT) if !create => Ok(None),
        Err(_) => Err(NetworkError::Config(
            "Application cache directory is unsafe or unavailable".into(),
        )),
    }
}

pub fn load_preferences() -> Result<NetworkPreferences, NetworkError> {
    let config_dir = xdg_config_dir()?;
    load_preferences_from_config_dir(&config_dir)
}

pub fn save_preferences(prefs: &NetworkPreferences) -> Result<(), NetworkError> {
    let config_dir = xdg_config_dir()?;
    save_preferences_to_config_dir(&config_dir, prefs)
}

pub fn load_preferences_from_config_dir(
    config_dir: &Path,
) -> Result<NetworkPreferences, NetworkError> {
    let Some(app_fd) = open_app_config_dir(config_dir, false)? else {
        return Ok(NetworkPreferences::default());
    };
    let file_fd = match openat(
        &app_fd,
        "network.json",
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(NetworkPreferences::default()),
        Err(_) => {
            return Err(NetworkError::Config(
                "network.json is unsafe or unreadable".into(),
            ));
        }
    };
    let mut file = File::from(file_fd);
    let before = file
        .metadata()
        .map_err(|_| NetworkError::Config("Cannot stat network.json".into()))?;
    let uid = rustix::process::getuid().as_raw();
    if !before.is_file()
        || before.len() > MAX_PREFS_BYTES
        || before.mode() & 0o077 != 0
        || before.nlink() != 1
        || before.uid() != uid
    {
        return Err(NetworkError::Config(
            "network.json must be a private, bounded, regular, singly linked file".into(),
        ));
    }
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_PREFS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NetworkError::Config("Cannot read network.json".into()))?;
    let after = file
        .metadata()
        .map_err(|_| NetworkError::Config("Cannot recheck network.json".into()))?;
    if bytes.len() as u64 > MAX_PREFS_BYTES
        || before.len() != after.len()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err(NetworkError::Config(
            "network.json changed or exceeded size limit".into(),
        ));
    }
    let prefs: NetworkPreferences = serde_json::from_slice(&bytes)
        .map_err(|_| NetworkError::Config("Invalid network.json format".into()))?;
    if prefs.schema_version != 1 {
        return Err(NetworkError::Config(
            "Unsupported network.json schema_version".into(),
        ));
    }
    Ok(prefs)
}

pub fn save_preferences_to_config_dir(
    config_dir: &Path,
    prefs: &NetworkPreferences,
) -> Result<(), NetworkError> {
    let normalized = NetworkPreferences {
        schema_version: 1,
        enabled: prefs.enabled,
    };
    let _app_fd = open_app_config_dir(config_dir, true)?
        .ok_or_else(|| NetworkError::Config("Config directory unavailable".into()))?;
    let mut bytes = serde_json::to_vec_pretty(&normalized)
        .map_err(|_| NetworkError::Config("Cannot serialize network preferences".into()))?;
    bytes.push(b'\n');
    atomic::write_private_file(
        &config_dir.join(gsa_core::TOOL_ID).join("network.json"),
        &bytes,
    )
    .map_err(NetworkError::Config)?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait HttpTransport: Send + Sync {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<HttpResponse, NetworkError>;

    fn allow_disk_cache(&self) -> bool {
        true
    }
}

struct ChildDropGuard(Option<std::process::Child>);

impl ChildDropGuard {
    fn disarm(&mut self) -> Option<std::process::Child> {
        self.0.take()
    }
}

impl Drop for ChildDropGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CurlTransport;

impl CurlTransport {
    pub fn new() -> Self {
        Self
    }

    fn resolve_curl() -> Result<PathBuf, NetworkError> {
        gsa_storage::exec::resolve_host_binary(
            "curl",
            std::env::var_os("PATH").as_deref(),
            gsa_storage::exec::STANDARD_FALLBACK_BIN_DIRS,
        )
        .ok_or_else(|| {
            NetworkError::Transport("curl binary not found in trusted executable paths".into())
        })
    }

    fn extract_https_host(url: &str) -> Option<&str> {
        let rest = url.strip_prefix("https://")?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') {
            return None;
        }
        let host = if let Some(bracketed) = authority.strip_prefix('[') {
            let end = bracketed.find(']')?;
            let after = &bracketed[end + 1..];
            if !after.is_empty() && !after.starts_with(':') {
                return None;
            }
            &bracketed[..end]
        } else {
            authority.split(':').next().unwrap_or("")
        };
        (!host.is_empty()).then_some(host)
    }

    fn validate_https_url(url: &str) -> Result<(), NetworkError> {
        if url.is_empty()
            || url.len() > 2048
            || !url.starts_with("https://")
            || url
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
            || Self::extract_https_host(url).is_none()
        {
            return Err(NetworkError::InvalidUrl(
                "URL must be a valid non-whitespace https:// URL".into(),
            ));
        }
        Ok(())
    }

    fn is_allowed_redirect_host(host: &str) -> bool {
        let lower = host.to_ascii_lowercase();
        ALLOWED_REDIRECT_HOSTS
            .iter()
            .any(|allowed| *allowed == lower)
    }

    fn validate_redirect_url(url: &str) -> Result<(), NetworkError> {
        Self::validate_https_url(url)?;
        let host = Self::extract_https_host(url).ok_or_else(|| {
            NetworkError::InvalidUrl("Redirect URL missing valid HTTPS host".into())
        })?;
        if !Self::is_allowed_redirect_host(host) {
            return Err(NetworkError::InvalidUrl(format!(
                "Redirect target host '{host}' is not in HTTPS allowlist"
            )));
        }
        Ok(())
    }

    fn build_curl_args(url: &str, timeout_secs: u64, max_bytes: usize) -> Vec<String> {
        vec![
            "-q".into(),
            "--proto".into(),
            "=https".into(),
            "--proto-redir".into(),
            "=https".into(),
            "--tlsv1.2".into(),
            "--max-redirs".into(),
            "0".into(),
            "--globoff".into(),
            "--silent".into(),
            "--show-error".into(),
            "--max-time".into(),
            timeout_secs.to_string(),
            "--max-filesize".into(),
            max_bytes.to_string(),
            "--write-out".into(),
            "\n%{http_code}\n%{redirect_url}".into(),
            "--".into(),
            url.to_owned(),
        ]
    }

    fn parse_curl_write_out(stdout_buf: &[u8]) -> Result<(&[u8], u16, String), NetworkError> {
        let Some(pos2) = stdout_buf.iter().rposition(|&b| b == b'\n') else {
            return Err(NetworkError::Parse(
                "Missing trailing redirect metadata from curl".into(),
            ));
        };
        let Some(pos1) = stdout_buf[..pos2].iter().rposition(|&b| b == b'\n') else {
            return Err(NetworkError::Parse(
                "Missing trailing HTTP status code from curl".into(),
            ));
        };
        let body = &stdout_buf[..pos1];
        let code_str = std::str::from_utf8(&stdout_buf[pos1 + 1..pos2])
            .map_err(|_| NetworkError::Parse("Invalid UTF-8 in HTTP status code".into()))?
            .trim();
        let http_code: u16 = code_str
            .parse()
            .map_err(|_| NetworkError::Parse(format!("Invalid HTTP status code: {code_str}")))?;
        let redirect_url = std::str::from_utf8(&stdout_buf[pos2 + 1..])
            .map_err(|_| NetworkError::Parse("Invalid UTF-8 in redirect URL".into()))?
            .trim()
            .to_owned();
        Ok((body, http_code, redirect_url))
    }

    fn execute_single(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<(u16, String, Vec<u8>), NetworkError> {
        let secs = timeout.as_secs().max(1);
        let args = Self::build_curl_args(url, secs, max_bytes);
        let curl_bin = Self::resolve_curl()?;
        let child = Command::new(curl_bin)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| NetworkError::Transport(format!("Failed to start curl: {e}")))?;

        let mut child_guard = ChildDropGuard(Some(child));
        let Some(child_ref) = child_guard.0.as_mut() else {
            return Err(NetworkError::Transport("Missing curl child handle".into()));
        };
        let stdout = child_ref.stdout.take();
        let stderr = child_ref.stderr.take();

        let stderr_thread = std::thread::spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            if let Some(mut err_pipe) = stderr {
                let mut chunk = [0u8; 1024];
                loop {
                    match err_pipe.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if buf.len() < 1024 {
                                let keep = (1024 - buf.len()).min(n);
                                buf.extend_from_slice(&chunk[..keep]);
                            }
                        }
                    }
                }
            }
            buf
        });

        let mut stdout_buf = Vec::new();
        let read_cap = max_bytes as u64 + 2560;
        let stdout_res = if let Some(out_pipe) = stdout {
            out_pipe.take(read_cap).read_to_end(&mut stdout_buf)
        } else {
            Ok(0)
        };
        if let Err(e) = stdout_res {
            drop(child_guard);
            let _ = stderr_thread.join();
            return Err(NetworkError::Transport(format!(
                "Failed reading curl output: {e}"
            )));
        }
        if stdout_buf.len() as u64 >= read_cap {
            drop(child_guard);
            let _ = stderr_thread.join();
            return Err(NetworkError::TooLarge);
        }

        let Some(mut child) = child_guard.disarm() else {
            let _ = stderr_thread.join();
            return Err(NetworkError::Transport("Missing curl child handle".into()));
        };
        let status = match child.wait() {
            Ok(status) => status,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stderr_thread.join();
                return Err(NetworkError::Transport(format!(
                    "Failed waiting for curl: {e}"
                )));
            }
        };
        let stderr_buf = stderr_thread.join().unwrap_or_default();

        if !status.success() {
            return match status.code() {
                Some(28) => Err(NetworkError::Timeout),
                Some(63) => Err(NetworkError::TooLarge),
                _ => {
                    let detail = String::from_utf8_lossy(&stderr_buf).trim().to_owned();
                    Err(NetworkError::Transport(if detail.is_empty() {
                        format!("curl exited with status {}", status)
                    } else {
                        detail
                    }))
                }
            };
        }

        let (body_slice, http_code, redirect_url) = Self::parse_curl_write_out(&stdout_buf)?;
        if body_slice.len() > max_bytes {
            return Err(NetworkError::TooLarge);
        }
        Ok((http_code, redirect_url, body_slice.to_vec()))
    }
}

impl HttpTransport for CurlTransport {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<HttpResponse, NetworkError> {
        Self::validate_https_url(url)?;
        let deadline = Instant::now() + timeout;
        let mut current_url = url.to_owned();
        for hop in 0..=MAX_REDIRECTS {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(NetworkError::Timeout);
            }
            let (http_code, redirect_target, body) =
                self.execute_single(&current_url, max_bytes, remaining)?;
            if (300..400).contains(&http_code) {
                if hop == MAX_REDIRECTS {
                    return Err(NetworkError::Transport(
                        "Exceeded maximum HTTPS redirects".into(),
                    ));
                }
                if redirect_target.is_empty() {
                    return Err(NetworkError::HttpStatus(http_code));
                }
                Self::validate_redirect_url(&redirect_target)?;
                current_url = redirect_target;
                continue;
            }
            if http_code == 404 {
                return Err(NetworkError::NotFound);
            }
            if !(200..300).contains(&http_code) {
                return Err(NetworkError::HttpStatus(http_code));
            }
            return Ok(HttpResponse {
                status: http_code,
                body,
            });
        }
        Err(NetworkError::Transport(
            "Exceeded maximum HTTPS redirects".into(),
        ))
    }
}

/// Deterministic in-memory transport for tests; never touches sockets or subprocesses.
#[derive(Default)]
pub struct MockTransport {
    responses: Mutex<BTreeMap<String, Result<HttpResponse, NetworkError>>>,
    calls: Mutex<Vec<String>>,
}

impl MockTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_ok(&self, url: &str, status: u16, body: impl Into<Vec<u8>>) {
        let Ok(mut guard) = self.responses.lock() else {
            return;
        };
        guard.insert(
            url.to_owned(),
            Ok(HttpResponse {
                status,
                body: body.into(),
            }),
        );
    }

    pub fn insert_err(&self, url: &str, err: NetworkError) {
        if let Ok(mut guard) = self.responses.lock() {
            guard.insert(url.to_owned(), Err(err));
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

impl HttpTransport for MockTransport {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
        _timeout: Duration,
    ) -> Result<HttpResponse, NetworkError> {
        CurlTransport::validate_https_url(url)?;
        self.calls
            .lock()
            .map_err(|_| NetworkError::Transport("MockTransport mutex poisoned".into()))?
            .push(url.to_owned());
        let resp = self
            .responses
            .lock()
            .map_err(|_| NetworkError::Transport("MockTransport mutex poisoned".into()))?
            .get(url)
            .cloned()
            .unwrap_or(Err(NetworkError::NotFound))?;
        if resp.body.len() > max_bytes {
            return Err(NetworkError::TooLarge);
        }
        if resp.status == 404 {
            return Err(NetworkError::NotFound);
        }
        if !(200..300).contains(&resp.status) {
            return Err(NetworkError::HttpStatus(resp.status));
        }
        Ok(resp)
    }

    fn allow_disk_cache(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProtonDbSummary {
    pub tier: String,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default)]
    pub confidence: Option<String>,
    #[serde(default, alias = "trendingTier")]
    pub trending_tier: Option<String>,
    #[serde(default, alias = "bestReportedTier")]
    pub best_reported_tier: Option<String>,
    #[serde(default)]
    pub total: Option<u64>,
}

fn sanitize_label(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed.is_ascii()
        || trimmed
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '<' | '>' | '$'))
    {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn sanitize_protondb_summary(raw: ProtonDbSummary) -> Result<ProtonDbSummary, NetworkError> {
    let tier = sanitize_label(&raw.tier)
        .ok_or_else(|| NetworkError::Parse("Missing or invalid ProtonDB tier".into()))?;
    Ok(ProtonDbSummary {
        tier,
        score: raw
            .score
            .filter(|s| s.is_finite() && *s >= 0.0 && *s <= 1.0),
        confidence: raw.confidence.as_deref().and_then(sanitize_label),
        trending_tier: raw.trending_tier.as_deref().and_then(sanitize_label),
        best_reported_tier: raw.best_reported_tier.as_deref().and_then(sanitize_label),
        total: raw.total,
    })
}

fn parse_protondb_summary(bytes: &[u8]) -> Result<ProtonDbSummary, NetworkError> {
    let raw: ProtonDbSummary = serde_json::from_slice(bytes)
        .map_err(|e| NetworkError::Parse(format!("Invalid ProtonDB JSON: {e}")))?;
    sanitize_protondb_summary(raw)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtonfixStore {
    Steam,
    Egs,
    Gog,
    Amazon,
    Umu,
}

impl ProtonfixStore {
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Steam => "gamefixes-steam",
            Self::Egs => "gamefixes-egs",
            Self::Gog => "gamefixes-gog",
            Self::Amazon => "gamefixes-amazon",
            Self::Umu => "gamefixes-umu",
        }
    }

    pub const fn cache_slug(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Egs => "egs",
            Self::Gog => "gog",
            Self::Amazon => "amazon",
            Self::Umu => "umu",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum UpstreamProtonfixResult {
    Found(ProtonfixSummary),
    NotFound,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum ProtonDbResult {
    Found(ProtonDbSummary),
    NotFound,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OnlineLookupResult {
    pub app_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protondb: Option<ProtonDbResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_protonfix: Option<UpstreamProtonfixResult>,
}

pub fn protondb_summary_url(app_id: u32) -> String {
    format!("https://www.protondb.com/api/v1/reports/summaries/{app_id}.json")
}

pub fn upstream_protonfix_steam_url(app_id: u32) -> String {
    format!(
        "https://raw.githubusercontent.com/Open-Wine-Components/umu-protonfixes/master/gamefixes-steam/{app_id}.py"
    )
}

pub fn upstream_protonfix_fallback_url(app_id: u32) -> String {
    format!(
        "https://raw.githubusercontent.com/Open-Wine-Components/umu-protonfixes/master/gamefixes/{app_id}.py"
    )
}

pub fn validate_protonfix_game_id(
    store: ProtonfixStore,
    game_id: &str,
) -> Result<(), NetworkError> {
    if game_id.is_empty()
        || game_id.len() > 128
        || matches!(game_id, "." | "..")
        || game_id.contains("..")
        || !game_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(NetworkError::InvalidUrl(
            "Invalid umu-protonfixes game identifier".into(),
        ));
    }
    if store == ProtonfixStore::Steam
        && (!game_id.bytes().all(|b| b.is_ascii_digit())
            || game_id.parse::<u32>().ok().is_none_or(|id| id == 0))
    {
        return Err(NetworkError::InvalidUrl(
            "Steam AppID must be a non-zero numeric ID".into(),
        ));
    }
    Ok(())
}

pub fn upstream_protonfix_url(
    store: ProtonfixStore,
    game_id: &str,
) -> Result<String, NetworkError> {
    validate_protonfix_game_id(store, game_id)?;
    Ok(format!(
        "https://raw.githubusercontent.com/Open-Wine-Components/umu-protonfixes/master/{}/{game_id}.py",
        store.dir_name()
    ))
}

pub fn upstream_protonfix_urls(
    store: ProtonfixStore,
    game_id: &str,
) -> Result<Vec<String>, NetworkError> {
    let primary = upstream_protonfix_url(store, game_id)?;
    let mut urls = vec![primary];
    match store {
        ProtonfixStore::Steam => {
            urls.push(format!(
                "https://raw.githubusercontent.com/Open-Wine-Components/umu-protonfixes/master/gamefixes/{game_id}.py"
            ));
        }
        ProtonfixStore::Egs | ProtonfixStore::Gog | ProtonfixStore::Amazon
            if game_id.starts_with("umu-") =>
        {
            urls.push(format!(
                "https://raw.githubusercontent.com/Open-Wine-Components/umu-protonfixes/master/gamefixes-umu/{game_id}.py"
            ));
        }
        ProtonfixStore::Egs
        | ProtonfixStore::Gog
        | ProtonfixStore::Amazon
        | ProtonfixStore::Umu => {}
    }
    Ok(urls)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum CachedProtonDbValue {
    Found(ProtonDbSummary),
    NotFound,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CachedProtonDbRecord {
    schema_version: u32,
    fetched_at_secs: u64,
    entry: CachedProtonDbValue,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum CachedProtonfixValue {
    Found(ProtonfixSummary),
    NotFound,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CachedProtonfixRecord {
    schema_version: u32,
    fetched_at_secs: u64,
    entry: CachedProtonfixValue,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_cache_fresh(fetched_at_secs: u64, now_secs: u64, ttl: Duration) -> bool {
    let ttl_secs = ttl.as_secs();
    if ttl_secs == 0 || fetched_at_secs > now_secs.saturating_add(300) {
        return false;
    }
    now_secs.saturating_sub(fetched_at_secs) < ttl_secs
}

fn protondb_cache_filename(app_id: u32) -> String {
    format!("protondb-steam-{app_id}.json")
}

fn protonfix_cache_filename(store: ProtonfixStore, game_id: &str) -> String {
    if store == ProtonfixStore::Steam && game_id.bytes().all(|b| b.is_ascii_digit()) {
        return format!("protonfixes-steam-{game_id}.json");
    }
    let digest = Sha256::digest(format!("{}:{game_id}", store.cache_slug()).as_bytes());
    let hex: String = digest.iter().take(12).map(|b| format!("{b:02x}")).collect();
    format!("protonfixes-{}-{hex}.json", store.cache_slug())
}

fn read_cache_file_bytes(dir_fd: &OwnedFd, filename: &str) -> Option<Vec<u8>> {
    let fd = openat(
        dir_fd,
        filename,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let st = fstat(&fd).ok()?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
        || st.st_size < 0
        || st.st_size as u64 > MAX_CACHE_ENTRY_BYTES
    {
        return None;
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_CACHE_ENTRY_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_CACHE_ENTRY_BYTES {
        return None;
    }
    Some(bytes)
}

fn enforce_cache_bounds(dir_fd: &OwnedFd, incoming_filename: &str, incoming_bytes: usize) {
    let Ok(entries) = Dir::read_from(dir_fd) else {
        return;
    };
    let mut existing: Vec<(String, u64, i64)> = Vec::new();
    let mut total_bytes: u64 = 0;
    for entry in entries.flatten() {
        let Some(name_str) = entry.file_name().to_str().ok().map(str::to_owned) else {
            continue;
        };
        if !name_str.ends_with(".json") || name_str == incoming_filename {
            continue;
        }
        if dir_entry_kind(dir_fd, &entry) != Some(FileType::RegularFile) {
            continue;
        }
        let Ok(st) = statat(dir_fd, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        let size = u64::try_from(st.st_size).unwrap_or(0);
        total_bytes = total_bytes.saturating_add(size);
        existing.push((name_str, size, st.st_mtime));
    }
    let incoming_len = incoming_bytes as u64;
    if existing.len() < MAX_CACHE_ENTRIES
        && total_bytes.saturating_add(incoming_len) <= MAX_CACHE_TOTAL_BYTES
    {
        return;
    }
    existing.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
    let mut count = existing.len();
    for (name, size, _) in existing {
        if count < MAX_CACHE_ENTRIES
            && total_bytes.saturating_add(incoming_len) <= MAX_CACHE_TOTAL_BYTES
        {
            break;
        }
        if unlinkat(dir_fd, &name, AtFlags::empty()).is_ok() {
            count = count.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(size);
        }
    }
}

fn write_cache_file_bytes(cache_dir: &Path, filename: &str, bytes: &[u8]) {
    if bytes.len() as u64 > MAX_CACHE_ENTRY_BYTES {
        return;
    }
    let Ok(Some(dir_fd)) = open_app_cache_dir(cache_dir, true) else {
        return;
    };
    if flock(&dir_fd, FlockOperation::LockExclusive).is_err() {
        return;
    }
    if let Ok(st) = statat(&dir_fd, filename, AtFlags::SYMLINK_NOFOLLOW)
        && FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
    {
        return;
    }
    enforce_cache_bounds(&dir_fd, filename, bytes.len());
    let _ = atomic::publish(&dir_fd, filename, bytes, true);
}

fn read_cached_protondb(
    cache_dir: &Path,
    app_id: u32,
    now_secs: u64,
    positive_ttl: Duration,
    negative_ttl: Duration,
) -> Option<ProtonDbResult> {
    let dir_fd = open_app_cache_dir(cache_dir, false).ok()??;
    let bytes = read_cache_file_bytes(&dir_fd, &protondb_cache_filename(app_id))?;
    let record: CachedProtonDbRecord = serde_json::from_slice(&bytes).ok()?;
    if record.schema_version != CACHE_SCHEMA_VERSION {
        return None;
    }
    match record.entry {
        CachedProtonDbValue::Found(summary) => {
            if !is_cache_fresh(record.fetched_at_secs, now_secs, positive_ttl) {
                return None;
            }
            let sanitized = sanitize_protondb_summary(summary).ok()?;
            Some(ProtonDbResult::Found(sanitized))
        }
        CachedProtonDbValue::NotFound => {
            if !is_cache_fresh(record.fetched_at_secs, now_secs, negative_ttl) {
                return None;
            }
            Some(ProtonDbResult::NotFound)
        }
    }
}

fn write_cached_protondb(cache_dir: &Path, app_id: u32, now_secs: u64, result: &ProtonDbResult) {
    let entry = match result {
        ProtonDbResult::Found(summary) => CachedProtonDbValue::Found(summary.clone()),
        ProtonDbResult::NotFound => CachedProtonDbValue::NotFound,
        ProtonDbResult::Error(_) => return,
    };
    let record = CachedProtonDbRecord {
        schema_version: CACHE_SCHEMA_VERSION,
        fetched_at_secs: now_secs,
        entry,
    };
    if let Ok(mut bytes) = serde_json::to_vec(&record) {
        bytes.push(b'\n');
        write_cache_file_bytes(cache_dir, &protondb_cache_filename(app_id), &bytes);
    }
}

fn read_cached_protonfix(
    cache_dir: &Path,
    store: ProtonfixStore,
    game_id: &str,
    now_secs: u64,
    positive_ttl: Duration,
    negative_ttl: Duration,
) -> Option<UpstreamProtonfixResult> {
    let dir_fd = open_app_cache_dir(cache_dir, false).ok()??;
    let bytes = read_cache_file_bytes(&dir_fd, &protonfix_cache_filename(store, game_id))?;
    let record: CachedProtonfixRecord = serde_json::from_slice(&bytes).ok()?;
    if record.schema_version != CACHE_SCHEMA_VERSION {
        return None;
    }
    match record.entry {
        CachedProtonfixValue::Found(summary) => {
            if !is_cache_fresh(record.fetched_at_secs, now_secs, positive_ttl) {
                return None;
            }
            Some(UpstreamProtonfixResult::Found(sanitize_summary(&summary)))
        }
        CachedProtonfixValue::NotFound => {
            if !is_cache_fresh(record.fetched_at_secs, now_secs, negative_ttl) {
                return None;
            }
            Some(UpstreamProtonfixResult::NotFound)
        }
    }
}

fn write_cached_protonfix(
    cache_dir: &Path,
    store: ProtonfixStore,
    game_id: &str,
    now_secs: u64,
    result: &UpstreamProtonfixResult,
) {
    let entry = match result {
        UpstreamProtonfixResult::Found(summary) => CachedProtonfixValue::Found(summary.clone()),
        UpstreamProtonfixResult::NotFound => CachedProtonfixValue::NotFound,
        UpstreamProtonfixResult::Error(_) => return,
    };
    let record = CachedProtonfixRecord {
        schema_version: CACHE_SCHEMA_VERSION,
        fetched_at_secs: now_secs,
        entry,
    };
    if let Ok(mut bytes) = serde_json::to_vec(&record) {
        bytes.push(b'\n');
        write_cache_file_bytes(cache_dir, &protonfix_cache_filename(store, game_id), &bytes);
    }
}

pub fn fetch_protondb_summary(transport: &dyn HttpTransport, app_id: u32) -> ProtonDbResult {
    let url = protondb_summary_url(app_id);
    match transport.get(&url, MAX_REMOTE_BYTES, DEFAULT_TIMEOUT) {
        Ok(resp) => match parse_protondb_summary(&resp.body) {
            Ok(summary) => ProtonDbResult::Found(summary),
            Err(err) => ProtonDbResult::Error(err.to_string()),
        },
        Err(NetworkError::NotFound) => ProtonDbResult::NotFound,
        Err(err) => ProtonDbResult::Error(err.to_string()),
    }
}

fn fetch_protondb_summary_with_cache(
    transport: &dyn HttpTransport,
    cache_dir: Option<&Path>,
    app_id: u32,
    now_secs: u64,
    positive_ttl: Duration,
    negative_ttl: Duration,
) -> ProtonDbResult {
    if let Some(dir) = cache_dir
        && let Some(hit) = read_cached_protondb(dir, app_id, now_secs, positive_ttl, negative_ttl)
    {
        return hit;
    }
    let result = fetch_protondb_summary(transport, app_id);
    if let Some(dir) = cache_dir {
        write_cached_protondb(dir, app_id, now_secs, &result);
    }
    result
}

pub fn fetch_upstream_protonfix(
    transport: &dyn HttpTransport,
    app_id: u32,
) -> UpstreamProtonfixResult {
    fetch_upstream_protonfix_for_store(transport, ProtonfixStore::Steam, &app_id.to_string())
}

pub fn fetch_upstream_protonfix_for_store(
    transport: &dyn HttpTransport,
    store: ProtonfixStore,
    game_id: &str,
) -> UpstreamProtonfixResult {
    let urls = match upstream_protonfix_urls(store, game_id) {
        Ok(urls) => urls,
        Err(err) => return UpstreamProtonfixResult::Error(err.to_string()),
    };
    for url in urls {
        match transport.get(&url, MAX_REMOTE_BYTES, DEFAULT_TIMEOUT) {
            Ok(resp) => {
                let text = String::from_utf8_lossy(&resp.body);
                return UpstreamProtonfixResult::Found(parse_protonfix_script(&text));
            }
            Err(NetworkError::NotFound) => continue,
            Err(err) => return UpstreamProtonfixResult::Error(err.to_string()),
        }
    }
    UpstreamProtonfixResult::NotFound
}

fn fetch_upstream_protonfix_with_cache(
    transport: &dyn HttpTransport,
    cache_dir: Option<&Path>,
    store: ProtonfixStore,
    game_id: &str,
    now_secs: u64,
    positive_ttl: Duration,
    negative_ttl: Duration,
) -> UpstreamProtonfixResult {
    if let Err(err) = validate_protonfix_game_id(store, game_id) {
        return UpstreamProtonfixResult::Error(err.to_string());
    }
    if let Some(dir) = cache_dir
        && let Some(hit) =
            read_cached_protonfix(dir, store, game_id, now_secs, positive_ttl, negative_ttl)
    {
        return hit;
    }
    let result = fetch_upstream_protonfix_for_store(transport, store, game_id);
    if let Some(dir) = cache_dir {
        write_cached_protonfix(dir, store, game_id, now_secs, &result);
    }
    result
}

#[derive(Clone, Copy)]
struct CachePolicy {
    now_secs: u64,
    positive_ttl: Duration,
    negative_ttl: Duration,
}

fn lookup_online_internal(
    transport: &dyn HttpTransport,
    cache_dir: Option<&Path>,
    opted_in: bool,
    steam_app_id: Option<u32>,
    protonfix_target: Option<(ProtonfixStore, &str)>,
    policy: CachePolicy,
) -> Result<OnlineLookupResult, NetworkError> {
    if !opted_in {
        return Err(NetworkError::Disabled);
    }
    let valid_app_id = steam_app_id.filter(|&id| id > 0);
    let owned_steam_id = valid_app_id.map(|id| id.to_string());
    let fix_target: Option<(ProtonfixStore, &str)> = match (protonfix_target, &owned_steam_id) {
        (Some((store, id)), _) => Some((store, id)),
        (None, Some(steam_id)) => Some((ProtonfixStore::Steam, steam_id.as_str())),
        (None, None) => None,
    };

    if valid_app_id.is_none() && fix_target.is_none() {
        return Ok(OnlineLookupResult {
            app_id: None,
            note: Some(TITLE_ONLY_NOTE.to_owned()),
            protondb: None,
            upstream_protonfix: None,
        });
    }

    let (protondb, upstream_protonfix) = match (valid_app_id, fix_target) {
        (Some(app_id), Some((store, game_id))) => std::thread::scope(|s| {
            let pdb_handle = s.spawn(|| {
                fetch_protondb_summary_with_cache(
                    transport,
                    cache_dir,
                    app_id,
                    policy.now_secs,
                    policy.positive_ttl,
                    policy.negative_ttl,
                )
            });
            let fix_handle = s.spawn(|| {
                fetch_upstream_protonfix_with_cache(
                    transport,
                    cache_dir,
                    store,
                    game_id,
                    policy.now_secs,
                    policy.positive_ttl,
                    policy.negative_ttl,
                )
            });
            let pdb = pdb_handle
                .join()
                .unwrap_or_else(|_| ProtonDbResult::Error("ProtonDB lookup worker failed".into()));
            let fix = fix_handle.join().unwrap_or_else(|_| {
                UpstreamProtonfixResult::Error("umu-protonfixes lookup worker failed".into())
            });
            (Some(pdb), Some(fix))
        }),
        (Some(app_id), None) => (
            Some(fetch_protondb_summary_with_cache(
                transport,
                cache_dir,
                app_id,
                policy.now_secs,
                policy.positive_ttl,
                policy.negative_ttl,
            )),
            None,
        ),
        (None, Some((store, game_id))) => (
            None,
            Some(fetch_upstream_protonfix_with_cache(
                transport,
                cache_dir,
                store,
                game_id,
                policy.now_secs,
                policy.positive_ttl,
                policy.negative_ttl,
            )),
        ),
        (None, None) => unreachable!(),
    };

    Ok(OnlineLookupResult {
        app_id: valid_app_id,
        note: valid_app_id.is_none().then(|| TITLE_ONLY_NOTE.to_owned()),
        protondb,
        upstream_protonfix,
    })
}

/// Perform opt-in online lookups using an explicit cache directory (for tests or custom callers).
/// Hard guarantee: when `opted_in` is `false`, zero transport calls or cache accesses are executed.
pub fn lookup_online_with_cache_dir(
    transport: &dyn HttpTransport,
    cache_dir: Option<&Path>,
    opted_in: bool,
    steam_app_id: Option<u32>,
    protonfix_target: Option<(ProtonfixStore, &str)>,
) -> Result<OnlineLookupResult, NetworkError> {
    lookup_online_internal(
        transport,
        cache_dir,
        opted_in,
        steam_app_id,
        protonfix_target,
        CachePolicy {
            now_secs: unix_now_secs(),
            positive_ttl: POSITIVE_CACHE_TTL,
            negative_ttl: NEGATIVE_CACHE_TTL,
        },
    )
}

/// Perform opt-in online lookups for a Steam AppID and/or non-Steam `umu-protonfixes` store ID.
/// Hard guarantee: when `opted_in` is `false`, zero transport calls are ever executed.
pub fn lookup_online_for_store(
    transport: &dyn HttpTransport,
    opted_in: bool,
    steam_app_id: Option<u32>,
    protonfix_target: Option<(ProtonfixStore, &str)>,
) -> Result<OnlineLookupResult, NetworkError> {
    let cache_dir = transport
        .allow_disk_cache()
        .then(|| xdg_cache_dir().ok())
        .flatten();
    lookup_online_with_cache_dir(
        transport,
        cache_dir.as_deref(),
        opted_in,
        steam_app_id,
        protonfix_target,
    )
}

/// Perform opt-in online lookups for a game's Steam AppID.
/// Hard guarantee: when `opted_in` is `false`, zero transport calls are ever executed.
pub fn lookup_online(
    transport: &dyn HttpTransport,
    opted_in: bool,
    steam_app_id: Option<u32>,
) -> Result<OnlineLookupResult, NetworkError> {
    lookup_online_for_store(transport, opted_in, steam_app_id, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        sync::{Arc, Barrier},
    };

    #[test]
    fn preferences_default_disabled_and_save_atomically_with_0600() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = load_preferences_from_config_dir(dir.path()).unwrap();
        assert_eq!(
            loaded,
            NetworkPreferences {
                schema_version: 1,
                enabled: false,
            }
        );

        save_preferences_to_config_dir(
            dir.path(),
            &NetworkPreferences {
                schema_version: 1,
                enabled: true,
            },
        )
        .unwrap();
        let path = dir.path().join(gsa_core::TOOL_ID).join("network.json");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let reloaded = load_preferences_from_config_dir(dir.path()).unwrap();
        assert!(reloaded.enabled);
    }

    #[test]
    fn open_app_config_dir_allows_user_owned_0755_and_rejects_group_or_world_writable() {
        let dir = tempfile::tempdir().unwrap();
        let app_dir = dir.path().join(gsa_core::TOOL_ID);
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        save_preferences_to_config_dir(
            dir.path(),
            &NetworkPreferences {
                schema_version: 1,
                enabled: true,
            },
        )
        .unwrap();
        assert!(
            load_preferences_from_config_dir(dir.path())
                .unwrap()
                .enabled
        );

        // Group-writable (0o775) and world-writable (0o757) directories must be rejected.
        for bad_mode in [0o775, 0o757, 0o777] {
            std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(bad_mode)).unwrap();
            assert!(
                matches!(
                    save_preferences_to_config_dir(
                        dir.path(),
                        &NetworkPreferences {
                            schema_version: 1,
                            enabled: false,
                        },
                    ),
                    Err(NetworkError::Config(_))
                ),
                "mode {bad_mode:o} should be rejected"
            );
            assert!(
                matches!(
                    load_preferences_from_config_dir(dir.path()),
                    Err(NetworkError::Config(_))
                ),
                "mode {bad_mode:o} should be rejected on load"
            );
        }
        std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn network_preferences_reject_symlinks_wide_modes_and_hardlinks() {
        let dir = tempfile::tempdir().unwrap();
        let app_dir = dir.path().join(gsa_core::TOOL_ID);
        let prefs_path = app_dir.join("network.json");

        save_preferences_to_config_dir(
            dir.path(),
            &NetworkPreferences {
                schema_version: 1,
                enabled: true,
            },
        )
        .unwrap();

        // Wider file mode (0o644) must be rejected on load, and save must restore 0o600.
        std::fs::set_permissions(&prefs_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            load_preferences_from_config_dir(dir.path()),
            Err(NetworkError::Config(_))
        ));
        save_preferences_to_config_dir(
            dir.path(),
            &NetworkPreferences {
                schema_version: 1,
                enabled: false,
            },
        )
        .unwrap();
        assert_eq!(
            std::fs::metadata(&prefs_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(
            !load_preferences_from_config_dir(dir.path())
                .unwrap()
                .enabled
        );

        // Hard-linked network.json (nlink > 1) must be rejected on load.
        let alias = dir.path().join("hardlink.json");
        std::fs::hard_link(&prefs_path, &alias).unwrap();
        assert!(matches!(
            load_preferences_from_config_dir(dir.path()),
            Err(NetworkError::Config(_))
        ));
        std::fs::remove_file(&alias).unwrap();

        // Symlinked network.json must be rejected on load and save without mutating outside target.
        let outside = dir.path().join("outside.json");
        std::fs::write(&outside, br#"{"schema_version":1,"enabled":true}"#).unwrap();
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::remove_file(&prefs_path).unwrap();
        symlink(&outside, &prefs_path).unwrap();
        assert!(matches!(
            load_preferences_from_config_dir(dir.path()),
            Err(NetworkError::Config(_))
        ));
        assert!(matches!(
            save_preferences_to_config_dir(
                dir.path(),
                &NetworkPreferences {
                    schema_version: 1,
                    enabled: false,
                },
            ),
            Err(NetworkError::Config(_))
        ));
        assert_eq!(
            std::fs::read(&outside).unwrap(),
            br#"{"schema_version":1,"enabled":true}"#
        );

        // Symlinked app config directory must be rejected on load and save.
        let decoy = dir.path().join("decoy");
        std::fs::create_dir_all(&decoy).unwrap();
        std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&app_dir).unwrap();
        symlink(&decoy, &app_dir).unwrap();
        assert!(matches!(
            load_preferences_from_config_dir(dir.path()),
            Err(NetworkError::Config(_))
        ));
        assert!(matches!(
            save_preferences_to_config_dir(
                dir.path(),
                &NetworkPreferences {
                    schema_version: 1,
                    enabled: true,
                },
            ),
            Err(NetworkError::Config(_))
        ));
    }

    #[test]
    fn refuses_all_network_calls_when_not_opted_in() {
        let transport = MockTransport::new();
        transport.insert_ok(
            &protondb_summary_url(1091500),
            200,
            br#"{"tier":"gold","total":42}"#,
        );
        let cache = tempfile::tempdir().unwrap();
        let err = lookup_online_with_cache_dir(
            &transport,
            Some(cache.path()),
            false,
            Some(1091500),
            None,
        )
        .unwrap_err();
        assert_eq!(err, NetworkError::Disabled);
        assert!(transport.calls().is_empty());
        assert!(!cache.path().join(gsa_core::TOOL_ID).exists());
    }

    #[test]
    fn title_only_game_skips_network_and_returns_fallback_note() {
        let transport = MockTransport::new();
        let res = lookup_online(&transport, true, None).unwrap();
        assert!(res.app_id.is_none());
        assert_eq!(res.note.as_deref(), Some(TITLE_ONLY_NOTE));
        assert!(transport.calls().is_empty());
    }

    #[test]
    fn opted_in_lookup_fetches_protondb_and_falls_back_from_gamefixes_steam_to_gamefixes() {
        let transport = MockTransport::new();
        transport.insert_ok(
            &protondb_summary_url(2183900),
            200,
            br#"{"tier":"gold","score":0.78,"confidence":"good","trendingTier":"platinum","bestReportedTier":"platinum","total":150}"#,
        );
        transport.insert_err(
            &upstream_protonfix_steam_url(2183900),
            NetworkError::NotFound,
        );
        transport.insert_ok(
            &upstream_protonfix_fallback_url(2183900),
            200,
            b"def main():\n    util.set_environment('VKD3D_CONFIG', 'descriptor_heap')\n    util.protontricks('vcrun2022')\n",
        );

        let res = lookup_online(&transport, true, Some(2183900)).unwrap();
        assert_eq!(res.app_id, Some(2183900));
        let calls = transport.calls();
        assert_eq!(calls.len(), 3);
        assert!(calls.contains(&protondb_summary_url(2183900)));
        let steam_idx = calls
            .iter()
            .position(|u| u == &upstream_protonfix_steam_url(2183900))
            .unwrap();
        let fallback_idx = calls
            .iter()
            .position(|u| u == &upstream_protonfix_fallback_url(2183900))
            .unwrap();
        assert!(steam_idx < fallback_idx);

        let Some(ProtonDbResult::Found(pdb)) = res.protondb else {
            panic!("expected protondb summary");
        };
        assert_eq!(pdb.tier, "gold");
        assert_eq!(pdb.trending_tier.as_deref(), Some("platinum"));
        assert_eq!(pdb.total, Some(150));

        let Some(UpstreamProtonfixResult::Found(fix)) = res.upstream_protonfix else {
            panic!("expected upstream protonfix");
        };
        assert_eq!(fix.vkd3d_config_tokens, vec!["descriptor_heap"]);
        assert_eq!(fix.protontricks, vec!["vcrun2022"]);
    }

    #[test]
    fn lookup_online_runs_protondb_and_protonfixes_concurrently() {
        struct BarrierTransport {
            barrier: Arc<Barrier>,
        }
        impl HttpTransport for BarrierTransport {
            fn get(
                &self,
                url: &str,
                _max_bytes: usize,
                _timeout: Duration,
            ) -> Result<HttpResponse, NetworkError> {
                // Only succeeds without deadlock if both endpoints run in parallel.
                self.barrier.wait();
                if url.contains("protondb.com") {
                    Ok(HttpResponse {
                        status: 200,
                        body: br#"{"tier":"platinum","total":10}"#.to_vec(),
                    })
                } else {
                    Ok(HttpResponse {
                        status: 200,
                        body: b"def main():\n    util.disable_nvapi()\n".to_vec(),
                    })
                }
            }

            fn allow_disk_cache(&self) -> bool {
                false
            }
        }

        let transport = BarrierTransport {
            barrier: Arc::new(Barrier::new(2)),
        };
        let res = lookup_online(&transport, true, Some(730)).unwrap();
        assert!(matches!(res.protondb, Some(ProtonDbResult::Found(_))));
        assert!(matches!(
            res.upstream_protonfix,
            Some(UpstreamProtonfixResult::Found(_))
        ));
    }

    #[test]
    fn non_steam_umu_protonfixes_stores_resolve_and_reject_traversal_ids() {
        let transport = MockTransport::new();
        let egs_url = upstream_protonfix_url(ProtonfixStore::Egs, "Sugar").unwrap();
        let gog_url = upstream_protonfix_url(ProtonfixStore::Gog, "1207658924").unwrap();
        let amazon_url =
            upstream_protonfix_url(ProtonfixStore::Amazon, "amzn1.adg.product.demo").unwrap();
        let umu_url = upstream_protonfix_url(ProtonfixStore::Umu, "umu-42").unwrap();

        assert!(egs_url.ends_with("/gamefixes-egs/Sugar.py"));
        assert!(gog_url.ends_with("/gamefixes-gog/1207658924.py"));
        assert!(amazon_url.ends_with("/gamefixes-amazon/amzn1.adg.product.demo.py"));
        assert!(umu_url.ends_with("/gamefixes-umu/umu-42.py"));

        for bad in ["", ".", "..", "../secret", "a/b", "id?x=1", "id with space"] {
            assert!(matches!(
                upstream_protonfix_url(ProtonfixStore::Egs, bad),
                Err(NetworkError::InvalidUrl(_))
            ));
        }

        transport.insert_ok(&egs_url, 200, b"def main():\n    util.disable_esync()\n");
        transport.insert_ok(&gog_url, 200, b"def main():\n    util.disable_fsync()\n");
        transport.insert_ok(&amazon_url, 200, b"def main():\n    util.disable_nvapi()\n");
        transport.insert_ok(
            &umu_url,
            200,
            b"def main():\n    util.protontricks('xact')\n",
        );

        let egs_res =
            lookup_online_for_store(&transport, true, None, Some((ProtonfixStore::Egs, "Sugar")))
                .unwrap();
        assert_eq!(egs_res.app_id, None);
        assert!(egs_res.protondb.is_none());
        assert_eq!(egs_res.note.as_deref(), Some(TITLE_ONLY_NOTE));
        assert!(matches!(
            egs_res.upstream_protonfix,
            Some(UpstreamProtonfixResult::Found(ref f)) if f.flags == vec!["disable_esync"]
        ));

        let gog_res =
            fetch_upstream_protonfix_for_store(&transport, ProtonfixStore::Gog, "1207658924");
        assert!(
            matches!(gog_res, UpstreamProtonfixResult::Found(ref f) if f.flags == vec!["disable_fsync"])
        );

        let amz_res = fetch_upstream_protonfix_for_store(
            &transport,
            ProtonfixStore::Amazon,
            "amzn1.adg.product.demo",
        );
        assert!(
            matches!(amz_res, UpstreamProtonfixResult::Found(ref f) if f.flags == vec!["disable_nvapi"])
        );

        let umu_res = fetch_upstream_protonfix_for_store(&transport, ProtonfixStore::Umu, "umu-42");
        assert!(
            matches!(umu_res, UpstreamProtonfixResult::Found(ref f) if f.protontricks == vec!["xact"])
        );
    }

    #[test]
    fn disk_cache_caches_hits_and_404_negatives_expires_ttl_and_skips_errors() {
        let cache = tempfile::tempdir().unwrap();
        let transport = MockTransport::new();
        transport.insert_ok(
            &protondb_summary_url(1091500),
            200,
            br#"{"tier":"gold","total":99}"#,
        );
        // 404 on both steam and fallback for protonfixes -> negative cached!
        transport.insert_err(
            &upstream_protonfix_steam_url(1091500),
            NetworkError::NotFound,
        );
        transport.insert_err(
            &upstream_protonfix_fallback_url(1091500),
            NetworkError::NotFound,
        );

        let r1 = lookup_online_internal(
            &transport,
            Some(cache.path()),
            true,
            Some(1091500),
            None,
            CachePolicy {
                now_secs: 1_700_000_000,
                positive_ttl: Duration::from_secs(3600),
                negative_ttl: Duration::from_secs(600),
            },
        )
        .unwrap();
        assert!(matches!(r1.protondb, Some(ProtonDbResult::Found(_))));
        assert!(matches!(
            r1.upstream_protonfix,
            Some(UpstreamProtonfixResult::NotFound)
        ));
        assert_eq!(transport.calls().len(), 3);

        // Second lookup within TTL -> 0 transport calls (both Found and 404 NotFound served from disk cache).
        let r2 = lookup_online_internal(
            &transport,
            Some(cache.path()),
            true,
            Some(1091500),
            None,
            CachePolicy {
                now_secs: 1_700_000_100,
                positive_ttl: Duration::from_secs(3600),
                negative_ttl: Duration::from_secs(600),
            },
        )
        .unwrap();
        assert_eq!(r2, r1);
        assert_eq!(transport.calls().len(), 3);

        // After 404 negative TTL expires (700s > 600s) but before positive TTL (700s < 3600s),
        // only umu-protonfixes is re-fetched; ProtonDB still comes from cache.
        let r3 = lookup_online_internal(
            &transport,
            Some(cache.path()),
            true,
            Some(1091500),
            None,
            CachePolicy {
                now_secs: 1_700_000_700,
                positive_ttl: Duration::from_secs(3600),
                negative_ttl: Duration::from_secs(600),
            },
        )
        .unwrap();
        assert_eq!(r3, r1);
        assert_eq!(transport.calls().len(), 5);

        // Transient errors must NEVER be cached.
        let err_transport = MockTransport::new();
        err_transport.insert_err(&protondb_summary_url(555), NetworkError::Timeout);
        err_transport.insert_ok(
            &upstream_protonfix_steam_url(555),
            500,
            b"internal server error",
        );
        let e1 = lookup_online_internal(
            &err_transport,
            Some(cache.path()),
            true,
            Some(555),
            None,
            CachePolicy {
                now_secs: 1_700_000_000,
                positive_ttl: Duration::from_secs(3600),
                negative_ttl: Duration::from_secs(600),
            },
        )
        .unwrap();
        assert!(matches!(e1.protondb, Some(ProtonDbResult::Error(_))));
        assert!(matches!(
            e1.upstream_protonfix,
            Some(UpstreamProtonfixResult::Error(_))
        ));
        assert_eq!(err_transport.calls().len(), 2);

        let _e2 = lookup_online_internal(
            &err_transport,
            Some(cache.path()),
            true,
            Some(555),
            None,
            CachePolicy {
                now_secs: 1_700_000_010,
                positive_ttl: Duration::from_secs(3600),
                negative_ttl: Duration::from_secs(600),
            },
        )
        .unwrap();
        assert_eq!(
            err_transport.calls().len(),
            4,
            "transient errors must not be cached"
        );
    }

    #[test]
    fn disk_cache_rejects_symlinks_and_enforces_entry_cap() {
        let cache = tempfile::tempdir().unwrap();
        let cache_app_dir = cache.path().join(gsa_core::TOOL_ID).join("online-cache");
        std::fs::create_dir_all(&cache_app_dir).unwrap();
        std::fs::set_permissions(&cache_app_dir, std::fs::Permissions::from_mode(0o700)).unwrap();

        // Symlinked cache entry must be ignored on read and refused on write.
        let outside = cache.path().join("outside.json");
        std::fs::write(
            &outside,
            r#"{"schema_version":1,"fetched_at_secs":1700000000,"entry":{"kind":"found","value":{"tier":"platinum"}}}"#,
        )
        .unwrap();
        symlink(&outside, cache_app_dir.join("protondb-steam-42.json")).unwrap();
        assert!(
            read_cached_protondb(
                cache.path(),
                42,
                1_700_000_010,
                POSITIVE_CACHE_TTL,
                NEGATIVE_CACHE_TTL
            )
            .is_none()
        );
        write_cached_protondb(cache.path(), 42, 1_700_000_010, &ProtonDbResult::NotFound);
        assert!(
            std::fs::symlink_metadata(cache_app_dir.join("protondb-steam-42.json"))
                .unwrap()
                .file_type()
                .is_symlink()
        );

        // Pre-populate MAX_CACHE_ENTRIES + 5 dummy .json files, then write one real entry -> bounded <= MAX_CACHE_ENTRIES.
        for i in 0..(MAX_CACHE_ENTRIES + 5) {
            std::fs::write(cache_app_dir.join(format!("dummy-{i:04}.json")), b"{}").unwrap();
        }
        write_cached_protondb(cache.path(), 730, 1_700_000_020, &ProtonDbResult::NotFound);
        let remaining_json = std::fs::read_dir(&cache_app_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_type().is_ok_and(|t| t.is_file())
                    && e.file_name().to_string_lossy().ends_with(".json")
            })
            .count();
        assert!(
            remaining_json <= MAX_CACHE_ENTRIES,
            "cache entries ({remaining_json}) exceeded cap {MAX_CACHE_ENTRIES}"
        );
    }

    #[test]
    fn curl_transport_rejects_non_https_urls_without_spawning() {
        let transport = CurlTransport::new();
        assert!(matches!(
            transport.get("http://example.com", 1024, Duration::from_secs(2)),
            Err(NetworkError::InvalidUrl(_))
        ));
        assert!(matches!(
            transport.get("file:///etc/passwd", 1024, Duration::from_secs(2)),
            Err(NetworkError::InvalidUrl(_))
        ));
        assert!(matches!(
            transport.get(
                "https://user@example.com/path",
                1024,
                Duration::from_secs(2)
            ),
            Err(NetworkError::InvalidUrl(_))
        ));
    }

    #[test]
    fn curl_args_pass_q_first_and_redirect_allowlist_enforces_https_hosts() {
        let args = CurlTransport::build_curl_args("https://www.protondb.com/api/x", 10, 65536);
        assert_eq!(args.first().map(String::as_str), Some("-q"));
        assert!(args.windows(2).any(|w| w == ["--proto", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--proto-redir", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--max-redirs", "0"]));

        assert!(
            CurlTransport::validate_redirect_url("https://objects.githubusercontent.com/a/b")
                .is_ok()
        );
        assert!(CurlTransport::validate_redirect_url("https://protondb.com/app/730").is_ok());
        assert!(matches!(
            CurlTransport::validate_redirect_url("https://evil.example.com/payload"),
            Err(NetworkError::InvalidUrl(_))
        ));
        assert!(matches!(
            CurlTransport::validate_redirect_url("http://www.protondb.com/app/730"),
            Err(NetworkError::InvalidUrl(_))
        ));
        assert!(matches!(
            CurlTransport::validate_redirect_url("https://www.protondb.com@evil.com/x"),
            Err(NetworkError::InvalidUrl(_))
        ));

        let (body, code, redir) = CurlTransport::parse_curl_write_out(
            b"{\"tier\":\"gold\"}\n200\nhttps://www.protondb.com/next",
        )
        .unwrap();
        assert_eq!(body, br#"{"tier":"gold"}"#);
        assert_eq!(code, 200);
        assert_eq!(redir, "https://www.protondb.com/next");
    }

    #[test]
    fn child_drop_guard_kills_and_reaps_child_on_drop() {
        let child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let guard = ChildDropGuard(Some(child));
        drop(guard);
        // After ChildDropGuard::drop, the process must be reaped (not a zombie or running).
        let proc_dir = format!("/proc/{pid}");
        assert!(
            !Path::new(&proc_dir).exists(),
            "child {pid} should be reaped on guard drop"
        );
    }
}
