//! Ephemeral work notifications, deliberately absent from report serialization.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisStage {
    DiscoveringGames,
    CheckingInstallation,
    CheckingGame,
    CollectingEvidence,
    AssessingResults,
}

/// A trusted synchronous observer: return promptly, never do I/O or wait for a UI.
/// Notifications grant no collection permission and may be coalesced by consumers.
pub type AnalysisObserver<'a> = dyn FnMut(AnalysisStage) + 'a;
