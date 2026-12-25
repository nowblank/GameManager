//! Steam on Linux: installed the usual way, as a Flatpak or as a Snap.

use crate::Look;
use gm_core::folders::{Anchor, Folders};
use gm_core::names;
use gm_core::stores::{Game, Store, steam};
use std::io;
use std::path::{Path, PathBuf};

/// Every Steam folder, and the home folder it gives to Linux games when that isn't the real one.
pub fn folders(look: &Look) -> Vec<(PathBuf, Option<Folders>)> {
    let flatpak = look.home(".var/app/com.valvesoftware.Steam");
    let snap = look.home("snap/steam/common");
    let mut out: Vec<(PathBuf, Option<Folders>)> = vec![];
    let tries = [
        (look.home(".steam/steam"), None),
        (look.data("Steam"), None),
        (flatpak.join(".steam/steam"), Some(&flatpak)),
        (flatpak.join(".local/share/Steam"), Some(&flatpak)),
        (snap.join(".local/share/Steam"), Some(&snap)),
    ];
    for (root, home) in tries {
        if let Some(root) = names::existing_folder(&root).filter(|r| r.join("steamapps").is_dir())
            && !out.iter().any(|(r, _)| *r == root)
        {
            out.push((root, home.map(|h| home_in(h))));
        }
    }
    out
}

fn home_in(home: &Path) -> Folders {
    let at = [(Anchor::UserConfig, home.join(".config")), (Anchor::UserData, home.join(".local/share")), (Anchor::UserHome, home.to_path_buf())];
    Folders { at: at.into(), protected: vec![home.join(".local"), home.join(".steam")], ..Folders::default() }
}

pub fn find(look: &Look, root: &Path, native: Option<&Folders>) -> io::Result<Vec<Game>> {
    let mut out = vec![];
    for app in steam::apps(root)? {
        // Proton makes a small Windows for each Windows game the first time it starts.
        let prefix = app.steamapps.join("compatdata").join(&app.id).join("pfx");
        let folders = look.in_wine(&prefix, native.unwrap_or(look.folders)).or_else(|| native.cloned());
        out.push(Game { steam: Some(root.to_path_buf()), folders, ..Game::new(Store::Steam, app.id, app.name, Some(app.install)) });
    }
    Ok(out)
}
