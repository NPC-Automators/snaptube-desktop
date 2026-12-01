use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("sqlite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("core error: {0}")]
    Core(#[from] snaptube_core::CoreError),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("database is locked")]
    Locked,
    #[error("invalid data: {0}")]
    Invalid(String),
}

pub type DbResult<T> = Result<T, DbError>;
