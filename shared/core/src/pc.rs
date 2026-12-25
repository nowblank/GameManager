//! Everything the app needs from the computer it runs on. Each system's folder builds one, and so do the tests.

use crate::backup::BackupStore;
use crate::changer::Changer;
use crate::file_ops::FileOps;
use crate::folders::Folders;
use crate::list_store::ListStore;
use crate::registry::Registry;
use crate::running::RunningPrograms;
use crate::save_pack::SavePack;
use crate::stores::Found;
use std::path::{Path, PathBuf};

/// The installed games, and the main Steam folder.
pub struct Installed {
    pub found: Found,
    pub steam: Option<PathBuf>,
}

pub struct Pc {
    pub folders: Folders,
    pub registry: Box<dyn Registry>,
    pub running: Box<dyn RunningPrograms>,
    pub ops: Box<dyn FileOps>,
    /// Looks through every store of this system.
    pub find_games: Box<dyn Fn() -> Installed + Send + Sync>,
    /// Told about the files that changed, for systems that remember settings elsewhere too.
    pub after_change: fn(&[PathBuf]),
    /// Where the app keeps its own things.
    pub data_dir: PathBuf,
    pub lists: ListStore,
    pub backups: BackupStore,
}

impl Pc {
    pub fn changer(&self) -> Changer<'_> {
        Changer { backups: &self.backups, registry: &*self.registry, ops: &*self.ops, running: &*self.running, after: self.after_change }
    }

    pub fn packs(&self) -> SavePack<'_> {
        SavePack { registry: &*self.registry, ops: &*self.ops, staging: self.data_dir.join("Temp") }
    }

    pub fn backups_in(data_dir: &Path) -> BackupStore {
        BackupStore { folder: data_dir.join("Backups") }
    }
}
