//! Game Manager for Mac: where macOS keeps things, and how to find the games of each store.
//!
//! Ubisoft, Rockstar and Xbox have no store app for Mac. EA's app exists, but where it lists its games isn't known,
//! so those are added by hand.

pub mod app_store;
pub mod battlenet;
pub mod epic;
pub mod folders;
pub mod gog;
pub mod heroic;
pub mod itch;
pub mod steam;

use gm_core::folders::{Anchor, Folders};
use gm_core::list_store::{ListStore, RealWeb};
use gm_core::pc::{Installed, Pc};
use gm_core::stores::{Found, folders_in};
use gm_core::{file_ops::RealOps, registry::MemoryRegistry, running};
use std::path::PathBuf;

/// What the stores are looked for in. Nothing here ever changes anything.
pub struct Look<'a> {
    pub folders: &'a Folders,
    /// The Applications folders.
    pub applications: Vec<PathBuf>,
}

fn is_app(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
}

impl Look<'_> {
    pub fn support(&self, below: &str) -> PathBuf {
        self.folders.get(Anchor::UserLibrary).map(PathBuf::from).unwrap_or_default().join("Application Support").join(below)
    }

    /// Every app, also those one folder deeper.
    pub fn apps(&self) -> Vec<PathBuf> {
        let mut out = vec![];
        for p in self.applications.iter().flat_map(|a| folders_in(a)) {
            if is_app(&p) { out.push(p) } else { out.extend(folders_in(&p).into_iter().filter(|p| is_app(p))) }
        }
        out
    }

    pub fn find_all(&self) -> Installed {
        let steam = steam::folder(self);
        let mut found = Found::default();
        found.add("Steam", steam::find(steam.as_deref()));
        found.add("Epic Games", epic::find(self));
        found.add("GOG", Ok(gog::find(self)));
        found.add("Battle.net", Ok(battlenet::find(self)));
        found.add("itch.io", Ok(itch::find(self)));
        found.add("Heroic", Ok(heroic::find(self)));
        found.add("App Store", Ok(app_store::find(self)));
        Installed { found: found.without_repeats(), steam }
    }
}

/// macOS keeps the files in Preferences in memory as well, and would write the old ones back. Its helper is told to
/// start afresh, which it does by itself whenever it's asked for a setting again.
pub fn after_change(files: &[PathBuf]) {
    let is_preference = |p: &PathBuf| p.components().any(|c| c.as_os_str() == "Preferences") && p.extension().is_some_and(|e| e == "plist");
    if cfg!(target_os = "macos") && files.iter().any(is_preference) {
        let run = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).output();
        let worked = |args: &[&str]| run("/bin/kill", args).is_ok_and(|o| o.status.success());
        let Ok(helpers) = run("/usr/bin/pgrep", &["-x", "cfprefsd"]) else { return };
        for helper in String::from_utf8_lossy(&helpers.stdout).split_whitespace() {
            // The system's own helper and other people's can't be stopped, and don't hold this person's settings.
            if worked(&[helper]) {
                // One that is still closing would go on giving out the old settings.
                for _ in 0..60 {
                    if !worked(&["-0", helper]) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
    }
}

pub fn this_pc() -> Option<Pc> {
    let known = folders::this_pc()?;
    let data_dir = known.get(Anchor::UserLibrary)?.join("Application Support").join("GameManager");
    let applications = vec![PathBuf::from("/Applications"), known.get(Anchor::UserHome)?.join("Applications")];
    let for_games = known.clone();
    Some(Pc {
        folders: known,
        registry: Box::new(MemoryRegistry::default()),
        running: Box::new(running::Programs(running::all)),
        ops: Box::new(RealOps),
        find_games: Box::new(move || Look { folders: &for_games, applications: applications.clone() }.find_all()),
        after_change,
        lists: ListStore::new(data_dir.join("List"), Box::new(RealWeb)),
        backups: Pc::backups_in(&data_dir),
        data_dir,
    })
}
