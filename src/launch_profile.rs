//! Shared, allowlisted cascading launch profiles (`global.json` -> `games/<key>.json`)
//! used by `gsa-run`, read-only collection, workspace apply plans, and the desktop UI.
use crate::{
    advice,
    collection::{graphics_config, nvapi, proton_config},
    guard::physical_syntax,
    storage::atomic,
};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, CWD, Dir, FileType, FlockOperation, Mode, OFlags, flock, fstat, mkdirat, openat,
        statat, unlinkat,
    },
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Component, Path, PathBuf},
};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_PROFILE_BYTES: u64 = 64 * 1024;
const MAX_ENV_ENTRIES: usize = 64;
const MAX_UNSET_ENTRIES: usize = 64;
const MAX_VALUE_BYTES: usize = 512;

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GsaWrapper {
    GamePerformance,
    Gamemode,
}

impl GsaWrapper {
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::GamePerformance => "game-performance",
            Self::Gamemode => "gamemoderun",
        }
    }

    pub const fn host_path(self) -> &'static str {
        match self {
            Self::GamePerformance => "/usr/bin/game-performance",
            Self::Gamemode => "/usr/bin/gamemoderun",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "game-performance" => Some(Self::GamePerformance),
            "gamemoderun" => Some(Self::Gamemode),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProfileScope {
    Global,
    PerGame,
}

impl ProfileScope {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Global => "All games (global)",
            Self::PerGame => "This game only",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GsaLaunchProfile {
    pub schema_version: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unset: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrappers: Vec<GsaWrapper>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub disable_wrappers: BTreeSet<GsaWrapper>,
}

impl Default for GsaLaunchProfile {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl GsaLaunchProfile {
    pub fn new_empty() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: true,
            env: BTreeMap::new(),
            unset: BTreeSet::new(),
            wrappers: Vec::new(),
            disable_wrappers: BTreeSet::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.env.is_empty()
            && self.unset.is_empty()
            && self.wrappers.is_empty()
            && self.disable_wrappers.is_empty()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "Unsupported GSA launch profile schema_version {} (expected {SCHEMA_VERSION}).",
                self.schema_version
            ));
        }
        if self.env.len() > MAX_ENV_ENTRIES {
            return Err(format!(
                "GSA launch profile exceeds maximum of {MAX_ENV_ENTRIES} environment entries."
            ));
        }
        if self.unset.len() > MAX_UNSET_ENTRIES {
            return Err(format!(
                "GSA launch profile exceeds maximum of {MAX_UNSET_ENTRIES} unset entries."
            ));
        }
        if self.wrappers.len() > 8 {
            return Err("GSA launch profile exceeds maximum wrapper count.".into());
        }
        for (key, value) in &self.env {
            if !is_allowed_env_key(key) {
                return Err(format!(
                    "Disallowed environment variable in GSA launch profile: {key}"
                ));
            }
            validate_env_value(key, value)?;
        }
        for key in &self.unset {
            if !is_allowed_env_key(key) {
                return Err(format!(
                    "Disallowed unset variable in GSA launch profile: {key}"
                ));
            }
        }
        let mut seen_wrappers = BTreeSet::new();
        for w in &self.wrappers {
            if !seen_wrappers.insert(*w) {
                return Err(format!(
                    "Duplicate wrapper in GSA launch profile: {}",
                    w.binary_name()
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedEnvEntry {
    pub value: String,
    pub scope: ProfileScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedWrapper {
    pub wrapper: GsaWrapper,
    pub scope: ProfileScope,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectiveGsaProfile {
    pub env: BTreeMap<String, ResolvedEnvEntry>,
    pub unset: BTreeSet<String>,
    pub wrappers: Vec<ResolvedWrapper>,
    pub disable_wrappers: BTreeSet<GsaWrapper>,
}

/// Closed allowlist of environment variables GSA launch profiles are permitted to set or unset.
/// Explicitly excludes dynamic-loader, PATH, shell, private-path, and arbitrary DLL override keys.
pub fn is_allowed_env_key(key: &str) -> bool {
    if key.is_empty()
        || key.len() > 128
        || key.as_bytes()[0].is_ascii_digit()
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return false;
    }
    if matches!(
        key,
        "WINEDLLOVERRIDES"
            | "VKD3D_FILTER_DEVICE_NAME"
            | "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "PATH"
            | "WINEPREFIX"
            | "PROTONPATH"
    ) {
        return false;
    }
    if let Some(gkey) = graphics_config::Key::from_name(key) {
        return !gkey.private_path();
    }
    proton_config::Key::from_name(key).is_some()
        || advice::is_key(key)
        || nvapi::is_key(key)
        || matches!(
            key,
            "MANGOHUD" | "MANGOHUD_DLSYM" | "ENABLE_VKBASALT" | "MESA_VK_WSI_PRESENT_MODE"
        )
}

pub fn validate_env_value(key: &str, value: &str) -> Result<(), String> {
    if value.len() > MAX_VALUE_BYTES || value.chars().any(|ch| ch.is_control() || ch == '\0') {
        return Err(format!(
            "Invalid value for environment variable {key} in GSA launch profile."
        ));
    }
    Ok(())
}

/// Validate a safe single-component game profile ID (matching GSA's `game.key` format).
pub fn validate_profile_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || id.eq_ignore_ascii_case("global")
        || id.starts_with('.')
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("Invalid GSA game profile ID.".into());
    }
    Ok(())
}

/// Parse and strictly validate profile JSON bytes. Fails closed on any schema, size, or allowlist violation.
pub fn parse_profile_bytes(bytes: &[u8]) -> Result<GsaLaunchProfile, String> {
    if bytes.len() as u64 > MAX_PROFILE_BYTES {
        return Err(format!(
            "GSA launch profile exceeds {MAX_PROFILE_BYTES}-byte safety limit."
        ));
    }
    let profile: GsaLaunchProfile = serde_json::from_slice(bytes)
        .map_err(|err| format!("Malformed GSA launch profile JSON: {err}"))?;
    profile.validate()?;
    Ok(profile)
}

/// Merge an optional Global profile and an optional Per-Game override profile with deterministic
/// Global -> Per-Game inheritance and per-game `unset` / `disable_wrappers` opt-out.
pub fn resolve(
    global: Option<&GsaLaunchProfile>,
    per_game: Option<&GsaLaunchProfile>,
) -> EffectiveGsaProfile {
    let mut eff = EffectiveGsaProfile::default();

    if let Some(g) = global.filter(|p| p.enabled) {
        for key in &g.unset {
            eff.env.remove(key);
            eff.unset.insert(key.clone());
        }
        for (key, value) in &g.env {
            eff.unset.remove(key);
            eff.env.insert(
                key.clone(),
                ResolvedEnvEntry {
                    value: value.clone(),
                    scope: ProfileScope::Global,
                },
            );
        }
        for w in &g.disable_wrappers {
            eff.disable_wrappers.insert(*w);
        }
        for w in &g.wrappers {
            if !eff.disable_wrappers.contains(w)
                && !eff.wrappers.iter().any(|existing| existing.wrapper == *w)
            {
                eff.wrappers.push(ResolvedWrapper {
                    wrapper: *w,
                    scope: ProfileScope::Global,
                });
            }
        }
    }

    if let Some(pg) = per_game.filter(|p| p.enabled) {
        for key in &pg.unset {
            eff.env.remove(key);
            eff.unset.insert(key.clone());
        }
        for (key, value) in &pg.env {
            eff.unset.remove(key);
            eff.env.insert(
                key.clone(),
                ResolvedEnvEntry {
                    value: value.clone(),
                    scope: ProfileScope::PerGame,
                },
            );
        }
        for w in &pg.disable_wrappers {
            eff.wrappers.retain(|existing| existing.wrapper != *w);
            eff.disable_wrappers.insert(*w);
        }
        for w in &pg.wrappers {
            eff.disable_wrappers.remove(w);
            if let Some(existing) = eff.wrappers.iter_mut().find(|e| e.wrapper == *w) {
                existing.scope = ProfileScope::PerGame;
            } else {
                eff.wrappers.push(ResolvedWrapper {
                    wrapper: *w,
                    scope: ProfileScope::PerGame,
                });
            }
        }
    }

    eff
}

/// Resolve the cleanest command token for `gsa-run`: bare `"gsa-run"` when found as an
/// executable on `$PATH`, falling back to `$HOME/.local/bin/gsa-run` otherwise.
pub fn resolve_gsa_run_command() -> String {
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join("gsa-run");
            if is_executable_file(&candidate) {
                return "gsa-run".into();
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
        let local_bin = PathBuf::from(home).join(".local/bin/gsa-run");
        if physical_syntax(&local_bin) {
            return local_bin.to_string_lossy().into_owned();
        }
    }
    "gsa-run".into()
}

fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct GsaProfileStore {
    root: PathBuf,
}

impl GsaProfileStore {
    pub fn from_environment() -> Result<Self, String> {
        let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => PathBuf::from(
                std::env::var_os("HOME").ok_or("HOME or XDG_CONFIG_HOME is required")?,
            )
            .join(".config"),
        };
        if !physical_syntax(&base) {
            return Err("XDG_CONFIG_HOME/HOME must be an absolute path without traversal.".into());
        }
        Ok(Self {
            root: base.join(crate::TOOL_ID).join("launch"),
        })
    }

    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn global_path(&self) -> PathBuf {
        self.root.join("global.json")
    }

    pub fn game_path(&self, id: &str) -> Result<PathBuf, String> {
        validate_profile_id(id)?;
        Ok(self.root.join("games").join(format!("{id}.json")))
    }

    pub fn load_global(&self) -> Result<Option<GsaLaunchProfile>, String> {
        read_profile_file(&self.root, "global.json")
    }

    pub fn load_game(&self, id: &str) -> Result<Option<GsaLaunchProfile>, String> {
        validate_profile_id(id)?;
        read_profile_file(&self.root.join("games"), &format!("{id}.json"))
    }

    pub fn load_effective(&self, game_id: Option<&str>) -> Result<EffectiveGsaProfile, String> {
        let global = self.load_global()?;
        let per_game = match game_id {
            Some(id) => self.load_game(id)?,
            None => None,
        };
        Ok(resolve(global.as_ref(), per_game.as_ref()))
    }

    pub fn save_global(&self, profile: &GsaLaunchProfile) -> Result<Option<PathBuf>, String> {
        profile.validate()?;
        write_profile_file(&self.root, "global.json", profile)
    }

    pub fn save_game(
        &self,
        id: &str,
        profile: &GsaLaunchProfile,
    ) -> Result<Option<PathBuf>, String> {
        validate_profile_id(id)?;
        profile.validate()?;
        write_profile_file(&self.root.join("games"), &format!("{id}.json"), profile)
    }

    pub fn delete_global(&self) -> Result<bool, String> {
        delete_profile_file(&self.root, "global.json")
    }

    pub fn delete_game(&self, id: &str) -> Result<bool, String> {
        validate_profile_id(id)?;
        delete_profile_file(&self.root.join("games"), &format!("{id}.json"))
    }

    pub fn list_games(&self) -> Result<Vec<String>, String> {
        let games_dir = self.root.join("games");
        let dir_fd = match open_dir_pinned(&games_dir, false) {
            Ok(fd) => fd,
            Err(OpenDirErr::Missing) => return Ok(Vec::new()),
            Err(OpenDirErr::Error(msg)) => return Err(msg),
        };
        let entries = Dir::read_from(&dir_fd)
            .map_err(|e| format!("Could not list GSA game profiles: {e}"))?;
        let mut ids = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|e| format!("Could not read GSA game profile directory: {e}"))?;
            if entry.file_type() != FileType::RegularFile {
                continue;
            }
            if let Some(stem) = entry
                .file_name()
                .to_str()
                .ok()
                .and_then(|name| name.strip_suffix(".json"))
                && validate_profile_id(stem).is_ok()
            {
                ids.push(stem.to_owned());
            }
        }
        ids.sort();
        Ok(ids)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyOperation {
    SetEnv { key: String, value: String },
    RemoveEnv { key: String },
    EnableWrapper { wrapper: GsaWrapper },
    DisableWrapper { wrapper: GsaWrapper },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GsaApplyPlan {
    pub global_path: Option<PathBuf>,
    pub global_profile: Option<GsaLaunchProfile>,
    pub global_changes: Vec<String>,
    pub game_id: Option<String>,
    pub game_path: Option<PathBuf>,
    pub game_profile: Option<GsaLaunchProfile>,
    pub game_changes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GsaApplyOutcome {
    pub written_files: Vec<PathBuf>,
    pub backup_files: Vec<PathBuf>,
}

/// Build an explicit apply plan by loading the current `global.json` and `games/<game_id>.json`
/// and applying the selected operations without duplicating global settings into per-game files.
pub fn build_apply_plan(
    store: &GsaProfileStore,
    game_id: &str,
    global_ops: &[ApplyOperation],
    per_game_ops: &[ApplyOperation],
) -> Result<GsaApplyPlan, String> {
    validate_profile_id(game_id)?;
    if global_ops.is_empty() && per_game_ops.is_empty() {
        return Err("Select at least one setting to apply.".into());
    }

    let mut global_changes = Vec::new();
    let (global_path, global_profile) = if !global_ops.is_empty() {
        let mut profile = store.load_global()?.unwrap_or_default();
        profile.enabled = true;
        apply_ops_to_profile(
            &mut profile,
            global_ops,
            ProfileScope::Global,
            &mut global_changes,
        )?;
        profile.validate()?;
        (Some(store.global_path()), Some(profile))
    } else {
        (None, None)
    };

    let mut game_changes = Vec::new();
    let (game_path, game_profile) = if !per_game_ops.is_empty() {
        let mut profile = store.load_game(game_id)?.unwrap_or_default();
        profile.enabled = true;
        apply_ops_to_profile(
            &mut profile,
            per_game_ops,
            ProfileScope::PerGame,
            &mut game_changes,
        )?;
        profile.validate()?;
        (Some(store.game_path(game_id)?), Some(profile))
    } else {
        (None, None)
    };

    Ok(GsaApplyPlan {
        global_path,
        global_profile,
        global_changes,
        game_id: (!per_game_ops.is_empty()).then(|| game_id.to_owned()),
        game_path,
        game_profile,
        game_changes,
    })
}

fn apply_ops_to_profile(
    profile: &mut GsaLaunchProfile,
    ops: &[ApplyOperation],
    scope: ProfileScope,
    summary: &mut Vec<String>,
) -> Result<(), String> {
    for op in ops {
        match op {
            ApplyOperation::SetEnv { key, value } => {
                if !is_allowed_env_key(key) {
                    return Err(format!("Refusing disallowed variable: {key}"));
                }
                validate_env_value(key, value)?;
                profile.unset.remove(key);
                profile.env.insert(key.clone(), value.clone());
                summary.push(format!("  + {key}={value}"));
            }
            ApplyOperation::RemoveEnv { key } => {
                if !is_allowed_env_key(key) {
                    return Err(format!("Refusing disallowed variable: {key}"));
                }
                profile.env.remove(key);
                if scope == ProfileScope::PerGame {
                    profile.unset.insert(key.clone());
                    summary.push(format!(
                        "  - unset {key} (overrides Global / outer wrappers)"
                    ));
                } else {
                    profile.unset.remove(key);
                    summary.push(format!("  - remove {key}"));
                }
            }
            ApplyOperation::EnableWrapper { wrapper } => {
                profile.disable_wrappers.remove(wrapper);
                if !profile.wrappers.contains(wrapper) {
                    profile.wrappers.push(*wrapper);
                }
                summary.push(format!("  + wrapper {}", wrapper.binary_name()));
            }
            ApplyOperation::DisableWrapper { wrapper } => {
                profile.wrappers.retain(|w| w != wrapper);
                if scope == ProfileScope::PerGame {
                    profile.disable_wrappers.insert(*wrapper);
                    summary.push(format!(
                        "  - disable wrapper {} (for this game)",
                        wrapper.binary_name()
                    ));
                } else {
                    summary.push(format!("  - remove wrapper {}", wrapper.binary_name()));
                }
            }
        }
    }
    Ok(())
}

pub fn preview_apply_plan(plan: &GsaApplyPlan) -> String {
    let mut blocks = Vec::new();
    if let Some(path) = &plan.global_path {
        let mut lines = vec![format!("Global profile: {}", display_compact_path(path))];
        lines.extend(plan.global_changes.iter().cloned());
        blocks.push(lines.join("\n"));
    }
    if let Some(path) = &plan.game_path {
        let mut lines = vec![format!("Per-game profile: {}", display_compact_path(path))];
        lines.extend(plan.game_changes.iter().cloned());
        blocks.push(lines.join("\n"));
    }
    blocks.join("\n\n")
}

pub fn apply_plan(store: &GsaProfileStore, plan: &GsaApplyPlan) -> Result<GsaApplyOutcome, String> {
    let mut written_files = Vec::new();
    let mut backup_files = Vec::new();
    if let (Some(path), Some(profile)) = (&plan.global_path, &plan.global_profile) {
        if let Some(bak) = store.save_global(profile)? {
            backup_files.push(bak);
        }
        written_files.push(path.clone());
    }
    if let (Some(id), Some(path), Some(profile)) =
        (&plan.game_id, &plan.game_path, &plan.game_profile)
    {
        if let Some(bak) = store.save_game(id, profile)? {
            backup_files.push(bak);
        }
        written_files.push(path.clone());
    }
    Ok(GsaApplyOutcome {
        written_files,
        backup_files,
    })
}

pub fn display_compact_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rel) = path.strip_prefix(&home)
    {
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

enum OpenDirErr {
    Missing,
    Error(String),
}

fn open_dir_pinned(path: &Path, create: bool) -> Result<OwnedFd, OpenDirErr> {
    if !physical_syntax(path) {
        return Err(OpenDirErr::Error(
            "Invalid GSA launch profile directory path.".into(),
        ));
    }
    let mut dir_fd = openat(
        CWD,
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| OpenDirErr::Error(format!("Could not open filesystem root: {e}")))?;

    for comp in path.components() {
        let Component::Normal(segment) = comp else {
            continue;
        };
        let open_flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        match openat(&dir_fd, segment, open_flags, Mode::empty()) {
            Ok(next) => dir_fd = next,
            Err(Errno::NOENT) if !create => return Err(OpenDirErr::Missing),
            Err(Errno::NOENT) => {
                match mkdirat(&dir_fd, segment, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(err) => {
                        return Err(OpenDirErr::Error(format!(
                            "Could not create GSA launch profile folder: {err}"
                        )));
                    }
                }
                dir_fd = openat(&dir_fd, segment, open_flags, Mode::empty()).map_err(|err| {
                    if matches!(err, Errno::LOOP | Errno::NOTDIR) {
                        OpenDirErr::Error(
                            "Refusing to follow symlink or non-directory in GSA profile path."
                                .into(),
                        )
                    } else {
                        OpenDirErr::Error(format!(
                            "Could not open GSA launch profile folder: {err}"
                        ))
                    }
                })?;
            }
            Err(Errno::LOOP | Errno::NOTDIR) => {
                return Err(OpenDirErr::Error(
                    "Refusing to follow symlink or non-directory in GSA profile path.".into(),
                ));
            }
            Err(err) => {
                return Err(OpenDirErr::Error(format!(
                    "Could not open GSA launch profile folder: {err}"
                )));
            }
        }
    }
    Ok(dir_fd)
}

fn read_profile_file(dir: &Path, filename: &str) -> Result<Option<GsaLaunchProfile>, String> {
    let dir_fd = match open_dir_pinned(dir, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(None),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    let fd = match openat(
        &dir_fd,
        filename,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => {
            return Err(format!(
                "Refusing to read symlinked GSA launch profile: {filename}"
            ));
        }
        Err(err) => {
            return Err(format!(
                "Could not open GSA launch profile {filename}: {err}"
            ));
        }
    };
    let st =
        fstat(&fd).map_err(|e| format!("Could not stat GSA launch profile {filename}: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(format!(
            "Refusing to read non-regular GSA launch profile: {filename}"
        ));
    }
    let mut buf = Vec::new();
    File::from(fd)
        .take(MAX_PROFILE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read GSA launch profile {filename}: {e}"))?;
    if buf.len() as u64 > MAX_PROFILE_BYTES {
        return Err(format!(
            "GSA launch profile {filename} exceeds {MAX_PROFILE_BYTES}-byte safety limit."
        ));
    }
    Ok(Some(parse_profile_bytes(&buf)?))
}

fn write_profile_file(
    dir: &Path,
    filename: &str,
    profile: &GsaLaunchProfile,
) -> Result<Option<PathBuf>, String> {
    let dir_fd = open_dir_pinned(dir, true).map_err(|err| match err {
        OpenDirErr::Missing => "GSA profile directory missing.".into(),
        OpenDirErr::Error(msg) => msg,
    })?;
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock GSA profile directory: {e}"))?;

    let existing_bytes = match openat(
        &dir_fd,
        filename,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let st = fstat(&fd).map_err(|e| format!("Could not stat existing profile: {e}"))?;
            if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
                return Err("Refusing to overwrite symlink or non-regular GSA profile.".into());
            }
            let mut buf = Vec::new();
            File::from(fd)
                .take(MAX_PROFILE_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not read existing GSA profile: {e}"))?;
            Some(buf)
        }
        Err(Errno::NOENT) => None,
        Err(Errno::LOOP) => {
            return Err("Refusing to overwrite symlinked GSA launch profile.".into());
        }
        Err(err) => {
            return Err(format!("Could not inspect existing GSA profile: {err}"));
        }
    };

    let mut serialized = serde_json::to_string_pretty(profile)
        .map_err(|e| format!("Could not encode GSA launch profile: {e}"))?;
    serialized.push('\n');
    if serialized.len() as u64 > MAX_PROFILE_BYTES {
        return Err("Encoded GSA launch profile exceeds safety size limit.".into());
    }

    let backup = if let Some(prev) = existing_bytes {
        let bak_name = format!("{filename}.bak");
        match statat(&dir_fd, &bak_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                return Err("Refusing to write backup over symlink or non-regular file.".into());
            }
            Ok(_) | Err(Errno::NOENT) => {}
            Err(err) => {
                return Err(format!("Could not inspect existing backup file: {err}"));
            }
        }
        atomic::publish(&dir_fd, &bak_name, &prev, true).map_err(str::to_owned)?;
        Some(dir.join(bak_name))
    } else {
        None
    };

    atomic::publish(&dir_fd, filename, serialized.as_bytes(), true).map_err(str::to_owned)?;
    Ok(backup)
}

fn delete_profile_file(dir: &Path, filename: &str) -> Result<bool, String> {
    let dir_fd = match open_dir_pinned(dir, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(false),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock GSA profile directory: {e}"))?;
    match statat(&dir_fd, filename, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to remove symlink or non-regular GSA profile.".into());
        }
        Ok(_) => {}
        Err(Errno::NOENT) => return Ok(false),
        Err(err) => return Err(format!("Could not inspect GSA profile: {err}")),
    }
    unlinkat(&dir_fd, filename, AtFlags::empty())
        .map_err(|e| format!("Could not remove GSA launch profile: {e}"))?;
    atomic::sync_directory(&dir_fd).map_err(str::to_owned)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_global_inheritance_per_game_overrides_and_unsets() {
        let mut global = GsaLaunchProfile::new_empty();
        global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
        global.env.insert("PROTON_DLSS_UPGRADE".into(), "1".into());
        global.wrappers.push(GsaWrapper::GamePerformance);

        let mut game = GsaLaunchProfile::new_empty();
        game.env
            .insert("VKD3D_CONFIG".into(), "descriptor_heap".into());
        game.unset.insert("PROTON_DLSS_UPGRADE".into());
        game.disable_wrappers.insert(GsaWrapper::GamePerformance);

        let eff = resolve(Some(&global), Some(&game));
        assert_eq!(eff.env["PROTON_USE_NTSYNC"].value, "1");
        assert_eq!(eff.env["PROTON_USE_NTSYNC"].scope, ProfileScope::Global);
        assert_eq!(eff.env["PROTON_USE_PIPEWIRE"].value, "1");
        assert_eq!(eff.env["VKD3D_CONFIG"].value, "descriptor_heap");
        assert_eq!(eff.env["VKD3D_CONFIG"].scope, ProfileScope::PerGame);
        assert!(!eff.env.contains_key("PROTON_DLSS_UPGRADE"));
        assert!(eff.unset.contains("PROTON_DLSS_UPGRADE"));
        assert!(eff.wrappers.is_empty());
        assert!(eff.disable_wrappers.contains(&GsaWrapper::GamePerformance));
    }

    #[test]
    fn allowlist_rejects_dangerous_and_private_keys() {
        for forbidden in [
            "LD_PRELOAD",
            "LD_LIBRARY_PATH",
            "PATH",
            "WINEDLLOVERRIDES",
            "VKD3D_FILTER_DEVICE_NAME",
            "VKD3D_SHADER_CACHE_PATH",
            "MESA_SHADER_CACHE_DIR",
            "WINEPREFIX",
            "PROTONPATH",
            "ARBITRARY_SECRET",
        ] {
            assert!(
                !is_allowed_env_key(forbidden),
                "{forbidden} must be rejected"
            );
        }
        for allowed in [
            "PROTON_USE_NTSYNC",
            "PROTON_ENABLE_WAYLAND",
            "PROTON_USE_PIPEWIRE",
            "VKD3D_CONFIG",
            "MESA_SHADER_CACHE_MAX_SIZE",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            "PROTON_DLSS_UPGRADE",
        ] {
            assert!(is_allowed_env_key(allowed), "{allowed} should be allowed");
        }
    }

    #[test]
    fn store_persists_atomically_creates_backups_and_rejects_symlinks_and_corruption() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        assert!(store.load_global().unwrap().is_none());
        assert!(
            store
                .load_game("steam-native-730-aaaa1111bbbb")
                .unwrap()
                .is_none()
        );

        let plan = build_apply_plan(
            &store,
            "steam-native-730-aaaa1111bbbb",
            &[
                ApplyOperation::SetEnv {
                    key: "PROTON_USE_PIPEWIRE".into(),
                    value: "1".into(),
                },
                ApplyOperation::EnableWrapper {
                    wrapper: GsaWrapper::GamePerformance,
                },
            ],
            &[
                ApplyOperation::SetEnv {
                    key: "VKD3D_CONFIG".into(),
                    value: "descriptor_heap".into(),
                },
                ApplyOperation::RemoveEnv {
                    key: "PROTON_DLSS_UPGRADE".into(),
                },
            ],
        )
        .unwrap();
        let preview = preview_apply_plan(&plan);
        assert!(preview.contains("PROTON_USE_PIPEWIRE=1"));
        assert!(preview.contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(preview.contains("unset PROTON_DLSS_UPGRADE"));

        let out1 = apply_plan(&store, &plan).unwrap();
        assert_eq!(out1.written_files.len(), 2);
        assert!(out1.backup_files.is_empty());

        // Second write creates .bak backups.
        let out2 = apply_plan(&store, &plan).unwrap();
        assert_eq!(out2.backup_files.len(), 2);
        assert_eq!(
            store.list_games().unwrap(),
            vec!["steam-native-730-aaaa1111bbbb"]
        );

        let eff = store
            .load_effective(Some("steam-native-730-aaaa1111bbbb"))
            .unwrap();
        assert_eq!(eff.env["PROTON_USE_PIPEWIRE"].value, "1");
        assert_eq!(eff.env["VKD3D_CONFIG"].value, "descriptor_heap");
        assert!(eff.unset.contains("PROTON_DLSS_UPGRADE"));
        assert_eq!(eff.wrappers.len(), 1);

        // Corrupt JSON fails closed.
        std::fs::write(store.global_path(), "{not valid json").unwrap();
        assert!(store.load_global().is_err());

        // Disallowed key fails closed.
        std::fs::write(
            store.global_path(),
            r#"{"schema_version":1,"env":{"LD_PRELOAD":"/tmp/evil.so"}}"#,
        )
        .unwrap();
        assert!(store.load_global().is_err());

        // Symlink fails closed on both read and write.
        let outside = tmp.path().join("outside.json");
        std::fs::write(&outside, r#"{"schema_version":1}"#).unwrap();
        std::fs::remove_file(store.global_path()).unwrap();
        symlink(&outside, store.global_path()).unwrap();
        assert!(store.load_global().is_err());
        assert!(store.save_global(&GsaLaunchProfile::new_empty()).is_err());
    }
}
