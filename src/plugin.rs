use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use async_trait::async_trait;
use libloading::{Library, Symbol};
use serde::{Deserialize, Serialize};

use crate::error::RuntimeError;
use crate::runtime::PenguinRuntimeRef;
use crate::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginDependency {
    pub id: String,
    #[serde(rename = "version-code")]
    pub version_code: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub file: String,
    pub description: String,
    #[serde(rename = "version-code")]
    pub version_code: i64,
    #[serde(rename = "version-name")]
    pub version_name: String,
    pub api: i64,
    pub authors: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<PluginDependency>,
}

#[async_trait]
pub trait PenguinPlugin: Send + Sync {
    async fn init(&self, runtime: &dyn PenguinRuntimeRef);
}

pub struct LoadedPenguinPlugin {
    pub manifest: PluginManifest,
    pub plugin: Box<dyn PenguinPlugin>,
}

pub struct PenguinPluginManager {
    loaded_plugins: HashMap<String, LoadedPenguinPlugin>,
}

impl PenguinPluginManager {
    pub fn new() -> Self {
        Self {
            loaded_plugins: HashMap::new(),
        }
    }

    pub fn load_plugin(
        &mut self,
        path: &Path,
        runtime: &dyn PenguinRuntimeRef,
    ) -> Result<()> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");

        if ext != "pgp" {
            return Err(RuntimeError::InvalidPluginExtension(
                path.display().to_string(),
            ));
        }

        let file =
            std::fs::File::open(path).map_err(|e| RuntimeError::PluginFileNotFound(e.to_string()))?;

        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| RuntimeError::InvalidPluginArchive(e.to_string()))?;

        let manifest_str = {
            let mut found = false;
            let mut content = String::new();
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i)?;
                if entry.name() == "penguin-plugin.json" {
                    entry.read_to_string(&mut content)?;
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(RuntimeError::MissingPluginManifest);
            }
            content
        };

        let manifest: PluginManifest = serde_json::from_str(&manifest_str)
            .map_err(|e| RuntimeError::InvalidPluginManifest(e.to_string()))?;

        if self.loaded_plugins.contains_key(&manifest.id) {
            return Err(RuntimeError::PluginAlreadyLoaded(manifest.id));
        }

        let current_version = runtime.get_core_version();
        if manifest.api > current_version {
            return Err(RuntimeError::ApiVersionTooHigh {
                api: manifest.api,
                current: current_version,
            });
        }

        for dep in &manifest.dependencies {
            let satisfied = self.loaded_plugins.get(&dep.id).map_or(false, |loaded| {
                loaded.manifest.version_code >= dep.version_code
            });
            if !satisfied {
                return Err(RuntimeError::UnsatisfiedDependency {
                    id: dep.id.clone(),
                    version_code: dep.version_code,
                });
            }
        }

        let plugin_file_exists = (0..archive.len()).any(|i| {
            archive
                .by_index(i)
                .map(|e| e.name() == manifest.file)
                .unwrap_or(false)
        });
        if !plugin_file_exists {
            return Err(RuntimeError::InvalidPluginManifest(format!(
                "plugin file '{}' not found in archive",
                manifest.file
            )));
        }

        let temp_dir = std::env::temp_dir().join(format!("penguin_plugin_{}", manifest.id));
        std::fs::create_dir_all(&temp_dir)?;
        let plugin_path = temp_dir.join(&manifest.file);

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.name() == manifest.file {
                let mut out = std::fs::File::create(&plugin_path)?;
                std::io::copy(&mut entry, &mut out)?;
                break;
            }
        }

        let plugin: Box<dyn PenguinPlugin> = unsafe {
            let library = Library::new(&plugin_path)
                .map_err(|e| RuntimeError::LibraryError(e.to_string()))?;

            let create_fn: Symbol<
                unsafe extern "C" fn() -> *mut std::ffi::c_void,
            > = library
                .get(b"penguin_plugin_create")
                .map_err(|e| RuntimeError::LibraryError(e.to_string()))?;

            let ptr = create_fn();
            if ptr.is_null() {
                return Err(RuntimeError::LibraryError(
                    "penguin_plugin_create returned null".to_string(),
                ));
            }

            let boxed_plugin: Box<Box<dyn PenguinPlugin>> =
                Box::from_raw(ptr as *mut Box<dyn PenguinPlugin>);
            let plugin: Box<dyn PenguinPlugin> = *boxed_plugin;

            std::mem::forget(library);

            plugin
        };

        let loaded = LoadedPenguinPlugin {
            manifest: manifest.clone(),
            plugin,
        };

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().to_string();
            if name.starts_with("resources/lang/") && name.ends_with(".json") {
                let lang = name
                    .trim_start_matches("resources/lang/")
                    .trim_end_matches(".json");
                let mut content = String::new();
                entry.read_to_string(&mut content)?;
                runtime.register_translations(lang, &content)?;
            }
        }

        self.loaded_plugins
            .insert(manifest.id.clone(), loaded);

        Ok(())
    }

    pub fn list_loaded_plugins(&self) -> Vec<&LoadedPenguinPlugin> {
        self.loaded_plugins.values().collect()
    }
}

impl Default for PenguinPluginManager {
    fn default() -> Self {
        Self::new()
    }
}
