//! Games from GOG's own Linux installers. They go to "GOG Games" in the home folder unless the user picks another.

use crate::Look;
use gm_core::names;
use gm_core::stores::{Game, Store, folders_in, read_text};

pub fn find(look: &Look) -> Vec<Game> {
    let mut out = vec![];
    for dir in folders_in(&look.home("GOG Games")) {
        // One thing per line: the name, two version numbers, the language and the game's number.
        let Ok(Some(text)) = read_text(&dir.join("gameinfo")) else { continue };
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let Some(name) = lines.first().filter(|n| !n.is_empty()) else { continue };
        let is_number = |l: &&&str| l.len() > 5 && l.bytes().all(|b| b.is_ascii_digit());
        let folder = dir.file_name().unwrap_or_default().to_string_lossy();
        let id = lines.iter().skip(1).find(is_number).map_or(folder.as_ref(), |l| l);
        let install = names::existing_folder(&dir.join("game")).unwrap_or_else(|| dir.clone());
        out.push(Game::new(Store::Gog, id, *name, Some(install)));
    }
    out
}
