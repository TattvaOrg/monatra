use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{Output, Transform};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedOutput {
    pub name: String,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub refresh_mhz: Option<u32>,
    pub scale: f64,
    pub transform: Transform,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileStore {
    pub profiles: BTreeMap<String, Vec<SavedOutput>>,
}

pub fn default_profiles_path() -> Result<PathBuf, String> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Ok(PathBuf::from(xdg).join("monatra").join("profiles.json"));
    }

    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    Ok(PathBuf::from(home)
        .join(".config")
        .join("monatra")
        .join("profiles.json"))
}

pub fn load_profiles(path: &Path) -> Result<ProfileStore, String> {
    if !path.exists() {
        return Ok(ProfileStore::default());
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("failed to parse {}: {e}", path.display()))
}

pub fn save_profiles(path: &Path, store: &ProfileStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(store)
        .map_err(|e| format!("failed to serialize profiles: {e}"))?;
    fs::write(path, format!("{body}\n"))
        .map_err(|e| format!("failed to write {}: {e}", path.display()))
}

pub fn snapshot_outputs(outputs: &[Output]) -> Vec<SavedOutput> {
    outputs
        .iter()
        .map(|o| {
            let mode = o.selected_mode();
            SavedOutput {
                name: o.name.clone(),
                enabled: o.enabled,
                x: o.x,
                y: o.y,
                width: mode.map(|m| m.width),
                height: mode.map(|m| m.height),
                refresh_mhz: mode.map(|m| m.refresh_mhz),
                scale: o.scale,
                transform: o.transform,
            }
        })
        .collect()
}

pub fn apply_saved_profile(outputs: &mut [Output], saved: &[SavedOutput]) {
    for entry in saved {
        if let Some(target) = outputs.iter_mut().find(|o| o.name == entry.name) {
            target.enabled = entry.enabled;
            target.x = entry.x;
            target.y = entry.y;
            target.scale = entry.scale;
            target.transform = entry.transform;

            if let (Some(w), Some(h)) = (entry.width, entry.height) {
                let exact = entry.refresh_mhz.and_then(|hz| {
                    target
                        .modes
                        .iter()
                        .position(|m| m.width == w && m.height == h && m.refresh_mhz == hz)
                });
                let fallback = target
                    .modes
                    .iter()
                    .position(|m| m.width == w && m.height == h);
                if let Some(idx) = exact.or(fallback) {
                    target.current_mode = Some(idx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mode;

    #[test]
    fn round_trips_profile_store() {
        let dir = std::env::temp_dir().join("monatra_test_profiles");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("profiles.json");

        let out = Output {
            name: "HDMI-A-1".to_string(),
            make: "Sharp".to_string(),
            model: "Sharp TV".to_string(),
            enabled: true,
            x: 1366,
            y: 0,
            logical_width: 1920,
            logical_height: 1080,
            scale: 1.0,
            transform: Transform::Normal,
            current_mode: Some(0),
            modes: vec![Mode {
                width: 1920,
                height: 1080,
                refresh_mhz: 60000,
                is_preferred: true,
            }],
        };

        let mut store = ProfileStore::default();
        store.profiles.insert(
            "tv-right".to_string(),
            snapshot_outputs(std::slice::from_ref(&out)),
        );
        save_profiles(&path, &store).expect("save should succeed");

        let loaded = load_profiles(&path).expect("load should succeed");
        assert_eq!(loaded, store);

        let mut modified = vec![Output {
            x: 0,
            enabled: false,
            ..out
        }];
        apply_saved_profile(&mut modified, &loaded.profiles["tv-right"]);
        assert_eq!(modified[0].x, 1366);
        assert!(modified[0].enabled);

        let _ = fs::remove_dir_all(&dir);
    }
}
