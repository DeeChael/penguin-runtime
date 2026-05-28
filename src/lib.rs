pub mod error;
pub mod localization;
pub mod plugin;
pub mod runtime;

pub use error::RuntimeError;
pub use localization::LocalizationManager;
pub use plugin::{LoadedPenguinPlugin, PenguinPlugin, PenguinPluginManager, PluginManifest};
pub use runtime::{PenguinRuntime, PenguinRuntimeRef};

pub type Result<T> = std::result::Result<T, RuntimeError>;
