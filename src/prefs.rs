use super::{Language, Problem};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    // Missing in automatic mode. Old preference files with a language string
    // keep that explicit choice, even when saving unrelated preferences.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    pub theme: Appearance,
    pub colors: Vec<u32>,
    pub tools: bool,
    pub recent: Vec<PathBuf>,
}
pub fn system_language() -> Language {
    #[cfg(not(target_arch = "wasm32"))]
    let tag = sys_locale::get_locale().unwrap_or_default();
    #[cfg(target_arch = "wasm32")]
    let tag = crate::browser::locale();
    Language::detect(&tag)
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: None,
            theme: Appearance::System,
            colors: Vec::new(),
            tools: true,
            recent: Vec::new(),
        }
    }
}
impl Preferences {
    pub fn load() -> (Self, Option<Problem>) {
        let Some(raw) = crate::platform::settings() else {
            return (Self::default(), None);
        };
        let Ok(mut prefs) = serde_json::from_str::<Self>(&raw) else {
            return (Self::default(), Some(Problem::Settings));
        };
        prefs.colors.retain(|c| *c <= 0xffffff);
        prefs.colors.truncate(7);
        prefs.recent.retain(|p| {
            p.is_absolute() && p.to_str().is_some_and(|s| !s.chars().any(char::is_control))
        });
        prefs.recent.truncate(10);
        #[cfg(target_arch = "wasm32")]
        prefs.recent.clear();
        (prefs, None)
    }
    pub fn save(&self) -> Result<(), Problem> {
        let json = serde_json::to_string(self).map_err(|_| Problem::Settings)?;
        crate::platform::save_settings(&json)
    }
    pub fn use_color(&mut self, c: u32) {
        self.colors.retain(|&v| v != c);
        self.colors.insert(0, c);
        self.colors.truncate(7);
    }
}
