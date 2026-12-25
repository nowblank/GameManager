//! GOG on Windows. Its installers write each game in the registry, with or without GOG Galaxy.

use crate::{Look, MACHINE};
use gm_core::stores::{Game, Store};

pub fn find(look: &Look) -> Vec<Game> {
    let mut out = vec![];
    for software in MACHINE {
        let root = format!("{software}/GOG.com/Games");
        for id in look.keys(&root) {
            let key = format!("{root}/{id}");
            // An add-on depends on its game.
            if look.registry.value(&key, "dependsOn").is_some() {
                continue;
            }
            if let (Some(name), Some(install)) = (look.registry.value(&key, "gameName"), look.folder(&key, "path")) {
                out.push(Game::new(Store::Gog, id, name, Some(install)));
            }
        }
    }
    out
}
