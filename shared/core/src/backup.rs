//! The backups folder. Each backup is an ordinary folder that can be opened and read without this app.

use crate::file_ops::Marks;
use crate::folders::{Anchor, DataPath};
use crate::names;
use crate::registry::RegKey;
use crate::scan::Kind;
use chrono::{DateTime, FixedOffset, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    ResetSettings,
    ClearCache,
    ClearSaves,
    ClearUnsorted,
    ClearEverything,
    BeforeImport,
    BeforeRestore,
}

impl Reason {
    /// Whether the button behind this may take such data. A button never takes more than its name says.
    pub fn takes(self, kind: Kind) -> bool {
        match self {
            Reason::ResetSettings => kind == Kind::Settings,
            Reason::ClearCache => kind == Kind::Cache,
            Reason::ClearSaves => matches!(kind, Kind::Save | Kind::LooksLikeSave),
            Reason::ClearUnsorted => matches!(kind, Kind::Unknown | Kind::Mixed),
            _ => true,
        }
    }
}

/// How far the work behind a backup got, so an interruption can be noticed and undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    /// Still copying. Nothing on the computer has been changed yet.
    Copying,
    /// The copy is complete and the app was changing files. Finding this at the start means it was interrupted.
    Changing,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SavedFile {
    pub path: DataPath,
    pub size: u64,
    pub sha256: String,
    pub modified_utc: DateTime<Utc>,
    pub attributes: Marks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SavedKey {
    pub path: String,
    pub key: RegKey,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Backup {
    pub version: u32,
    pub id: String,
    pub game_key: String,
    pub game_name: String,
    pub data_name: String,
    #[serde(default)]
    pub install_dir: Option<PathBuf>,
    /// The game's own folders, when it had a set of its own, so a backup still works after the game is removed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<Anchor, PathBuf>,
    pub reason: Reason,
    pub created: DateTime<FixedOffset>,
    pub state: State,
    #[serde(default)]
    pub includes_saves: bool,
    #[serde(default)]
    pub files: Vec<SavedFile>,
    #[serde(default)]
    pub registry: Vec<SavedKey>,
    /// Files an import or a restore was adding that weren't there before.
    #[serde(default)]
    pub added: Vec<DataPath>,
}

impl Backup {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.registry.is_empty()
    }
}

pub struct BackupStore {
    pub folder: PathBuf,
}

const INFO: &str = "backup.json";

impl BackupStore {
    pub fn folder_of(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }

    pub fn stored_file(&self, id: &str, path: &DataPath) -> PathBuf {
        let mut p = self.folder_of(id).join("files").join(format!("{:?}", path.anchor));
        p.extend(path.steps());
        p
    }

    pub fn new_id(game: &str, reason: Reason) -> String {
        let mut name = String::new();
        for c in game.chars() {
            if c.is_ascii_alphanumeric() {
                name.push(c);
            } else if !name.ends_with('-') && !name.is_empty() {
                name.push('-');
            }
        }
        name.truncate(40);
        let name = if name.trim_matches('-').is_empty() { "game" } else { name.trim_matches('-') };
        let random = uuid::Uuid::new_v4().simple().to_string();
        format!("{}_{name}_{reason:?}_{}", Local::now().format("%Y-%m-%d_%H-%M-%S"), &random[..4])
    }

    pub fn save(&self, backup: &Backup) -> io::Result<()> {
        let dir = self.folder_of(&backup.id);
        fs::create_dir_all(&dir)?;
        let temp = dir.join("backup.json.new");
        let mut f = File::create(&temp)?;
        f.write_all(&serde_json::to_vec_pretty(backup)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(temp, dir.join(INFO))
    }

    /// All backups, newest first. Folders that can't be read are passed over.
    pub fn list(&self) -> Vec<Backup> {
        let mut out: Vec<Backup> = fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let b: Backup = serde_json::from_slice(&fs::read(e.path().join(INFO)).ok()?).ok()?;
                (b.version == 1 && e.file_name().to_str() == Some(&b.id)).then_some(b)
            })
            .collect();
        out.sort_by_key(|b| std::cmp::Reverse(b.created));
        out
    }

    /// Removes one backup for good. Only ever deletes a folder directly inside the backups folder.
    pub fn delete(&self, id: &str) -> io::Result<()> {
        let refuse = || io::Error::new(io::ErrorKind::InvalidInput, "this isn't a backup made by the app");
        if !names::is_plain_name(id, true) {
            return Err(refuse());
        }
        let dir = self.folder_of(id);
        let Ok(meta) = fs::symlink_metadata(&dir) else { return Ok(()) };
        if names::is_link(&meta) || !meta.is_dir() || !dir.join(INFO).is_file() {
            return Err(refuse());
        }
        make_deletable(&dir);
        fs::remove_dir_all(dir)
    }
}

/// Copies of read-only files are read-only too, and Windows won't delete those.
fn make_deletable(dir: &Path) {
    #[cfg(windows)]
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            make_deletable(&e.path());
        } else if meta.permissions().readonly() {
            let mut p = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = fs::set_permissions(e.path(), p);
        }
    }
    #[cfg(not(windows))]
    let _ = dir;
}
