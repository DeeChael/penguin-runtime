use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::path::Path;

use async_trait::async_trait;
use libloading::{Library, Symbol};
use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, Serializer};
use serde::{Deserialize as DeriveDeserialize, Serialize as DeriveSerialize};

use crate::error::RuntimeError;
use crate::runtime::PenguinRuntimeRef;
use crate::Result;

#[allow(unexpected_cfgs)]
fn current_platform() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "windows_arm"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64", target_env = "ohos")) {
        "ohos_x64"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64", target_env = "ohos")) {
        "ohos"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "linux_arm"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(all(target_os = "darwin", target_arch = "x86_64")) {
        "macos_x64"
    } else if cfg!(all(target_os = "darwin", target_arch = "aarch64")) {
        "macos"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "unknown"
    }
}

#[derive(Debug, Clone)]
enum PluginFileMapInner {
    Single(String),
    Multi(HashMap<String, String>),
}

#[derive(Debug, Clone)]
pub struct PluginFileMap {
    inner: PluginFileMapInner,
}

impl PluginFileMap {
    pub fn resolve(&self) -> Option<&str> {
        match &self.inner {
            PluginFileMapInner::Single(file) => Some(file.as_str()),
            PluginFileMapInner::Multi(files) => files.get(current_platform()).map(|s| s.as_str()),
        }
    }
}

impl Serialize for PluginFileMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match &self.inner {
            PluginFileMapInner::Single(file) => serializer.serialize_str(file),
            PluginFileMapInner::Multi(files) => files.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for PluginFileMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct PluginFileVisitor;

        impl<'de> Visitor<'de> for PluginFileVisitor {
            type Value = PluginFileMap;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string or a map of platform to file path")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<PluginFileMap, E> {
                Ok(PluginFileMap {
                    inner: PluginFileMapInner::Single(v.to_string()),
                })
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> std::result::Result<PluginFileMap, M::Error> {
                let files: HashMap<String, String> =
                    HashMap::deserialize(de::value::MapAccessDeserializer::new(map))
                        .map_err(|e| de::Error::custom(e.to_string()))?;
                Ok(PluginFileMap {
                    inner: PluginFileMapInner::Multi(files),
                })
            }
        }

        deserializer.deserialize_any(PluginFileVisitor)
    }
}

#[derive(Debug, Clone, DeriveSerialize, DeriveDeserialize)]
pub struct PluginDependency {
    pub id: String,
    #[serde(rename = "version-code")]
    pub version_code: i64,
}

#[derive(Debug, Clone, DeriveSerialize, DeriveDeserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub file: PluginFileMap,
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

        let plugin_file = manifest.file.resolve().ok_or_else(|| {
            RuntimeError::InvalidPluginManifest(format!(
                "no matching plugin file for platform '{}'",
                current_platform()
            ))
        })?;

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
                .map(|e| e.name() == plugin_file)
                .unwrap_or(false)
        });
        if !plugin_file_exists {
            return Err(RuntimeError::InvalidPluginManifest(format!(
                "plugin file '{}' not found in archive",
                plugin_file
            )));
        }

        let temp_dir = std::env::temp_dir().join(format!("penguin_plugin_{}", manifest.id));
        std::fs::create_dir_all(&temp_dir)?;
        let plugin_path = temp_dir.join(plugin_file);

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.name() == plugin_file {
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
