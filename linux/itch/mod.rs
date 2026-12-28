//! The itch app on Linux.

use crate::Look;
use gm_core::stores::{Game, itch};

pub fn find(look: &Look) -> Vec<Game> {
    itch::find(&look.config("itch"))
}
