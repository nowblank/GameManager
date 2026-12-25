//! The Epic Games Launcher on a Mac.

use crate::Look;
use gm_core::stores::{Game, epic};
use std::io;

pub fn find(look: &Look) -> io::Result<Vec<Game>> {
    epic::older_launcher(&look.support("Epic/EpicGamesLauncher/Data/Manifests"))
}
