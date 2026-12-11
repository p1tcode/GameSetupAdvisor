//! Private, atomic per-instance policies; independent of create-only registrations.
use super::{
    INSTANCE_IDS, IntegrationPolicy, Policies, formats,
    io::{Host, ReadOnly},
};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, FlockOperation, Mode, OFlags, flock, mkdirat, open, openat, renameat, unlinkat},
    io::Errno,
};
use std::{
    fs::{DirBuilder, File},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::PathBuf,
};

fn base() -> Result<PathBuf, &'static str> {
    Ok(super::discovery::Paths::environment()?.config)
}
pub fn load() -> Result<Policies, &'static str> {
    let base = base()?;
    let host = ReadOnly::new(None);
    let base = match host.resolve_root(&base) {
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
fn directory() -> Result<OwnedFd, &'static str> {
    let base = base()?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&base)
        .map_err(|_| "cannot create policy base")?;
    let fd = open(
        &base,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| "cannot open policy base")?;
    if let Err(e) = mkdirat(&fd, gsa_core::TOOL_ID, Mode::RWXU)
        && e != Errno::EXIST
    {
        return Err("cannot create policy directory");
    }
    let fd = openat(
        &fd,
        gsa_core::TOOL_ID,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map_err(|_| "unsafe policy directory")?;
    let file = File::from(fd);
    let m = file
        .metadata()
        .map_err(|_| "cannot inspect policy directory")?;
    if m.mode() & 0o077 != 0 {
        return Err("policy directory must be private (mode 0700)");
    }
    Ok(file.into())
}
pub fn set(instance: &str, policy: IntegrationPolicy) -> Result<(), &'static str> {
    if !INSTANCE_IDS.contains(&instance) {
        return Err("unknown integration instance; use integrations --help");
    }
    let directory = directory()?;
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
        let mut policies = load()?;
        policies.insert(instance.into(), policy);
        let bytes = serde_json::to_vec_pretty(&policies).map_err(|_| "cannot encode policies")?;
        let filename = format!(".integrations-{}.tmp", std::process::id());
        let file = openat(
            &directory,
            &filename,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| "cannot create private policy update")?;
        let mut file = File::from(file);
        let result = file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "cannot write policies")
            .and_then(|()| {
                renameat(&directory, &filename, &directory, "integrations.json")
                    .map_err(|_| "cannot publish policies")
            })
            .and_then(|()| {
                File::from(
                    directory
                        .try_clone()
                        .map_err(|_| "cannot sync policy directory")?,
                )
                .sync_all()
                .map_err(|_| "cannot sync policies")
            });
        if result.is_err() {
            let _ = unlinkat(&directory, &filename, AtFlags::empty());
        }
        result
    })();
    drop(lock);
    result
}
