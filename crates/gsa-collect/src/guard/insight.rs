//! Closed, non-identifying process-read diagnostics. Never retain process content.
use super::*;
use std::io;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InsightStage {
    ProcessList,
    ProcessDirectory,
    Identity,
    InitialState,
    CommandLine,
    ControlGroup,
    Executable,
    WorkingDirectory,
    FinalState,
    ScanBudget,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InsightIssue {
    PermissionDenied,
    InvalidData,
    EmptyCommandLine,
    LimitExceeded,
    ReadFailed,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InsightState {
    Running,
    Sleeping,
    DiskSleep,
    Stopped,
    TraceStopped,
    Zombie,
    Dead,
    Idle,
    Other,
}
impl From<u8> for InsightState {
    fn from(value: u8) -> Self {
        match value {
            b'R' => Self::Running,
            b'S' => Self::Sleeping,
            b'D' => Self::DiskSleep,
            b'T' => Self::Stopped,
            b't' => Self::TraceStopped,
            b'Z' => Self::Zombie,
            b'X' | b'x' => Self::Dead,
            b'I' => Self::Idle,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct InsightDetail {
    pub stage: InsightStage,
    pub issue: InsightIssue,
    pub os_error: Option<i32>,
    pub process_state: Option<InsightState>,
    pub process_flags: Option<u64>,
    pub process_threads: Option<u32>,
}
impl InsightDetail {
    pub fn text(self) -> String {
        let mut text = format!(
            "Process visibility detail: {} · {}",
            gsa_core::reports::code(&self.stage).replace('_', " "),
            gsa_core::reports::code(&self.issue).replace('_', " "),
        );
        if let Some(error) = self.os_error {
            text.push_str(&format!(" · OS error {error}"));
        }
        if let Some(state) = self.process_state {
            text.push_str(&format!(" · state {}", gsa_core::reports::code(&state)));
        }
        if let Some(flags) = self.process_flags {
            text.push_str(&format!(" · kernel flags {flags:#x}"));
        }
        if let Some(threads) = self.process_threads {
            text.push_str(&format!(" · threads {threads}"));
        }
        text
    }
}

#[derive(Debug)]
pub(super) struct ReadFailure {
    pub reason: GuardReason,
    pub detail: Option<InsightDetail>,
}
impl From<GuardReason> for ReadFailure {
    fn from(reason: GuardReason) -> Self {
        Self {
            reason,
            detail: None,
        }
    }
}
impl ReadFailure {
    pub fn new(stage: InsightStage, issue: InsightIssue) -> Self {
        Self {
            reason: GuardReason::MissingInsight,
            detail: Some(InsightDetail {
                stage,
                issue,
                os_error: None,
                process_state: None,
                process_flags: None,
                process_threads: None,
            }),
        }
    }
    pub fn io(stage: InsightStage, error: io::Error) -> Self {
        let mut failure = Self::new(
            stage,
            match error.kind() {
                io::ErrorKind::PermissionDenied => InsightIssue::PermissionDenied,
                io::ErrorKind::InvalidData => InsightIssue::InvalidData,
                _ => InsightIssue::ReadFailed,
            },
        );
        if let Some(detail) = failure.detail.as_mut() {
            detail.os_error = error.raw_os_error();
        }
        failure
    }
    pub fn vanished(&self) -> bool {
        self.detail
            .is_some_and(|d| matches!(d.os_error, Some(2 | 3)))
    }
}
