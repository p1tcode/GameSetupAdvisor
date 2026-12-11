//! Private registration storage in the application's XDG area.

pub(crate) mod atomic;
use crate::{model::*, privacy::PrivatePath};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, Dir, FileType, FlockOperation, Mode, OFlags, flock, mkdirat, open, openat, statat,
        unlinkat,
    },
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

const MAX_REGISTRATION: u64 = 65536;

// Intentionally separate from shareable reports: only this local envelope retains a raw path.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredRegistration {
    schema_version: SchemaVersion,
    id: GameId,
    profile_id: GameId,
    installation: PathBuf,
    profile: LaunchProfile,
}

#[derive(Clone)]
pub struct Registry {
    directory: PathBuf,
}

impl Registry {
    #[cfg(test)]
    pub(crate) fn testing(base: &std::path::Path) -> Self {
        Self {
            directory: base.join(crate::TOOL_ID).join("registrations"),
        }
    }

    pub fn from_environment() -> Result<Self, &'static str> {
        let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => PathBuf::from(
                std::env::var_os("HOME").ok_or("HOME or XDG_CONFIG_HOME is required")?,
            )
            .join(".config"),
        };
        if !base.is_absolute() {
            return Err("XDG_CONFIG_HOME/HOME must be absolute");
        }
        Ok(Self {
            directory: base.join(crate::TOOL_ID).join("registrations"),
        })
    }

    pub fn register(&self, registration: &Registration) -> Result<(), &'static str> {
        let bytes = encode(registration)?;
        let directory = self.open_directory(true).map_err(
            |_| "cannot create private registration directory (symlinks are not allowed)",
        )?;
        lock(&directory)?;
        if !atomic::publish(
            &directory,
            &format!("{}.{}.json", registration.id, registration.profile_id),
            &bytes,
            false,
        )? {
            return Err(
                "registration already exists for this game/profile; choose a different profile ID",
            );
        }
        Ok(())
    }

    /// Compare the record the editor opened before replacing or deleting it.
    pub fn update(
        &self,
        original: &Registration,
        edited: &Registration,
    ) -> Result<(), &'static str> {
        if original.id != edited.id || original.profile_id != edited.profile_id {
            return Err("game and profile IDs cannot be changed by an edit");
        }
        let directory = self.checked_directory(original)?;
        let bytes = encode(edited)?;
        atomic::publish(
            &directory,
            &format!("{}.{}.json", original.id, original.profile_id),
            &bytes,
            true,
        )?;
        Ok(())
    }

    pub fn remove(&self, original: &Registration) -> Result<(), &'static str> {
        let directory = self.checked_directory(original)?;
        unlinkat(
            &directory,
            format!("{}.{}.json", original.id, original.profile_id),
            AtFlags::empty(),
        )
        .map_err(|_| "cannot remove this profile")?;
        atomic::sync_directory(&directory)
    }

    fn checked_directory(&self, original: &Registration) -> Result<OwnedFd, &'static str> {
        let directory = self
            .open_directory(false)
            .map_err(|_| "profile directory unavailable")?;
        lock(&directory)?;
        if read_profile(&directory, &original.id, &original.profile_id)? != *original {
            return Err("This profile has changed. Reopen it before editing or removing it.");
        }
        Ok(directory)
    }

    pub fn load(&self, id: &GameId, profile_id: &GameId) -> Result<Registration, &'static str> {
        let directory = self
            .open_directory(false)
            .map_err(|_| "registration directory unavailable")?;
        read_profile(&directory, id, profile_id)
    }

    pub fn list(&self) -> Result<Vec<RegistrationKey>, &'static str> {
        let directory = match self.open_directory(false) {
            Ok(directory) => directory,
            Err(Errno::NOENT) => return Ok(Vec::new()),
            Err(_) => return Err("registration directory unavailable"),
        };
        let entries = Dir::read_from(&directory).map_err(|_| "cannot list registrations")?;
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| "cannot read registration entry")?;
            if dir_entry_kind(&directory, &entry) != Some(FileType::RegularFile) {
                continue;
            }
            let name = entry.file_name();
            if let Some(name) = name.to_str().ok().and_then(|s| s.strip_suffix(".json")) {
                let (game, profile) = name
                    .split_once('.')
                    .ok_or("invalid registration filename")?;
                ids.push(RegistrationKey {
                    game_id: GameId::try_from(game.to_owned())?,
                    profile_id: GameId::try_from(profile.to_owned())?,
                });
            }
        }
        ids.sort_by_key(|key| (key.game_id.to_string(), key.profile_id.to_string()));
        Ok(ids)
    }

    fn open_directory(&self, create: bool) -> Result<OwnedFd, Errno> {
        let base = self
            .directory
            .parent()
            .and_then(|p| p.parent())
            .expect("XDG base");
        open_user_dir_pinned(base, &[crate::TOOL_ID, "registrations"], create)
    }
}

/// Open `base` without ancestor `O_NOFOLLOW` (allowing distribution symlinks such as
/// Bazzite/Silverblue `/home -> var/home` or symlinked `~/.config` and game drives),
/// then traverse `app_owned_tail` strictly with `O_NOFOLLOW`.
pub(crate) fn open_user_dir_pinned(
    base: &Path,
    app_owned_tail: &[&str],
    create: bool,
) -> Result<OwnedFd, Errno> {
    if !crate::guard::physical_syntax(base) {
        return Err(Errno::INVAL);
    }
    if create {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(base)
            .map_err(|err| {
                err.raw_os_error()
                    .map(Errno::from_raw_os_error)
                    .unwrap_or(Errno::IO)
            })?;
    }
    let mut directory = open(
        base,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    for &segment in app_owned_tail {
        if segment.is_empty()
            || matches!(segment, "." | "..")
            || segment.contains('/')
            || segment.contains('\0')
        {
            return Err(Errno::INVAL);
        }
        if create
            && let Err(error) = mkdirat(&directory, segment, Mode::RWXU)
            && error != Errno::EXIST
        {
            return Err(error);
        }
        directory = openat(
            &directory,
            segment,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
    }
    Ok(directory)
}

/// Resolve a directory entry's `FileType`, falling back to `statat(..., SYMLINK_NOFOLLOW)`
/// when the filesystem (e.g. FUSE, NTFS-3G, exFAT, overlayfs) yields `FileType::Unknown`.
pub(crate) fn dir_entry_kind(dir_fd: &OwnedFd, entry: &rustix::fs::DirEntry) -> Option<FileType> {
    let ftype = entry.file_type();
    if ftype != FileType::Unknown {
        return Some(ftype);
    }
    let st = statat(dir_fd, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW).ok()?;
    Some(FileType::from_raw_mode(st.st_mode))
}

fn lock(directory: &OwnedFd) -> Result<(), &'static str> {
    flock(directory, FlockOperation::NonBlockingLockExclusive)
        .map_err(|_| "Another profile change is in progress. Try again.")
}

fn encode(registration: &Registration) -> Result<Vec<u8>, &'static str> {
    validate_profile(&registration.profile)?;
    // No stat, canonicalization, or read of registration.installation is performed.
    let stored = StoredRegistration {
        schema_version: SchemaVersion::V1,
        id: registration.id.clone(),
        profile_id: registration.profile_id.clone(),
        installation: registration.installation.for_local_storage().to_owned(),
        profile: registration.profile.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&stored)
        .map_err(|_| "registration is not representable as JSON")?;
    if bytes.len() as u64 > MAX_REGISTRATION {
        return Err("registration is too large");
    }
    Ok(bytes)
}

fn read_profile(
    directory: &OwnedFd,
    id: &GameId,
    profile_id: &GameId,
) -> Result<Registration, &'static str> {
    let fd = openat(
        directory,
        format!("{id}.{profile_id}.json"),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| "registration not found or unreadable")?;
    let bytes = bounded_read(File::from(fd))?;
    let stored: StoredRegistration = serde_json::from_slice(&bytes)
        .map_err(|_| "invalid registration or unsupported schema version (expected v1)")?;
    if &stored.id != id || &stored.profile_id != profile_id {
        return Err("registration identity does not match its filename");
    }
    validate_profile(&stored.profile)?;
    Ok(Registration {
        id: stored.id,
        profile_id: stored.profile_id,
        installation: PrivatePath::new(stored.installation)?,
        profile: stored.profile,
    })
}

fn bounded_read(file: File) -> Result<Vec<u8>, &'static str> {
    if !file
        .metadata()
        .map_err(|_| "cannot inspect registration")?
        .is_file()
    {
        return Err("registration must be a regular file");
    }
    let mut bytes = Vec::new();
    file.take(MAX_REGISTRATION + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read registration")?;
    if bytes.len() as u64 > MAX_REGISTRATION {
        return Err("registration exceeds the size limit");
    }
    Ok(bytes)
}

fn validate_profile(profile: &LaunchProfile) -> Result<(), &'static str> {
    // Phase 1 accepts manual declarations only; editing a file cannot invent collected evidence.
    for (key, fact) in &profile.environment {
        let valid_value = matches!(
            (key, &fact.value),
            (_, Some(SettingValue::Unknown))
                | (
                    EnvironmentKey::UseWined3d | EnvironmentKey::Vkd3dLowLatency,
                    Some(SettingValue::Boolean(_))
                )
                | (
                    EnvironmentKey::LowLatencyOffset,
                    Some(SettingValue::Integer(_))
                )
                | (
                    EnvironmentKey::CompatConfig,
                    Some(SettingValue::CompatFlags(_))
                )
        );
        if !valid_value
            || fact.kind != FactKind::Configured
            || !matches!(fact.origin, Origin::Environment | Origin::LaunchOptions)
        {
            return Err("invalid manual environment fact");
        }
    }
    let features = &profile.features;
    if features.observed_low_latency.value.is_some()
        || features.observed_low_latency.kind != FactKind::HistoricallyObserved
        || features.observed_low_latency.origin != Origin::Unavailable
    {
        return Err("manual registrations cannot assert observed runtime use");
    }
    fn manual<T>(fact: &Fact<T>, kind: FactKind) -> bool {
        fact.kind == kind
            && fact.origin
                == if fact.value.is_some() {
                    Origin::Manual
                } else {
                    Origin::Unavailable
                }
    }
    if !manual(&features.graphics_api, FactKind::Configured)
        || !manual(&features.frame_generation, FactKind::Configured)
        || !manual(&features.low_latency_component, FactKind::Included)
        || !manual(&features.low_latency_integration, FactKind::Included)
        || !manual(&profile.system.gpu_vendor, FactKind::Included)
    {
        return Err("invalid manual feature provenance");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_and_removal_apply_only_to_the_reviewed_registration() {
        let temp = tempfile::tempdir().unwrap();
        let registry = Registry::testing(temp.path());
        let original = Registration {
            id: "game".to_owned().try_into().unwrap(),
            profile_id: "main".to_owned().try_into().unwrap(),
            installation: PrivatePath::new(temp.path().join("game-folder")).unwrap(),
            profile: LaunchProfile::default(),
        };
        registry.register(&original).unwrap();
        assert!(registry.register(&original).is_err());
        let original = registry.load(&original.id, &original.profile_id).unwrap();
        let mut edited = original.clone();
        edited.profile.features.graphics_api =
            Fact::manual(Some(GraphicsApi::D3d12), FactKind::Configured);
        registry.update(&original, &edited).unwrap();
        assert!(registry.remove(&original).is_err());
        assert!(registry.update(&original, &original).is_err());
        assert_eq!(
            registry.load(&edited.id, &edited.profile_id).unwrap(),
            edited
        );
        registry.remove(&edited).unwrap();
        assert!(registry.list().unwrap().is_empty());
        let file = temp.path().join("outside");
        fs::write(&file, "untouched").unwrap();
        std::os::unix::fs::symlink(&file, registry.directory.join("game.main.json")).unwrap();
        assert!(registry.update(&edited, &original).is_err());
        assert!(registry.remove(&edited).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"untouched");
    }

    #[test]
    fn open_user_dir_pinned_allows_symlinked_user_base_and_rejects_tail_symlinks() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let real_home = temp.path().join("var_home/user");
        fs::create_dir_all(&real_home).unwrap();
        let sym_home = temp.path().join("home");
        symlink(temp.path().join("var_home"), &sym_home).unwrap();

        let real_cfg = temp.path().join("real_config");
        fs::create_dir_all(&real_cfg).unwrap();
        let sym_cfg = sym_home.join("user/.config");
        symlink(&real_cfg, &sym_cfg).unwrap();

        // Symlinked user base (/home -> var_home and ~/.config -> real_config) succeeds.
        let fd = open_user_dir_pinned(&sym_cfg, &[crate::TOOL_ID, "registrations"], true).unwrap();
        drop(fd);
        assert!(real_cfg.join("gamesetupadvisor/registrations").is_dir());

        // Symlinked app-owned tail is strictly rejected with ELOOP or ENOTDIR.
        let decoy = temp.path().join("decoy");
        fs::create_dir_all(&decoy).unwrap();
        fs::remove_dir_all(real_cfg.join("gamesetupadvisor/registrations")).unwrap();
        symlink(&decoy, real_cfg.join("gamesetupadvisor/registrations")).unwrap();
        let err =
            open_user_dir_pinned(&sym_cfg, &[crate::TOOL_ID, "registrations"], true).unwrap_err();
        assert!(matches!(err, Errno::LOOP | Errno::NOTDIR), "got {err:?}");
    }

    #[test]
    fn dir_entry_kind_identifies_regular_dir_and_symlink_entries() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("file.txt"), b"x").unwrap();
        fs::create_dir(temp.path().join("subdir")).unwrap();
        symlink("file.txt", temp.path().join("link")).unwrap();

        let dir_fd = open_user_dir_pinned(temp.path(), &[], false).unwrap();
        let mut seen = std::collections::BTreeMap::new();
        for entry in Dir::read_from(&dir_fd).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_str().unwrap().to_owned();
            if name == "." || name == ".." {
                continue;
            }
            seen.insert(name, dir_entry_kind(&dir_fd, &entry));
        }
        assert_eq!(seen.get("file.txt"), Some(&Some(FileType::RegularFile)));
        assert_eq!(seen.get("subdir"), Some(&Some(FileType::Directory)));
        assert_eq!(seen.get("link"), Some(&Some(FileType::Symlink)));
    }
}
