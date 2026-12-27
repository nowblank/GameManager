//! The itch app, which works the same on every system. It leaves a small note inside each game it installs.

use super::{Game, Store, folders_in};
use crate::names;
use flate2::read::GzDecoder;
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// The notes list every file of a game, so they can be large, but not this large.
const MOST: u64 = 64 * 1024 * 1024;

/// The games below the itch app's own folder. Games on another drive aren't found, because only its database knows those.
pub fn find(root: &Path) -> Vec<Game> {
    folders_in(&root.join("apps")).iter().filter_map(|dir| read(dir)).collect()
}

fn read(dir: &Path) -> Option<Game> {
    let mut text = String::new();
    GzDecoder::new(File::open(dir.join(".itch").join("receipt.json.gz")).ok()?).take(MOST).read_to_string(&mut text).ok()?;
    let note: Value = serde_json::from_str(&text).ok()?;
    let (id, title) = (note["game"]["id"].as_u64()?, note["game"]["title"].as_str()?.trim());
    // Books, music and asset packs come from there too.
    let is_game = note["game"]["classification"].as_str().is_none_or(|c| c == "game");
    (is_game && !title.is_empty()).then(|| Game::new(Store::Itch, id.to_string(), title, names::existing_folder(dir)))
}
