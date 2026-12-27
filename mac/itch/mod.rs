//! The itch app on a Mac.

use crate::Look;
use gm_core::stores::{Game, itch};

pub fn find(look: &Look) -> Vec<Game> {
    itch::find(&look.support("itch"))
}
