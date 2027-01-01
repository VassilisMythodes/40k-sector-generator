use thiserror::Error;

use sectorforge::MutationError;

#[derive(Debug, Error)]
pub enum BuilderError {
    #[error("io: {0}")]
    IoFailed(#[from] std::io::Error),
    #[error("parse error in {file}: {message}")]
    ParseFailed { file: String, message: String },
    /// What was asked for cannot be done now; the text tells the user why.
    #[error("{0}")]
    Refused(String),
    #[error("the folder {0} already exists")]
    FolderTaken(camino::Utf8PathBuf),
    #[error(transparent)]
    Mutation(#[from] MutationError),
    #[error("serde: {0}")]
    Serde(#[from] serde_json::Error),
}
