//! Heroic on a Mac, for games from Epic, GOG and Amazon. Windows games run in Wine or in a CrossOver bottle.

use crate::Look;
use gm_core::folders::{Anchor, Folders};
use gm_core::names;
use gm_core::stores::Game;
use gm_core::stores::heroic::{self, Wine};
use std::path::PathBuf;

pub fn find(look: &Look) -> Vec<Game> {
    let legendary = look.folders.get(Anchor::UserHome).map(|h| h.join(".config/legendary"));
    let more: Vec<PathBuf> = legendary.into_iter().collect();
    let mut out = vec![];
    for g in heroic::read(&look.support("heroic"), &more) {
        let prefix = match &g.wine {
            Some(Wine::Prefix(p)) => Some(p.clone()),
            Some(Wine::Bottle(name)) if names::is_plain_name(name, false) => Some(look.support("CrossOver/Bottles").join(name)),
            _ => None,
        };
        let folders = prefix.and_then(|p| Some(Folders::from_wine(&p, look.folders)?.with(look.folders)));
        out.push(Game { folders, via: Some("Heroic"), ..Game::new(g.store, g.id, g.name, Some(g.install)) });
    }
    out
}
