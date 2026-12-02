use std::{io, path::PathBuf};

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("missing required --chat-id")]
    MissingChatId,
    #[error("cannot read both file and caption from stdin")]
    StdinConflict,
    #[error("cannot read multiple files from stdin")]
    MultipleStdinFiles,
    #[error("--file-name cannot be used with multiple files")]
    FileNameWithMultipleFiles,
    #[error("path `{}` is a directory", .0.display())]
    IsDirectory(PathBuf),
    #[error("request error: {0}")]
    Request(#[from] teloxide::RequestError),
    #[error("serde error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] io::Error),
}
