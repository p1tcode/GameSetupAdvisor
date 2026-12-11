//! Typed error definitions using `thiserror` across workspace boundaries.

use thiserror::Error;

/// Storage and pinned-filesystem errors.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("invalid path syntax")]
    InvalidPath,
    #[error("HOME or XDG_CONFIG_HOME is required")]
    MissingConfigBase,
    #[error("XDG_CONFIG_HOME/HOME must be absolute")]
    RelativeConfigBase,
    #[error("private directory unavailable: {0}")]
    DirectoryUnavailable(&'static str),
    #[error("another profile change is in progress; try again")]
    LockContention,
    #[error("storage I/O failed: {0}")]
    Io(&'static str),
}

/// Registration persistence errors.
#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("registration already exists for this game/profile")]
    AlreadyExists,
    #[error("registration changed on disk; reopen it before editing or removing")]
    ConcurrentModification,
    #[error("invalid registration data: {0}")]
    InvalidData(&'static str),
}

/// Diagnostics bundle build/export errors.
#[derive(Debug, Error)]
pub enum DiagnosticsError {
    #[error("diagnostics bundle destination directory must be a valid absolute path")]
    InvalidDestination,
    #[error("diagnostics bundle filename must be a single safe .json filename")]
    InvalidFilename,
    #[error("cannot serialize diagnostics bundle: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("cannot write diagnostics bundle: {0}")]
    WriteFailed(&'static str),
}

/// Launch-profile and `gsa-run` errors.
#[derive(Debug, Error)]
pub enum LaunchProfileError {
    #[error("invalid profile identifier: {0}")]
    InvalidProfileId(String),
    #[error("profile validation failed: {0}")]
    Validation(String),
    #[error("profile store error: {0}")]
    Store(String),
}

/// Top-level workspace / service error boundary.
#[derive(Debug, Error)]
pub enum GsaError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error(transparent)]
    Diagnostics(#[from] DiagnosticsError),
    #[error(transparent)]
    LaunchProfile(#[from] LaunchProfileError),
    #[error("{0}")]
    Message(String),
}

impl From<&'static str> for GsaError {
    fn from(value: &'static str) -> Self {
        Self::Message(value.to_owned())
    }
}

impl From<String> for GsaError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}
