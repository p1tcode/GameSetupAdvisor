//! Private, atomic per-instance policies; independent of create-only registrations.
use super::{
    INSTANCE_IDS, IntegrationPolicy, Policies, formats,
    io::{Host, ReadOnly},
};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, FileType, FlockOperation, Mode, OFlags, flock, openat, statat},
    io::Errno,
};
use std::{
    fs::File,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

fn base() -> Result<PathBuf, &'static str> {
    Ok(super::discovery::Paths::environment()?.config)
}

pub fn load() -> Result<Policies, &'static str> {
    let base = base()?;
    load_from(&base)
}

fn load_from(base: &Path) -> Result<Policies, &'static str> {
    let host = ReadOnly::new(None);
    let base = match host.resolve_root(base) {
        Ok(p) => p,
        Err(super::CollectionIssue::Missing) => return Ok(Policies::new()),
        Err(_) => return Err("policy configuration base unavailable"),
    };
    let bytes = match host.read(
        &base.join(gsa_core::TOOL_ID).join("integrations.json"),
        16_384,
    ) {
        Ok(data) => data.bytes,
        Err(super::CollectionIssue::Missing) => return Ok(Policies::new()),
        Err(_) => return Err("integration policies unreadable or unsafe"),
    };
    let value = formats::json(&bytes).map_err(|_| "invalid integration policies")?;
    let policies: Policies =
        serde_json::from_value(value).map_err(|_| "invalid integration policies")?;
    if policies.keys().any(|k| !INSTANCE_IDS.contains(&k.as_str())) {
        return Err("unknown integration instance in policy file");
    }
    Ok(policies)
}

fn directory_in(base: &Path) -> Result<OwnedFd, &'static str> {
    let dir_fd = gsa_storage::open_user_dir_pinned(base, &[gsa_core::TOOL_ID], true)
        .map_err(|_| "unsafe policy directory")?;
    let file = File::from(
        dir_fd
            .try_clone()
            .map_err(|_| "cannot inspect policy directory")?,
    );
    let m = file
        .metadata()
        .map_err(|_| "cannot inspect policy directory")?;
    if m.uid() != rustix::process::getuid().as_raw() {
        return Err("policy directory must be owned by the current user");
    }
    if m.mode() & 0o077 != 0 {
        return Err("policy directory must be private (mode 0700)");
    }
    Ok(dir_fd)
}

pub fn set(instance: &str, policy: IntegrationPolicy) -> Result<(), &'static str> {
    let base = base()?;
    set_in(&base, instance, policy)
}

fn set_in(base: &Path, instance: &str, policy: IntegrationPolicy) -> Result<(), &'static str> {
    if !INSTANCE_IDS.contains(&instance) {
        return Err("unknown integration instance; use integrations --help");
    }
    let directory = directory_in(base)?;
    // Kernel-managed advisory flock automatically reclaims on process crash/exit.
    let lock = openat(
        &directory,
        ".integrations.lock",
        OFlags::RDWR | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| "cannot open integration policy lock")?;
    flock(&lock, FlockOperation::LockExclusive)
        .map_err(|_| "cannot lock integration policy file")?;
    let result = (|| {
        match statat(&directory, "integrations.json", AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                return Err("integrations.json must be a regular file");
            }
            Ok(_) | Err(Errno::NOENT) => {}
            Err(_) => return Err("cannot inspect policy file"),
        }
        let mut policies = load_from(base)?;
        policies.insert(instance.into(), policy);
        let bytes = serde_json::to_vec_pretty(&policies).map_err(|_| "cannot encode policies")?;
        gsa_storage::atomic::publish(&directory, "integrations.json", &bytes, true)?;
        Ok(())
    })();
    drop(lock);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn policy_set_and_load_publish_atomically_and_reject_unsafe_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();

        // Unknown instance rejected without creating directories.
        assert!(set_in(base, "unknown-launcher", IntegrationPolicy::Disabled).is_err());

        // Valid write creates 0700 app dir and 0600 integrations.json cleanly.
        set_in(base, "steam-native", IntegrationPolicy::Disabled).unwrap();
        let app_dir = base.join(gsa_core::TOOL_ID);
        let policy_path = app_dir.join("integrations.json");
        assert_eq!(
            std::fs::metadata(&app_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&policy_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        set_in(base, "lutris-native", IntegrationPolicy::Enabled).unwrap();
        let loaded = load_from(base).unwrap();
        assert_eq!(
            loaded.get("steam-native"),
            Some(&IntegrationPolicy::Disabled)
        );
        assert_eq!(
            loaded.get("lutris-native"),
            Some(&IntegrationPolicy::Enabled)
        );

        // No leftover temporary files remain.
        let leftovers: Vec<_> = std::fs::read_dir(&app_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with(".pending-") || name.starts_with(".integrations-")
            })
            .collect();
        assert!(leftovers.is_empty());

        // Wider directory mode (0755) is rejected.
        std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            set_in(base, "steam-native", IntegrationPolicy::Auto).err(),
            Some("policy directory must be private (mode 0700)")
        );
        std::fs::set_permissions(&app_dir, std::fs::Permissions::from_mode(0o700)).unwrap();

        // Symlinked integrations.json must not be overwritten.
        let outside = tmp.path().join("outside.json");
        std::fs::write(&outside, b"keep").unwrap();
        std::fs::remove_file(&policy_path).unwrap();
        symlink(&outside, &policy_path).unwrap();
        assert!(set_in(base, "steam-native", IntegrationPolicy::Auto).is_err());
        assert_eq!(std::fs::read(&outside).unwrap(), b"keep");

        // Symlinked app-owned directory must be rejected.
        let decoy = tmp.path().join("decoy");
        std::fs::create_dir_all(&decoy).unwrap();
        std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&app_dir).unwrap();
        symlink(&decoy, &app_dir).unwrap();
        assert!(set_in(base, "steam-native", IntegrationPolicy::Auto).is_err());
    }
}
