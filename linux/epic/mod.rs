//! Epic's own launcher for Linux, a preview since October 2026. Heroic is the other way to play Epic games.

use crate::Look;
use gm_core::stores::{Game, epic};
use std::io;

pub fn find(look: &Look) -> io::Result<Vec<Game>> {
    let mut out = vec![];
    for root in [look.data("com.epicgames.eglv2"), look.home(".var/app/com.epicgames.eglv2/data/com.epicgames.eglv2")] {
        for (game, prefix) in epic::new_launcher(&root)? {
            out.push(Game { folders: look.in_wine(&prefix, look.folders), ..game });
        }
    }
    Ok(out)
}
