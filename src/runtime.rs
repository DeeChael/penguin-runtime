use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use penguin_downloader::core::PenguinCore;
use penguin_downloader::traits::{MetadataProvider, MusicProvider};

use crate::localization::LocalizationManager;
use crate::plugin::PenguinPluginManager;
use crate::Result;

#[async_trait]
pub trait PenguinRuntimeRef: Send + Sync {
    fn get_core_version(&self) -> i64 {
        self.core().lock().unwrap().get_version()
    }

    fn core(&self) -> Arc<Mutex<PenguinCore>>;

    fn localization_manager(&self) -> Arc<Mutex<LocalizationManager>>;

    fn plugin_manager(&self) -> Arc<Mutex<PenguinPluginManager>>;

    fn register_translations(&self, lang: &str, json_content: &str) -> Result<()> {
        self.localization_manager()
            .lock()
            .unwrap()
            .register_translations(lang, json_content)
    }

    async fn register_music_provider(
        &self,
        provider: Arc<dyn MusicProvider>,
    ) -> Result<()> {
        self.core()
            .lock()
            .unwrap()
            .register_music_provider(provider)
            .map_err(|e| crate::error::RuntimeError::Custom(e.to_string()))
    }

    async fn register_metadata_provider(
        &self,
        provider: Arc<dyn MetadataProvider>,
    ) -> Result<()> {
        self.core()
            .lock()
            .unwrap()
            .register_metadata_provider(provider)
            .map_err(|e| crate::error::RuntimeError::Custom(e.to_string()))
    }
}

pub struct PenguinRuntime {
    core: Arc<Mutex<PenguinCore>>,
    localization_manager: Arc<Mutex<LocalizationManager>>,
    plugin_manager: Arc<Mutex<PenguinPluginManager>>,
}

impl PenguinRuntime {
    pub fn new() -> Self {
        Self {
            core: Arc::new(Mutex::new(PenguinCore::new())),
            localization_manager: Arc::new(Mutex::new(LocalizationManager::new())),
            plugin_manager: Arc::new(Mutex::new(PenguinPluginManager::new())),
        }
    }

    pub fn get_core(&self) -> Arc<Mutex<PenguinCore>> {
        self.core.clone()
    }

    pub fn get_localization_manager(&self) -> Arc<Mutex<LocalizationManager>> {
        self.localization_manager.clone()
    }

    pub fn get_plugin_manager(&self) -> Arc<Mutex<PenguinPluginManager>> {
        self.plugin_manager.clone()
    }
}

impl Default for PenguinRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl PenguinRuntimeRef for PenguinRuntime {
    fn core(&self) -> Arc<Mutex<PenguinCore>> {
        self.core.clone()
    }

    fn localization_manager(&self) -> Arc<Mutex<LocalizationManager>> {
        self.localization_manager.clone()
    }

    fn plugin_manager(&self) -> Arc<Mutex<PenguinPluginManager>> {
        self.plugin_manager.clone()
    }
}
