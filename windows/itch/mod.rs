//! The itch app on Windows.

use crate::Look;
use gm_core::folders::Anchor;
use gm_core::stores::{Game, itch};

pub fn find(look: &Look) -> Vec<Game> {
    look.folders.get(Anchor::Roaming).map(|r| itch::find(&r.join("itch"))).unwrap_or_default()
}
