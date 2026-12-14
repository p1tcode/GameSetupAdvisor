//! Explicit level-2, read-only static collection under a process guard.
pub mod elf;
mod files;
mod model;
pub mod pe;
mod reader;
pub mod worker;
pub use model::*;

use crate::guard::{Guard, GuardState};
use gsa_core::model::{AnalysisStatus, Registration, SchemaVersion, Tool};
use std::path::PathBuf;

/// Dispatch arguments excluding `argv[0]`, before backend setup, GTK/GIO or CLI parsing.
/// The legacy re-exec worker flag is retired; if passed explicitly, fail closed with exit code 1
/// without falling through to GTK/GIO or CLI parsing. Ordinary OS arguments remain untouched.
pub fn dispatch_worker(arguments: &[std::ffi::OsString]) -> Option<i32> {
    if arguments
        .first()
        .is_some_and(|arg| arg == worker::WORKER_FLAG)
    {
        Some(1)
    } else {
        None
    }
}

pub fn inspect(
    registration: &Registration,
    selections: &[PathBuf],
) -> Result<InspectionReport, &'static str> {
    if selections.is_empty()
        || selections.len() > 32
        || selections.iter().any(|path| !files::selection(path))
    {
        return Err(concat!(
            "Invalid --file selection. Supply 1..32 paths relative to the selected profile's saved game directory (--path).\n",
            "Example: saved --path /games/example + full file /games/example/bin/game.exe => --file 'bin/game.exe'.\n",
            "Use the part after the game directory, not an absolute path or a path relative to your terminal directory.\n",
            "Paths must not contain '.', '..' or NUL. Quote paths containing spaces. See inspect --help."
        ));
    }
    let raw_root = registration.installation.for_guard();
    let canonical_root = std::fs::canonicalize(raw_root)
        .ok()
        .filter(|p| p != std::path::Path::new("/"));
    let root = canonical_root.as_deref().unwrap_or(raw_root);
    let guard = Guard::start(root);
    let mut reports = Vec::new();
    for (index, path) in selections.iter().enumerate() {
        if guard.recheck().is_some() {
            break;
        }
        reports.push(collect_file(root, path, &guard, index as u32 + 1));
    }
    let summary = guard.finish(false);
    let mut coverage = [
        CoverageGap::ExplicitSelectionsOnly,
        CoverageGap::LauncherChainsUnverified,
        CoverageGap::DelayImportsNotInspected,
        CoverageGap::RuntimeUseUnknown,
        CoverageGap::ComponentIdentityUnknown,
    ]
    .into_iter()
    .collect::<std::collections::BTreeSet<_>>();
    if summary.partial_insight_processes != 0 {
        coverage.insert(CoverageGap::PartialProcessInsight);
    }
    if reports.iter().any(|file| file.issue.is_some()) {
        coverage.insert(CoverageGap::FileIncomplete);
    }
    let status = match summary.state {
        GuardState::Blocked => {
            coverage.insert(CoverageGap::GuardStopped);
            AnalysisStatus::Blocked
        }
        GuardState::Aborted => {
            coverage.insert(CoverageGap::GuardStopped);
            AnalysisStatus::Aborted
        }
        GuardState::Failed => AnalysisStatus::Failed,
        _ => AnalysisStatus::Partial,
    };
    Ok(InspectionReport {
        schema_version: SchemaVersion::V1,
        envelope: Envelope::StaticInspection,
        tool: Tool::Gamesetupadvisor,
        game_id: registration.id.clone(),
        profile_id: registration.profile_id.clone(),
        status,
        level1_while_running: Level1Policy::Block,
        guard: summary,
        files: reports,
        coverage,
    })
}

pub(crate) fn collect_file(
    root: &std::path::Path,
    path: &std::path::Path,
    guard: &Guard,
    slot: u32,
) -> FileReport {
    let result = (|| {
        if guard.reason().is_some() {
            return Err(FileIssue::Cancelled);
        }
        let mut file = files::open_selected(guard, root, path)?;
        let identity = files::identity(
            &file
                .metadata()
                .map_err(|_| FileIssue::UnreadableOrUnsafePath)?,
        )?;
        let packet = worker::run(&mut file, guard, &identity)?;
        let current = files::open_selected(guard, root, path)?;
        if files::identity(&current.metadata().map_err(|_| FileIssue::Changed)?)? != identity {
            return Err(FileIssue::Changed);
        }
        if guard.recheck().is_some() {
            return Err(FileIssue::Cancelled);
        }
        Ok(packet)
    })();
    match result {
        Ok(packet) => FileReport {
            slot,
            identity: packet.identity,
            sha256: packet.sha256,
            evidence: packet.evidence,
            issue: None,
        },
        Err(issue) => FileReport {
            slot,
            identity: None,
            sha256: None,
            evidence: None,
            issue: Some(issue),
        },
    }
}

#[cfg(feature = "schema")]
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(InspectionReport)
}

pub fn text(report: &InspectionReport) -> String {
    let mut text = format!(
        "GameSetupAdvisor static inspection: {} (profile {})\nStatus: {:?}\nGuard: {:?}",
        report.game_id, report.profile_id, report.status, report.guard.state
    );
    if let Some(reason) = report.guard.reason {
        text.push_str(&format!(" ({reason:?})"));
    }
    if report.guard.reason == Some(crate::guard::GuardReason::MissingInsight)
        && let Some(detail) = report.guard.insight
    {
        text.push_str(&format!("\n{}", detail.text()));
    }
    if report.guard.state == GuardState::Completed {
        text.push_str(" (monitoring finished; file success is reported separately)");
    }
    text.push('\n');
    let successful = report
        .files
        .iter()
        .filter(|file| file.evidence.is_some() && file.issue.is_none())
        .count();
    text.push_str(&format!(
        "Files with usable static results: {successful} of {} attempted.\n",
        report.files.len()
    ));
    if successful == 0 {
        text.push_str("No usable binary evidence was collected.\n");
    }
    text.push_str("Profile input used: saved game directory ($GAME). Saved launch settings and other declarations are not assessed here.\nCollection scope: selected file contents/metadata and process metadata for the startup guard.\nFile labels: <file-N> is the Nth --file argument; private paths are hidden.\n\n");
    for file in &report.files {
        text.push_str(&format!("$GAME/<file-{}>: ", file.slot));
        if let Some(evidence) = &file.evidence {
            text.push_str(&format!("{:?}, {:?}; imports {}, exports {}\n  Included libraries: {:?}\n  Fixed version: {:?}\n", evidence.format, evidence.architecture, evidence.import_count, evidence.export_count, evidence.imported_libraries, evidence.fixed_version));
        } else if let Some(issue) = file.issue {
            text.push_str(&file_issue_text(issue));
            text.push('\n');
        } else {
            text.push_str("No usable static result.\n");
        }
    }
    text.push_str("Imports/exports describe references and symbols declared in a file, not features verified in use.\nIncluded references do not establish configured or runtime use. Component identity is unknown.\n");
    text.push_str(&format!(
        "To assess saved settings separately: gsadvisor check {} --profile {}\nCoverage limits:\n",
        report.game_id, report.profile_id
    ));
    for gap in &report.coverage {
        text.push_str(&format!("  - {}\n", coverage_text(*gap)));
    }
    text
}

#[doc(hidden)]
pub fn file_issue_text(issue: FileIssue) -> String {
    match issue {
        FileIssue::TooLarge => return format!("Skipped: file exceeds the current {} GiB inspection limit; no binary contents were parsed.", pe::MAX_FILE_BYTES / (1024 * 1024 * 1024)),
        FileIssue::UnreadableOrUnsafePath => "Could not open the selection. Check the relative path, permissions and symlinks.",
        FileIssue::NotRegular => "Skipped: the selection is not a regular file.",
        FileIssue::Changed => "The file changed or was replaced during inspection; its results were discarded.",
        FileIssue::UnsupportedFormat => "The file format was not recognized as a supported Windows DLL/EXE image.",
        FileIssue::MalformedPe => "The bounded PE parser rejected this file's structure; this alone does not establish file corruption.",
        FileIssue::ParserLimit => "Inspection exceeded the bounded PE-data cache, read-count or structure limits; no usable evidence was retained.",
        FileIssue::WorkerFailed => "The inspection worker failed or exceeded a resource limit.",
        FileIssue::WorkerTimeout => "The inspection worker exceeded its time limit.",
        FileIssue::WorkerOutputLimit => "The inspection worker exceeded its response-size limit.",
        FileIssue::WorkerProtocol => "The inspection worker returned an invalid response.",
        FileIssue::Cancelled => "File inspection was cancelled by the process guard.",
    }.to_owned()
}

fn coverage_text(gap: CoverageGap) -> &'static str {
    match gap {
        CoverageGap::ExplicitSelectionsOnly => {
            "Collection is limited to explicitly selected files."
        }
        CoverageGap::LauncherChainsUnverified => {
            "Real Steam/Faugus/Lutris/Heroic launch-chain detection is not yet verified."
        }
        CoverageGap::DelayImportsNotInspected => {
            "Delayed imports and dynamically loaded libraries are not inspected."
        }
        CoverageGap::RuntimeUseUnknown => "Actual in-game feature use is unknown.",
        CoverageGap::ComponentIdentityUnknown => {
            "Component fork and revision identity are unknown."
        }
        CoverageGap::PartialProcessInsight => {
            "Some process metadata was only partially readable; classification used the available fields."
        }
        CoverageGap::FileIncomplete => {
            "At least one selected file was skipped or could not be fully inspected."
        }
        CoverageGap::GuardStopped => "The process guard blocked or stopped collection.",
    }
}
