use std::collections::HashMap;

use crate::Result;

pub struct LocalizationManager {
    translations: HashMap<String, HashMap<String, String>>,
    fallback_language: String,
}

impl LocalizationManager {
    pub fn new() -> Self {
        Self {
            translations: HashMap::new(),
            fallback_language: "en_us".to_string(),
        }
    }

    pub fn set_fallback_language(&mut self, lang: &str) {
        self.fallback_language = lang.to_string();
    }

    pub fn register_translations(&mut self, lang: &str, json_content: &str) -> Result<()> {
        let entries: HashMap<String, String> = serde_json::from_str(json_content)?;
        let lang_map = self
            .translations
            .entry(lang.to_string())
            .or_insert_with(HashMap::new);
        lang_map.extend(entries);
        Ok(())
    }

    pub fn has_language(&self, lang: &str) -> bool {
        self.translations.contains_key(lang)
    }

    pub fn list_languages(&self) -> Vec<String> {
        self.translations.keys().cloned().collect()
    }

    pub fn translate(&self, lang: &str, key: &str, format_args: &[&str]) -> String {
        let template = self
            .translations
            .get(lang)
            .and_then(|map| map.get(key))
            .or_else(|| {
                self.translations
                    .get(&self.fallback_language)
                    .and_then(|map| map.get(key))
            });

        match template {
            Some(template) => {
                let mut result = template.to_string();
                for arg in format_args {
                    if let Some(pos) = result.find("{}") {
                        result.replace_range(pos..pos + 2, arg);
                    } else {
                        break;
                    }
                }
                result
            }
            None => key.to_string(),
        }
    }
}

impl Default for LocalizationManager {
    fn default() -> Self {
        Self::new()
    }
}
