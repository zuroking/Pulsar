//! Application-level errors surfaced to the frontend.

use pulsar_core::model::ProfileError;

/// Errors the UI can cause or observe.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("invalid profile: {0}")]
    InvalidProfile(#[from] ProfileError),
    #[error("engine is not available: {0}")]
    EngineUnavailable(String),
    #[error("storage error: {0}")]
    Storage(String),
}
