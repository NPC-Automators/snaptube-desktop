use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("core error: {0}")]
    Core(#[from] snaptube_core::CoreError),
    #[error("database error: {0}")]
    Db(#[from] snaptube_db::DbError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("process {tool} failed: {stderr}")]
    Process { tool: String, stderr: String },
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("tool not available: {0}")]
    ToolMissing(String),
    #[error("invalid request: {0}")]
    Invalid(String),
}

pub type EngineResult<T> = Result<T, EngineError>;
