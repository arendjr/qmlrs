use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("QML parse error at line {line}: {message}")]
    Parse { line: usize, message: String },
    #[error("QML runtime error: {0}")]
    Runtime(String),
    #[error("JavaScript error: {0}")]
    JavaScript(String),
    #[error("unknown QML type '{0}'")]
    UnknownType(String),
    #[error("failed to load '{path}': {message}")]
    Io { path: PathBuf, message: String },
    #[error("rendering is unavailable: {0}")]
    Renderer(String),
    #[error("window error: {0}")]
    Window(String),
}

impl Error {
    pub fn parse(message: impl Into<String>, line: usize) -> Self {
        Self::Parse {
            line,
            message: message.into(),
        }
    }

    pub fn runtime(message: impl Into<String>) -> Self {
        Self::Runtime(message.into())
    }

    pub fn io(path: impl Into<PathBuf>, error: impl std::fmt::Display) -> Self {
        Self::Io {
            path: path.into(),
            message: error.to_string(),
        }
    }
}
