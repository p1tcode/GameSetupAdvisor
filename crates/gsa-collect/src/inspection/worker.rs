//! In-process bounded PE inspection and small-DLL hashing.
use super::{files::identity, model::*, pe};
use crate::guard::Guard;
use gsa_core::model::SchemaVersion;
use sha2::{Digest as _, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

pub const WORKER_FLAG: &str = "--__inspection-worker-v1";
/// Only SHA-256 hash small component DLLs (< 64 MiB). Larger binaries skip full-file hashing
/// and rely on demand-read bounded PE parsing.
pub const SMALL_DLL_HASH_LIMIT: u64 = 64 * 1024 * 1024;

pub(super) fn run(
    file: &mut File,
    guard: &Guard,
    expected: &FileIdentity,
) -> Result<Packet, FileIssue> {
    if guard.reason().is_some() {
        return Err(FileIssue::Cancelled);
    }
    let packet = collect_with_guard(file, Some(guard))?;
    if packet.identity.as_ref() != Some(expected) {
        return Err(FileIssue::Changed);
    }
    Ok(packet)
}

#[cfg(test)]
pub(super) fn collect(file: &mut File) -> Result<Packet, FileIssue> {
    collect_with_guard(file, None)
}

fn read_small_exact(file: &mut File, size: u64) -> Result<Vec<u8>, FileIssue> {
    if size >= SMALL_DLL_HASH_LIMIT {
        return Err(FileIssue::TooLarge);
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|_| FileIssue::Changed)?;
    let len = size as usize;
    let mut bytes = Vec::with_capacity(len);
    let mut buffer = [0u8; 65_536];
    let mut remaining = size;
    while remaining != 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..count])
            .map_err(|_| FileIssue::Changed)?;
        bytes.extend_from_slice(&buffer[..count]);
        remaining -= count as u64;
    }
    if file
        .read(&mut buffer[..1])
        .map_err(|_| FileIssue::Changed)?
        != 0
    {
        return Err(FileIssue::Changed);
    }
    Ok(bytes)
}

fn collect_with_guard(file: &mut File, guard: Option<&Guard>) -> Result<Packet, FileIssue> {
    let before = identity(&file.metadata().map_err(|_| FileIssue::Changed)?)?;
    if guard.is_some_and(|g| g.reason().is_some()) {
        return Err(FileIssue::Cancelled);
    }
    let (sha256, evidence) = if before.size < SMALL_DLL_HASH_LIMIT {
        let bytes = read_small_exact(file, before.size)?;
        let digest = Digest::finish(Sha256::new_with_prefix(&bytes));
        let evidence = pe::parse(&bytes);
        // Check metadata even when parsing failed, so a concurrent truncation is
        // reported as a changed file rather than a malformed original.
        if identity(&file.metadata().map_err(|_| FileIssue::Changed)?)? != before {
            return Err(FileIssue::Changed);
        }
        (Some(digest), evidence?)
    } else {
        file.seek(SeekFrom::Start(0))
            .map_err(|_| FileIssue::Changed)?;
        let evidence = pe::parse_reader(&mut *file);
        if identity(&file.metadata().map_err(|_| FileIssue::Changed)?)? != before {
            return Err(FileIssue::Changed);
        }
        (None, evidence?)
    };
    if guard.is_some_and(|g| g.reason().is_some()) {
        return Err(FileIssue::Cancelled);
    }
    Ok(Packet {
        protocol: SchemaVersion::V1,
        identity: Some(before),
        sha256,
        evidence: Some(evidence),
        issue: None,
    })
}

#[cfg(test)]
mod tests;
