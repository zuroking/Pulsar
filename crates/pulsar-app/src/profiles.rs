//! Saved click profiles.

use std::path::PathBuf;

use pulsar_core::model::Profile;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::storage::{data_dir, load_json, save_json};

/// Contents of `profiles.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfilesFile {
    pub profiles: Vec<Profile>,
    pub selected: Option<Uuid>,
}

impl ProfilesFile {
    /// Insert a new profile or replace the one with the same id.
    pub fn upsert(&mut self, profile: Profile) {
        match self
            .profiles
            .iter_mut()
            .find(|saved| saved.id == profile.id)
        {
            Some(saved) => *saved = profile,
            None => self.profiles.push(profile),
        }
    }

    /// Remove a profile and clear the selection if it pointed at it.
    pub fn remove(&mut self, id: Uuid) {
        self.profiles.retain(|saved| saved.id != id);
        if self.selected == Some(id) {
            self.selected = None;
        }
    }
}

fn profiles_path() -> Result<PathBuf, AppError> {
    Ok(data_dir()?.join("profiles.json"))
}

pub fn load() -> Result<ProfilesFile, AppError> {
    Ok(load_json(&profiles_path()?)?.unwrap_or_default())
}

pub fn save(file: &ProfilesFile) -> Result<(), AppError> {
    save_json(&profiles_path()?, file)
}

#[cfg(test)]
mod tests {
    use pulsar_core::model::{ClickAction, MouseButton, Position, Step};

    use super::*;

    fn sample(name: &str) -> Profile {
        Profile::new(
            name,
            vec![Step::new(
                Position::Cursor,
                MouseButton::Left,
                ClickAction::Click,
            )],
        )
    }

    #[test]
    fn upsert_replaces_and_remove_clears_selection() {
        let mut file = ProfilesFile::default();
        let profile = sample("one");
        file.upsert(profile.clone());
        assert_eq!(file.profiles.len(), 1);

        let mut renamed = profile.clone();
        renamed.name = "renamed".to_owned();
        file.upsert(renamed);
        assert_eq!(file.profiles.len(), 1);
        assert_eq!(file.profiles[0].name, "renamed");

        file.selected = Some(profile.id);
        file.remove(profile.id);
        assert!(file.profiles.is_empty());
        assert_eq!(file.selected, None);
    }
}
