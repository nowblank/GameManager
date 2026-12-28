//! What the app remembers between starts.

use gm_core::added::AddedPlace;
use gm_core::file_ops::patiently;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AddedGame {
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
}

/// Light or dark, for people who don't want what their system says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Colours {
    Light,
    Dark,
}

/// How the window was when it closed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Shape {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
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
    /// The words for newcomers have been read.
    pub welcomed: bool,
    /// The game that was open last.
    pub last: Option<String>,
    pub zoom: Option<f32>,
    pub colours: Option<Colours>,
    pub window: Option<Shape>,
}

const NAME: &str = "settings.json";
const OLD: &str = "settings.json.old";
const DAMAGED: &str = "settings-damaged.json";

impl Settings {
    pub fn load(data_dir: &Path) -> Settings {
        Settings::open(data_dir).0
    }

    /// Also says so when something may be missing. A damaged file is set aside, never thrown away.
    pub fn open(data_dir: &Path) -> (Settings, Option<String>) {
        let read = |name: &str| patiently(|| fs::read(data_dir.join(name)));
        let old = || read(OLD).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let now = match read(NAME) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (old().unwrap_or_default(), None),
            Err(e) => Err(e),
            Ok(b) => serde_json::from_slice(&b).map_err(io::Error::from),
        };
        if let Ok(s) = now {
            return (s, None);
        }
        let _ = fs::copy(data_dir.join(NAME), data_dir.join(DAMAGED));
        match old() {
            Some(s) => (s, Some("The app's own settings were damaged, so it went back to the copy before. A game or folder you added last may be missing from the list. Your backups are fine.".into())),
            None => (Settings::default(), Some("The app's own settings were damaged. Games and folders you added have to be added again. Your backups are fine.".into())),
        }
    }

    pub fn save(&self, data_dir: &Path) -> io::Result<()> {
        fs::create_dir_all(data_dir)?;
        let temp = data_dir.join("settings.json.new");
        let mut f = File::create(&temp)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        drop(f);
        let now = data_dir.join(NAME);
        // Keep the last good one in case this gets damaged.
        if fs::read(&now).is_ok_and(|b| serde_json::from_slice::<Settings>(&b).is_ok()) {
            let _ = fs::copy(&now, data_dir.join(OLD));
        }
        patiently(|| fs::rename(&temp, &now))
    }
}
