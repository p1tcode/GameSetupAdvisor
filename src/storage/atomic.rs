//! Atomic publication of bounded, private application files.
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Mode, OFlags, RenameFlags, openat, renameat, renameat_with, unlinkat},
    io::Errno,
};
use std::{
    fs::File,
    io::{Read, Write},
};

pub(crate) fn random_name() -> Result<String, &'static str> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| "cannot generate local file identifier")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
pub(crate) fn sync_directory(directory: &OwnedFd) -> Result<(), &'static str> {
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
pub(crate) fn publish(
    directory: &OwnedFd,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<bool, &'static str> {
    let temporary = format!(".pending-{}.tmp", random_name()?);
    let fd = openat(
        directory,
        &temporary,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| "cannot create local file write")?;
    let result = (|| {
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
