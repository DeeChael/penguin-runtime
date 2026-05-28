use std::io;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum RuntimeError {
    #[error("plugin file not found: {0}")]
    PluginFileNotFound(String),

    #[error("invalid plugin file extension: {0}")]
    InvalidPluginExtension(String),

    #[error("invalid plugin archive: {0}")]
    InvalidPluginArchive(String),

    #[error("missing penguin-plugin.json in plugin archive")]
    MissingPluginManifest,

    #[error("invalid plugin manifest: {0}")]
    InvalidPluginManifest(String),

    #[error("plugin API version too high: {api} > {current}")]
    ApiVersionTooHigh { api: i64, current: i64 },

    #[error("unsatisfied plugin dependency: {id} requires version-code >= {version_code}")]
    UnsatisfiedDependency { id: String, version_code: i64 },

    #[error("plugin already loaded: {0}")]
    PluginAlreadyLoaded(String),

    #[error("plugin library error: {0}")]
    LibraryError(String),

    #[error("plugin resource error: {0}")]
    ResourceError(String),

    #[error("IO error: {0}")]
    Io(#[from] io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("{0}")]
    Custom(String),
}

impl From<&str> for RuntimeError {
    fn from(s: &str) -> Self {
        RuntimeError::Custom(s.to_string())
    }
}

impl From<String> for RuntimeError {
    fn from(s: String) -> Self {
        RuntimeError::Custom(s)
    }
}
