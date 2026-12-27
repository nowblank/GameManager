//! Game Manager for Linux: where Linux keeps things, and how to find the games of each store and launcher.
//!
//! EA, Ubisoft, Battle.net and Rockstar have no launcher for Linux. Their games are found through Lutris or Heroic.

pub mod epic;
pub mod folders;
pub mod gog;
pub mod heroic;
pub mod itch;
pub mod lutris;
pub mod steam;

use gm_core::folders::{Anchor, Folders};
use gm_core::list_store::{ListStore, RealWeb};
use gm_core::pc::{Installed, Pc};
use gm_core::stores::Found;
use gm_core::{file_ops::RealOps, registry::MemoryRegistry, running};
use std::path::PathBuf;

/// What the stores are looked for in. Nothing here ever changes anything.
pub struct Look<'a> {
    pub folders: &'a Folders,
}

impl Look<'_> {
    /// Below the home folder.
    pub fn home(&self, below: &str) -> PathBuf {
        self.folders.get(Anchor::UserHome).map(PathBuf::from).unwrap_or_default().join(below)
    }

    pub fn config(&self, below: &str) -> PathBuf {
        self.folders.get(Anchor::UserConfig).map_or_else(|| self.home(".config"), PathBuf::from).join(below)
    }

    pub fn data(&self, below: &str) -> PathBuf {
        self.folders.get(Anchor::UserData).map_or_else(|| self.home(".local/share"), PathBuf::from).join(below)
    }

    /// The folders of a game that runs in Proton or Wine. Its Linux places stay in, since many games exist for both.
    pub fn in_wine(&self, prefix: &std::path::Path, native: &Folders) -> Option<Folders> {
        Some(Folders::from_wine(prefix, self.folders)?.with(native))
    }

    pub fn find_all(&self) -> Installed {
        let steams = steam::folders(self);
        let mut found = Found::default();
        for (root, native) in &steams {
            found.add("Steam", steam::find(self, root, native.as_ref()));
        }
        found.add("Epic Games", epic::find(self));
        found.add("GOG", Ok(gog::find(self)));
        found.add("itch.io", Ok(itch::find(self)));
        found.add("Heroic", Ok(heroic::find(self)));
        found.add("Lutris", Ok(lutris::find(self)));
        Installed { found: found.without_repeats(), steam: steams.into_iter().next().map(|s| s.0) }
    }
}

pub fn this_pc() -> Option<Pc> {
    let known = folders::this_pc()?;
    let data_dir = known.get(Anchor::UserData)?.join("GameManager");
    let for_games = known.clone();
    Some(Pc {
        folders: known,
        registry: Box::new(MemoryRegistry::default()),
        running: Box::new(running::Programs(running::all)),
        ops: Box::new(RealOps),
        find_games: Box::new(move || Look { folders: &for_games }.find_all()),
        after_change: |_| {},
        lists: ListStore::new(data_dir.join("List"), Box::new(RealWeb)),
        backups: Pc::backups_in(&data_dir),
        data_dir,
    })
}
