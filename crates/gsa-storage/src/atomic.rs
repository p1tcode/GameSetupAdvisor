//! Atomic publication of bounded, private application files.
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, FileType, Mode, OFlags, RenameFlags, fchmod, openat, renameat, renameat_with,
        statat, unlinkat,
    },
    io::Errno,
};
use std::{
    fs::File,
    io::{Read, Write},
};

pub fn random_name() -> Result<String, &'static str> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| "cannot generate local file identifier")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn sync_directory(directory: &OwnedFd) -> Result<(), &'static str> {
    File::from(
        directory
            .try_clone()
            .map_err(|_| "cannot sync local directory")?,
    )
    .sync_all()
    .map_err(|_| "cannot sync local directory")
}

/// Complete write + fsync + atomic publication. Create-only publication uses
/// no-replace rename, so races never truncate an existing snapshot or instance ID.
///
/// When `replace` is `true` and `name` already exists as a regular file, its
/// existing file mode (`0o777` bits) is preserved via `fchmod`; newly created
/// files default to private `0o600`.
pub fn publish(
    directory: &OwnedFd,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<bool, &'static str> {
    let preserved_mode = if replace {
        statat(directory, name, AtFlags::SYMLINK_NOFOLLOW)
            .ok()
            .filter(|st| FileType::from_raw_mode(st.st_mode) == FileType::RegularFile)
            .map(|st| Mode::from_raw_mode(st.st_mode & 0o777))
    } else {
        None
    };
    let temporary = format!(".pending-{}.tmp", random_name()?);
    let fd = openat(
        directory,
        &temporary,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| "cannot create local file write")?;
    let result = (|| {
        if let Some(mode) = preserved_mode {
            fchmod(&fd, mode).map_err(|_| "cannot preserve local file permissions")?;
        }
        let mut file = File::from(fd);
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "cannot finish local file write")?;
        let result = if replace {
            renameat(directory, &temporary, directory, name)
        } else {
            renameat_with(
                directory,
                &temporary,
                directory,
                name,
                RenameFlags::NOREPLACE,
            )
        };
        match result {
            Ok(()) => Ok(true),
            Err(Errno::EXIST) if !replace => Ok(false),
            Err(_) => Err("cannot publish local file"),
        }
    })();
    let _ = unlinkat(directory, &temporary, AtFlags::empty());
    if result.is_ok() {
        sync_directory(directory)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_user_dir_pinned;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn publish_handles_create_only_replace_and_temp_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let dir_fd = open_user_dir_pinned(tmp.path(), &[], false).unwrap();

        assert!(publish(&dir_fd, "item.json", b"v1", false).unwrap());
        assert_eq!(fs::read(tmp.path().join("item.json")).unwrap(), b"v1");
        assert_eq!(
            fs::metadata(tmp.path().join("item.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        // Create-only refuses overwrite and cleans up temporary file.
        assert!(!publish(&dir_fd, "item.json", b"v2", false).unwrap());
        assert_eq!(fs::read(tmp.path().join("item.json")).unwrap(), b"v1");

        // Replace=true atomically replaces existing file and preserves existing mode.
        fs::set_permissions(
            tmp.path().join("item.json"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        assert!(publish(&dir_fd, "item.json", b"v2", true).unwrap());
        assert_eq!(fs::read(tmp.path().join("item.json")).unwrap(), b"v2");
        assert_eq!(
            fs::metadata(tmp.path().join("item.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o644
        );

        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".pending-"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
