//! The backups folder. Each backup is an ordinary folder that can be opened and read without this app.

use crate::file_ops::{Marks, patiently};
use crate::folders::{Anchor, DataPath};
use crate::names;
use crate::registry::RegKey;
use crate::scan::Kind;
use chrono::{DateTime, FixedOffset, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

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
    /// The places the user had added by hand that these files are from. With this note a backup can be restored even
    /// when the app's settings are lost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picked: Vec<PathBuf>,
}

impl Backup {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.registry.is_empty()
    }
}

/// How far the copying has got, for the window to show.
#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    pub fn start(&self, total: u64) {
        self.done.store(0, Relaxed);
        self.total.store(total, Relaxed);
    }

    pub fn add(&self, bytes: u64) {
        self.done.fetch_add(bytes, Relaxed);
    }

    /// Bytes done and bytes in all. Nothing is going on when the second one is 0.
    pub fn now(&self) -> (u64, u64) {
        let total = self.total.load(Relaxed);
        (self.done.load(Relaxed).min(total), total)
    }
}

pub struct BackupStore {
    pub folder: PathBuf,
    pub progress: Progress,
    work: Mutex<()>,
    /// What was read before, with the time and size of the file it came from. Some descriptions name thousands of files.
    known: Mutex<HashMap<PathBuf, (SystemTime, u64, Backup)>>,
}

const INFO: &str = "backup.json";
/// How the name of a backup begins once it's being deleted. An id never starts with a dot.
const GOING: &str = ".deleting-";

impl BackupStore {
    pub fn new(folder: PathBuf) -> BackupStore {
        BackupStore { folder, progress: Progress::default(), work: Mutex::default(), known: Mutex::default() }
    }

    /// Held during every change. Without it, looking for half-made backups could throw away the one being made.
    pub fn one_at_a_time(&self) -> MutexGuard<'_, ()> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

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
        self.forget(&dir);
        patiently(|| fs::rename(&temp, dir.join(INFO)))
    }

    fn forget(&self, dir: &Path) {
        self.known.lock().unwrap_or_else(PoisonError::into_inner).remove(dir);
    }

    fn read(&self, dir: PathBuf) -> Option<Backup> {
        let info = dir.join(INFO);
        let meta = fs::metadata(&info).ok()?;
        let (time, size) = (meta.modified().ok()?, meta.len());
        if let Some((_, _, b)) = self.known.lock().unwrap_or_else(PoisonError::into_inner).get(&dir).filter(|k| (k.0, k.1) == (time, size)) {
            return Some(b.clone());
        }
        let b: Backup = serde_json::from_slice(&fs::read(info).ok()?).ok()?;
        self.known.lock().unwrap_or_else(PoisonError::into_inner).insert(dir, (time, size, b.clone()));
        Some(b)
    }

    /// All backups, newest first. Folders that can't be read are passed over.
    pub fn list(&self) -> Vec<Backup> {
        let mut out: Vec<Backup> = fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let b = self.read(e.path())?;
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
        // First out of the way in one step. If a file inside is open somewhere, the backup stays whole.
        let going = self.folder.join(format!("{GOING}{id}"));
        self.forget(&dir);
        patiently(|| fs::rename(&dir, &going))?;
        make_deletable(&going);
        // The backup is gone from here on. If a part is still in use, the next start clears it away.
        let _ = fs::remove_dir_all(going);
        Ok(())
    }

    /// Finishes deleting what a power cut or an open file left behind.
    pub fn sweep(&self) {
        for e in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            if e.file_name().to_str().is_some_and(|n| n.starts_with(GOING)) && e.file_type().is_ok_and(|t| t.is_dir()) {
                make_deletable(&e.path());
                let _ = fs::remove_dir_all(e.path());
            }
        }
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
