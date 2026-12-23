use sqlx::error::ErrorKind;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Validation(String),
    #[error("{0} not found. It may have been deleted.")]
    NotFound(&'static str),
    #[error("{0}")]
    Conflict(String),
    #[error("The database could not complete this operation.")]
    Database(#[source] sqlx::Error),
    #[error("The database could not be upgraded: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("The CSV file could not be read: {0}")]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    Ai(#[from] crate::ai::AiError),
}

impl Error {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    /// Stable identifier the UI can branch on.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "validation",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::Database(_) | Self::Migration(_) => "database",
            Self::Io(_) => "io",
            Self::Csv(_) => "csv",
            Self::Ai(error) => error.code(),
        }
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &error {
            match db.kind() {
                ErrorKind::UniqueViolation => {
                    return Self::Conflict("A record with this name already exists.".into());
                }
                ErrorKind::ForeignKeyViolation => {
                    return Self::Conflict("This change refers to a record that is missing or still in use.".into());
                }
                ErrorKind::CheckViolation | ErrorKind::NotNullViolation => {
                    return Self::Validation("One of the values is not allowed.".into());
                }
                _ => {}
            }
        }
        Self::Database(error)
    }
}
