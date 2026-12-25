//! Epic Games on Windows: the launcher that most people have, and the new one.

use crate::Look;
use gm_core::folders::Anchor;
use gm_core::stores::{Game, epic};
use std::io;

pub fn find(look: &Look) -> io::Result<Vec<Game>> {
    let mut out = vec![];
    if let Some(data) = look.folders.get(Anchor::ProgramData) {
        out = epic::older_launcher(&data.join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests"))?;
    }
    if let Some(local) = look.folders.get(Anchor::Local) {
        out.extend(epic::new_launcher(&local.join("com.epicgames.eglv2"))?.into_iter().map(|(game, _)| game));
    }
    Ok(out)
}
