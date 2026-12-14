use std::io;

/// Errors surfaced by the PTY session manager.
#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error("PTY operation failed: {0}")]
    Pty(String),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("session {0} was not found")]
    SessionNotFound(uuid::Uuid),
    #[error("unsupported or malformed Windows/WSL path: {0}")]
    InvalidWslPath(String),
    #[error("mutex was poisoned while accessing {0}")]
    Poisoned(&'static str),
}

impl From<Box<dyn std::error::Error + Send + Sync>> for PtyError {
    fn from(error: Box<dyn std::error::Error + Send + Sync>) -> Self {
        Self::Pty(error.to_string())
    }
}
