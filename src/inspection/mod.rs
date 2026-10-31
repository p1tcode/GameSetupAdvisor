//! Explicit level-2, read-only static collection under a process guard.
mod files;
mod model;
pub mod pe;
pub mod worker;
pub use model::*;

use crate::{
    guard::{Guard, GuardState},
    model::{AnalysisStatus, Registration, SchemaVersion, Tool},
};
use std::path::PathBuf;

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
    let root = registration.installation.for_guard();
    let guard = Guard::start(root);
    let mut reports = Vec::new();
    for (index, path) in selections.iter().enumerate() {
        if guard.reason().is_some() {
            break;
        }
        let result = (|| {
            let file = files::open_selected(&guard, root, path)?;
            let identity = files::identity(
                &file
                    .metadata()
                    .map_err(|_| FileIssue::UnreadableOrUnsafePath)?,
            )?;
            let packet = worker::run(file, &guard, &identity)?;
            let current = files::open_selected(&guard, root, path)?;
            if files::identity(&current.metadata().map_err(|_| FileIssue::Changed)?)? != identity {
                return Err(FileIssue::Changed);
            }
            Ok(packet)
        })();
        reports.push(match result {
            Ok(packet) => FileReport {
                slot: index as u32 + 1,
                identity: packet.identity,
                sha256: packet.sha256,
                evidence: packet.evidence,
                issue: None,
            },
            Err(issue) => FileReport {
                slot: index as u32 + 1,
                identity: None,
                sha256: None,
                evidence: None,
                issue: Some(issue),
            },
        });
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
    text.push('\n');
    text.push_str("Profile input used: saved game directory ($GAME). Saved launch settings and other declarations are not assessed here.\nCollection scope: selected file contents/metadata and process metadata for the startup guard.\nFile labels: <file-N> is the Nth --file argument; private paths are hidden.\n\n");
    for file in &report.files {
        text.push_str(&format!("$GAME/<file-{}>: ", file.slot));
        if let Some(evidence) = &file.evidence {
            text.push_str(&format!("{:?}, {:?}; imports {}, exports {}\n  Included libraries: {:?}\n  Fixed version: {:?}\n", evidence.format, evidence.architecture, evidence.import_count, evidence.export_count, evidence.imported_libraries, evidence.fixed_version));
        } else {
            text.push_str(&format!("{:?}\n", file.issue));
        }
    }
    text.push_str("Imports/exports describe references and symbols declared in a file, not features verified in use.\nIncluded references do not establish configured or runtime use. Component identity is unknown.\n");
    text.push_str(&format!(
        "To assess saved settings separately: gsadvisor check {} --profile {}\nCoverage gaps: ",
        report.game_id, report.profile_id
    ));
    text.push_str(&format!("{:?}\n", report.coverage));
    text
}
