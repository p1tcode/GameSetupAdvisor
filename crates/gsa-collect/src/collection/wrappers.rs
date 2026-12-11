//! Host file observations for requested wrappers. Never a PATH or runtime probe.
use super::{
    Area, CollectionIssue, Wrapper,
    adapters::{Collector, Configuration},
    io::Host,
};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WrapperLocation {
    ExplicitPath,
    GameDirectoryCandidate,
    HostCandidate,
}
impl WrapperLocation {
    pub fn label(self) -> &'static str {
        match self {
            Self::ExplicitPath => "Explicit launch path · kept private",
            Self::GameDirectoryCandidate => {
                "Game-directory candidate · working directory unverified"
            }
            Self::HostCandidate => "Host /usr/bin candidate · launcher PATH unverified",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WrapperFile {
    pub wrapper: Wrapper,
    pub location: WrapperLocation,
    pub bytes: Option<u64>,
    pub executable_bits: Option<bool>,
    pub issue: Option<CollectionIssue>,
}
pub fn name(wrapper: Wrapper) -> &'static str {
    match wrapper {
        Wrapper::Env => "env",
        Wrapper::Gamemode => "gamemoderun",
        Wrapper::Mangohud => "mangohud",
        Wrapper::Gamescope => "gamescope",
        Wrapper::Goverlay => "bgmod",
        Wrapper::GoverlayFgmod => "fgmod",
        Wrapper::DlssSwapper => "dlss-swapper",
        Wrapper::GamePerformance => "game-performance",
        Wrapper::GsaRun => "gsa-run",
    }
}
impl WrapperFile {
    pub fn summary(&self) -> &'static str {
        match (self.issue, self.executable_bits) {
            (Some(CollectionIssue::Missing), _)
                if self.location == WrapperLocation::ExplicitPath =>
            {
                "Explicit wrapper path not found on the host"
            }
            (Some(CollectionIssue::Missing), _) => {
                "Candidate not found · launch location unverified"
            }
            (Some(CollectionIssue::UnsafePath), _) => {
                "Symlink or unsupported path · file not inspected"
            }
            (Some(CollectionIssue::Cancelled), _) => "File check interrupted",
            (Some(_), _) => "Wrapper file could not be inspected",
            (None, Some(false)) => "File found · no executable mode bits",
            (None, Some(true)) if self.location == WrapperLocation::ExplicitPath => {
                "File found · executable mode bits present"
            }
            (None, Some(true)) => "Host candidate found · launch selection unverified",
            _ => "Wrapper file not verified",
        }
    }
    pub fn blocks_setup(&self) -> bool {
        self.location == WrapperLocation::ExplicitPath
            && (self.issue == Some(CollectionIssue::Missing) || self.executable_bits == Some(false))
    }
    pub fn facts(&self) -> Vec<String> {
        let mut facts = vec![format!("Launch wrapper: {}\nLocation: {}\n{}", name(self.wrapper), self.location.label(), self.summary()),
            "This is a read-only host-file check. It does not execute the wrapper, search the launcher's PATH, inspect a container namespace, verify an interpreter or shared libraries, or establish execute access for the launcher. Executable mode bits alone do not prove a command can start.".into()];
        if let Some(bytes) = self.bytes {
            facts.push(format!("Inspected regular-file size: {bytes} bytes. File contents and private paths are not included."));
        }
        if self.blocks_setup() {
            facts.push("Check the wrapper path in this game's saved launch options. For GOverlay, use its generated launch line and confirm the wrapper file still exists. Keep the original options; do not change unrelated variables or apply broad permissions to fix this check. Container-only files remain possible and need separate launch-context evidence.".into());
        }
        facts.push("C043 · Linux executable paths and file permissions\nhttps://man7.org/linux/man-pages/man2/execve.2.html\nhttps://man7.org/linux/man-pages/man7/path_resolution.7.html\nReviewed 2026-11-18. Namespace, working-directory, interpreter, ACL and mount-policy differences prevent treating host metadata as runtime availability.".into());
        facts
    }
}
#[doc(hidden)]
pub fn collect<H: Host + ?Sized>(
    collector: &mut Collector<'_, H>,
    config: &mut Configuration,
    wrapper: Wrapper,
    location: WrapperLocation,
    path: &Path,
) {
    if config.wrapper_files.len() >= 64 {
        return;
    }
    let result = collector.host.file_info(path);
    // Older host adapters and captures provide no metadata, rather than invented
    // missing-file results. Production ReadOnly implements the guarded check.
    if matches!(result, Err(CollectionIssue::NotCollected)) {
        return;
    }
    let observation = match result {
        Ok(info) => WrapperFile {
            wrapper,
            location,
            bytes: Some(info.bytes),
            executable_bits: Some(info.executable_bits),
            issue: None,
        },
        Err(issue) => {
            super::model::gap(
                &mut collector.gaps,
                Area::Launcher,
                &format!("wrapper.{}.host_file", name(wrapper)),
                issue,
            );
            WrapperFile {
                wrapper,
                location,
                bytes: None,
                executable_bits: None,
                issue: Some(issue),
            }
        }
    };
    if observation.blocks_setup() {
        config
            .profile
            .diagnostics
            .insert(gsa_core::model::Diagnostic::WrapperEffectsUnverified);
    }
    config.wrapper_files.push(observation);
}
