//! Game Manager for Windows: where Windows keeps things, and how to find the games of each store.

pub mod amazon;
pub mod battlenet;
pub mod ea;
pub mod epic;
#[cfg(windows)]
pub mod folders;
pub mod gog;
pub mod itch;
pub mod programs;
#[cfg(windows)]
pub mod registry;
pub mod riot;
pub mod rockstar;
pub mod steam;
pub mod ubisoft;
pub mod xbox;

use gm_core::folders::Folders;
use gm_core::names;
use gm_core::pc::Installed;
use gm_core::registry::Registry;
use gm_core::stores::Found;
use std::path::PathBuf;

/// The two places where programs for all users write their settings.
pub const MACHINE: [&str; 2] = ["HKEY_LOCAL_MACHINE/SOFTWARE/WOW6432Node", "HKEY_LOCAL_MACHINE/SOFTWARE"];

/// What the stores are looked for in. Nothing here ever changes anything.
pub struct Look<'a> {
    pub registry: &'a dyn Registry,
    pub folders: &'a Folders,
    pub drives: Vec<PathBuf>,
}

impl Look<'_> {
    /// A folder that a program wrote in the registry, if it's still there.
    pub fn folder(&self, key: &str, name: &str) -> Option<PathBuf> {
        names::folder_from_text(&self.registry.value(key, name)?)
    }

    /// The names of the keys inside a key.
    pub fn keys(&self, key: &str) -> Vec<String> {
        self.registry.peek(key).map(|p| p.keys).unwrap_or_default()
    }

    pub fn find_all(&self) -> Installed {
        let programs = programs::all(self);
        let steam = steam::folder(self);
        let mut found = Found::default();
        found.add("Steam", steam::find(steam.as_deref()));
        found.add("Epic Games", epic::find(self));
        found.add("GOG", Ok(gog::find(self)));
        found.add("Ubisoft", Ok(ubisoft::find(self, &programs)));
        found.add("EA", Ok(ea::find(self, &programs)));
        found.add("Battle.net", Ok(battlenet::find(&programs)));
        found.add("Rockstar", Ok(rockstar::find(&programs)));
        found.add("Xbox", Ok(xbox::find(self)));
        found.add("Amazon Games", Ok(amazon::find(&programs)));
        found.add("Riot Games", Ok(riot::find(&programs)));
        found.add("itch.io", Ok(itch::find(self)));
        Installed { found: found.without_repeats(), steam }
    }
}

#[cfg(windows)]
pub fn this_pc() -> gm_core::pc::Pc {
    use gm_core::{file_ops::RealOps, folders::Anchor, list_store::{ListStore, RealWeb}, pc::Pc, running};
    let known = folders::this_pc();
    let data_dir = known.get(Anchor::Local).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("GameManager");
    let for_games = known.clone();
    Pc {
        folders: known,
        registry: Box::new(registry::WindowsRegistry),
        running: Box::new(running::Programs(running::all)),
        ops: Box::new(RealOps),
        find_games: Box::new(move || Look { registry: &registry::WindowsRegistry, folders: &for_games, drives: folders::fixed_drives() }.find_all()),
        after_change: |_| {},
        lists: ListStore::new(data_dir.join("List"), Box::new(RealWeb)),
        backups: Pc::backups_in(&data_dir),
        data_dir,
    }
}
