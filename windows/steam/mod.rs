//! Steam on Windows. The registry says where it is, and the rest is the same on every system.

use crate::{Look, MACHINE};
use gm_core::stores::{Game, Store, steam};
use std::io;
use std::path::{Path, PathBuf};

pub fn folder(look: &Look) -> Option<PathBuf> {
    look.folder("HKEY_CURRENT_USER/Software/Valve/Steam", "SteamPath")
        .or_else(|| MACHINE.iter().find_map(|m| look.folder(&format!("{m}/Valve/Steam"), "InstallPath")))
}

pub fn find(steam: Option<&Path>) -> io::Result<Vec<Game>> {
    let Some(root) = steam else { return Ok(vec![]) };
    let apps = steam::apps(root)?;
    Ok(apps.into_iter().map(|a| Game { steam: Some(root.to_path_buf()), ..Game::new(Store::Steam, a.id, a.name, Some(a.install)) }).collect())
}
