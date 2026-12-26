//! What the app remembers between starts.

use gm_core::added::AddedPlace;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AddedGame {
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    /// Games the user matched by hand, from the game's key to its name in the location list. No name means that the
    /// game isn't in the list.
    pub matches: BTreeMap<String, String>,
    pub added: Vec<AddedGame>,
    /// Places the user added, from the game's key. Those taken off again stay in here, marked as removed.
    pub places: BTreeMap<String, Vec<AddedPlace>>,
}

impl Settings {
    pub fn load(data_dir: &Path) -> Settings {
        let read = |name: &str| std::fs::read(data_dir.join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok());
        read("settings.json").or_else(|| read("settings.json.old")).unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let temp = data_dir.join("settings.json.new");
        std::fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        let now = data_dir.join("settings.json");
        // Restoring an added folder needs what is in here, so keep the last good one in case this gets damaged.
        if std::fs::read(&now).is_ok_and(|b| serde_json::from_slice::<Settings>(&b).is_ok()) {
            let _ = std::fs::copy(&now, data_dir.join("settings.json.old"));
        }
        std::fs::rename(temp, now)
    }
}
