//! Games from GOG on a Mac, with or without GOG Galaxy.

use crate::Look;
use gm_core::stores::{Game, Store, gog};

pub fn find(look: &Look) -> Vec<Game> {
    let read = |app: std::path::PathBuf| {
        let (id, name) = gog::info_in(&app.join("Contents/Resources"))?;
        Some(Game::new(Store::Gog, id, name, Some(app)))
    };
    look.apps().into_iter().filter_map(read).collect()
}
