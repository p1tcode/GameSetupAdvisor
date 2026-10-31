//! Private registration storage in the application's XDG area.

use crate::{model::*, privacy::PrivatePath};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Dir, FileType, Mode, OFlags, mkdirat, open, openat, unlinkat},
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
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

pub struct Registry {
    directory: PathBuf,
}

impl Registry {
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
        let directory = self.open_directory(true).map_err(
            |_| "cannot create private registration directory (symlinks are not allowed)",
        )?;
        let filename = format!("{}.{}.json", registration.id, registration.profile_id);
        let fd = openat(
            &directory,
            &filename,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|e| {
            if e == Errno::EXIST {
                "registration already exists for this game/profile; use --profile NEW_NAME to save a different input set"
            } else {
                "cannot create registration"
            }
        })?;
        let mut file = File::from(fd);
        if file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            let _ = unlinkat(&directory, &filename, AtFlags::empty());
            return Err("cannot finish writing registration");
        }
        Ok(())
    }

    pub fn load(&self, id: &GameId, profile_id: &GameId) -> Result<Registration, &'static str> {
        let directory = self
            .open_directory(false)
            .map_err(|_| "registration directory unavailable")?;
        let fd = openat(
            &directory,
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
            if entry.file_type() != FileType::RegularFile {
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
        if create {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(base)
                .map_err(|_| Errno::IO)?;
        }
        // The user-selected XDG base may be a symlink. App-owned descendants may not.
        let mut directory = open(
            base,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        for name in [crate::TOOL_ID, "registrations"] {
            if create
                && let Err(error) = mkdirat(&directory, name, Mode::RWXU)
                && error != Errno::EXIST
            {
                return Err(error);
            }
            directory = openat(
                &directory,
                name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::empty(),
            )?;
        }
        Ok(directory)
    }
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
