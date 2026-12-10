//! Strictly opt-in network lookups for upstream `umu-protonfixes` and ProtonDB summaries.
//! Zero network requests or `curl` invocations ever occur unless explicitly opted in.
use crate::{
    collection::{ProtonfixSummary, protonfixes::parse_protonfix_script},
    storage::atomic,
};
use rustix::{
    fd::OwnedFd,
    fs::{Mode, OFlags, mkdirat, open, openat},
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    fs::{DirBuilder, File},
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::Duration,
};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_PREFS_BYTES: u64 = 4096;
pub const MAX_REMOTE_BYTES: usize = 64 * 1024;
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
    if !config.is_absolute() {
        return Err(NetworkError::Config(
            "XDG_CONFIG_HOME / HOME must be absolute".into(),
        ));
    }
    Ok(config)
}

fn open_app_config_dir(config_dir: &Path, create: bool) -> Result<Option<OwnedFd>, NetworkError> {
    if !config_dir.is_absolute() {
        return Err(NetworkError::Config(
            "Config directory path must be absolute".into(),
        ));
    }
    if create {
        DirBuilder::new()
            .recursive(true)
            .create(config_dir)
            .map_err(|_| NetworkError::Config("Cannot create config directory".into()))?;
    }
    let base_fd = match open(
        config_dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) if !create => return Ok(None),
        Err(_) => {
            return Err(NetworkError::Config(
                "Cannot open config base directory".into(),
            ));
        }
    };
    if create
        && let Err(e) = mkdirat(&base_fd, crate::TOOL_ID, Mode::RWXU)
        && e != Errno::EXIST
    {
        return Err(NetworkError::Config(
            "Cannot create application config directory".into(),
        ));
    }
    let app_fd = match openat(
        &base_fd,
        crate::TOOL_ID,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) if !create => return Ok(None),
        Err(_) => {
            return Err(NetworkError::Config(
                "Application config directory is unsafe or unavailable".into(),
            ));
        }
    };
    let meta = File::from(
        app_fd
            .try_clone()
            .map_err(|_| NetworkError::Config("Cannot inspect config directory".into()))?,
    )
    .metadata()
    .map_err(|_| NetworkError::Config("Cannot stat config directory".into()))?;
    if create && meta.mode() & 0o077 != 0 {
        return Err(NetworkError::Config(
            "Application config directory must be private (mode 0700)".into(),
        ));
    }
    Ok(Some(app_fd))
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
    let file = File::from(file_fd);
    let meta = file
        .metadata()
        .map_err(|_| NetworkError::Config("Cannot stat network.json".into()))?;
    if !meta.is_file() {
        return Err(NetworkError::Config(
            "network.json is not a regular file".into(),
        ));
    }
    if meta.len() > MAX_PREFS_BYTES {
        return Err(NetworkError::Config(
            "network.json exceeds size limit".into(),
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_PREFS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NetworkError::Config("Cannot read network.json".into()))?;
    if bytes.len() as u64 > MAX_PREFS_BYTES {
        return Err(NetworkError::Config(
            "network.json exceeds size limit".into(),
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
    let app_fd = open_app_config_dir(config_dir, true)?
        .ok_or_else(|| NetworkError::Config("Config directory unavailable".into()))?;
    let mut bytes = serde_json::to_vec_pretty(&normalized)
        .map_err(|_| NetworkError::Config("Cannot serialize network preferences".into()))?;
    bytes.push(b'\n');
    atomic::publish(&app_fd, "network.json", &bytes, true)
        .map_err(|e| NetworkError::Config(e.to_owned()))?;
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
}

#[derive(Clone, Debug, Default)]
pub struct CurlTransport;

impl CurlTransport {
    pub fn new() -> Self {
        Self
    }

    fn resolve_curl() -> &'static str {
        if Path::new("/usr/bin/curl").is_file() {
            "/usr/bin/curl"
        } else {
            "curl"
        }
    }

    fn validate_https_url(url: &str) -> Result<(), NetworkError> {
        if url.is_empty()
            || url.len() > 2048
            || !url.starts_with("https://")
            || url
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        {
            return Err(NetworkError::InvalidUrl(
                "URL must be a valid non-whitespace https:// URL".into(),
            ));
        }
        Ok(())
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
        let secs = timeout.as_secs().max(1);
        let mut child = Command::new(Self::resolve_curl())
            .args([
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--tlsv1.2",
                "--max-redirs",
                "3",
                "--silent",
                "--show-error",
                "--location",
                "--max-time",
                &secs.to_string(),
                "--max-filesize",
                &max_bytes.to_string(),
                "--write-out",
                "\n%{http_code}",
                "--",
                url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| NetworkError::Transport(format!("Failed to start curl: {e}")))?;

        let mut stdout_buf = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            stdout
                .take(max_bytes as u64 + 128)
                .read_to_end(&mut stdout_buf)
                .map_err(|e| NetworkError::Transport(format!("Failed reading curl output: {e}")))?;
        }
        let mut stderr_buf = Vec::new();
        if let Some(stderr) = child.stderr.take() {
            let _ = stderr.take(1024).read_to_end(&mut stderr_buf);
        }
        let status = child
            .wait()
            .map_err(|e| NetworkError::Transport(format!("Failed waiting for curl: {e}")))?;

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

        if stdout_buf.len() >= max_bytes + 128 {
            return Err(NetworkError::TooLarge);
        }
        let Some(split_pos) = stdout_buf.iter().rposition(|&b| b == b'\n') else {
            return Err(NetworkError::Parse(
                "Missing trailing HTTP status code from curl".into(),
            ));
        };
        let body = stdout_buf[..split_pos].to_vec();
        if body.len() > max_bytes {
            return Err(NetworkError::TooLarge);
        }
        let code_str = std::str::from_utf8(&stdout_buf[split_pos + 1..])
            .map_err(|_| NetworkError::Parse("Invalid UTF-8 in HTTP status code".into()))?
            .trim();
        let http_code: u16 = code_str
            .parse()
            .map_err(|_| NetworkError::Parse(format!("Invalid HTTP status code: {code_str}")))?;

        if http_code == 404 {
            return Err(NetworkError::NotFound);
        }
        if !(200..300).contains(&http_code) {
            return Err(NetworkError::HttpStatus(http_code));
        }

        Ok(HttpResponse {
            status: http_code,
            body,
        })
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
        self.responses.lock().unwrap().insert(
            url.to_owned(),
            Ok(HttpResponse {
                status,
                body: body.into(),
            }),
        );
    }

    pub fn insert_err(&self, url: &str, err: NetworkError) {
        self.responses
            .lock()
            .unwrap()
            .insert(url.to_owned(), Err(err));
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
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
        self.calls.lock().unwrap().push(url.to_owned());
        let resp = self
            .responses
            .lock()
            .unwrap()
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

fn parse_protondb_summary(bytes: &[u8]) -> Result<ProtonDbSummary, NetworkError> {
    let raw: ProtonDbSummary = serde_json::from_slice(bytes)
        .map_err(|e| NetworkError::Parse(format!("Invalid ProtonDB JSON: {e}")))?;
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

pub fn fetch_upstream_protonfix(
    transport: &dyn HttpTransport,
    app_id: u32,
) -> UpstreamProtonfixResult {
    let primary = upstream_protonfix_steam_url(app_id);
    let resp = match transport.get(&primary, MAX_REMOTE_BYTES, DEFAULT_TIMEOUT) {
        Ok(resp) => resp,
        Err(NetworkError::NotFound) => {
            let fallback = upstream_protonfix_fallback_url(app_id);
            match transport.get(&fallback, MAX_REMOTE_BYTES, DEFAULT_TIMEOUT) {
                Ok(resp) => resp,
                Err(NetworkError::NotFound) => return UpstreamProtonfixResult::NotFound,
                Err(err) => return UpstreamProtonfixResult::Error(err.to_string()),
            }
        }
        Err(err) => return UpstreamProtonfixResult::Error(err.to_string()),
    };
    let text = String::from_utf8_lossy(&resp.body);
    UpstreamProtonfixResult::Found(parse_protonfix_script(&text))
}

/// Perform opt-in online lookups for a game's Steam AppID.
/// Hard guarantee: when `opted_in` is `false`, zero transport calls are ever executed.
pub fn lookup_online(
    transport: &dyn HttpTransport,
    opted_in: bool,
    steam_app_id: Option<u32>,
) -> Result<OnlineLookupResult, NetworkError> {
    if !opted_in {
        return Err(NetworkError::Disabled);
    }
    let Some(app_id) = steam_app_id.filter(|&id| id > 0) else {
        return Ok(OnlineLookupResult {
            app_id: None,
            note: Some(TITLE_ONLY_NOTE.to_owned()),
            protondb: None,
            upstream_protonfix: None,
        });
    };

    let protondb = fetch_protondb_summary(transport, app_id);
    let upstream_protonfix = fetch_upstream_protonfix(transport, app_id);
    Ok(OnlineLookupResult {
        app_id: Some(app_id),
        note: None,
        protondb: Some(protondb),
        upstream_protonfix: Some(upstream_protonfix),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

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
        let path = dir.path().join(crate::TOOL_ID).join("network.json");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let reloaded = load_preferences_from_config_dir(dir.path()).unwrap();
        assert!(reloaded.enabled);
    }

    #[test]
    fn refuses_all_network_calls_when_not_opted_in() {
        let transport = MockTransport::new();
        transport.insert_ok(
            &protondb_summary_url(1091500),
            200,
            br#"{"tier":"gold","total":42}"#,
        );
        let err = lookup_online(&transport, false, Some(1091500)).unwrap_err();
        assert_eq!(err, NetworkError::Disabled);
        assert!(transport.calls().is_empty());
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
        assert_eq!(
            transport.calls(),
            vec![
                protondb_summary_url(2183900),
                upstream_protonfix_steam_url(2183900),
                upstream_protonfix_fallback_url(2183900),
            ]
        );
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
    }
}
