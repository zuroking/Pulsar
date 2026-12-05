//! Persisted application settings.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::hotkey_binding::{HotkeyBinding, default_emergency_stop, default_start_stop};
use crate::storage::{data_dir, load_json, save_json};

/// UI theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// UI language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Ru,
}

/// Everything persisted in `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: Theme,
    /// `None` until the user picks one: the UI follows the OS language.
    pub language: Option<Language>,
    pub hotkey_start_stop: HotkeyBinding,
    pub hotkey_emergency_stop: HotkeyBinding,
    pub always_on_top: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            language: None,
            hotkey_start_stop: default_start_stop(),
            hotkey_emergency_stop: default_emergency_stop(),
            always_on_top: false,
        }
    }
}

fn settings_path() -> Result<PathBuf, AppError> {
    Ok(data_dir()?.join("settings.json"))
}

pub fn load() -> Result<AppSettings, AppError> {
    Ok(load_json(&settings_path()?)?.unwrap_or_default())
}

pub fn save(settings: &AppSettings) -> Result<(), AppError> {
    save_json(&settings_path()?, settings)
}
