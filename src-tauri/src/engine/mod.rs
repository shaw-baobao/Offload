use thiserror::Error;

pub mod execute;
pub mod plan;
pub mod report;
pub mod rules;
pub mod scan;
pub mod types;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("invalid rule pack: {0}")]
    InvalidRulePack(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error("command failed: {cmd} ({detail})")]
    CommandFailed { cmd: String, detail: String },

    #[error("unsupported platform")]
    UnsupportedPlatform,

    #[error("{0}")]
    Other(String),
}

impl EngineError {
    pub fn into_user_string(self) -> String {
        self.to_string()
    }
}
