//! The errors every layer speaks. The HTTP layer maps each to one status.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("already exists: {0}")]
    AlreadyExists(String),
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error("not a directory: {0}")]
    NotADirectory(String),
    #[error("is a directory: {0}")]
    IsADirectory(String),
    #[error("authentication required")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("folder password required: {0}")]
    FolderLocked(String),
    /// An `If-Match` that no longer matches: somebody else wrote first.
    #[error("the file changed since it was read: {0}")]
    PreconditionFailed(String),
    #[error("too large: {0}")]
    TooLarge(String),
    /// A write that would take its owner over their quota.
    #[error("over quota: {0}")]
    QuotaExceeded(String),
    #[error("{0}")]
    BadRequest(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    /// The HTTP status this error is answered with.
    pub fn status(&self) -> u16 {
        match self {
            Error::NotFound(_) => 404,
            Error::AlreadyExists(_) => 409,
            Error::InvalidPath(_) | Error::NotADirectory(_) | Error::IsADirectory(_) => 400,
            Error::BadRequest(_) => 400,
            Error::Unauthorized => 401,
            Error::Forbidden(_) => 403,
            Error::FolderLocked(_) => 423,
            Error::PreconditionFailed(_) => 412,
            Error::TooLarge(_) => 413,
            Error::QuotaExceeded(_) => 507,
            Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound => 404,
            Error::Io(_) => 500,
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
