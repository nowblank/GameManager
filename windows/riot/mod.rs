//! Riot Games on Windows, such as League of Legends and VALORANT.

use crate::programs::Program;
use gm_core::stores::{Game, Store};
use regex::Regex;

pub fn find(programs: &[Program]) -> Vec<Game> {
    let id = Regex::new(r"(?i)RiotClientServices\.exe.*--uninstall-product=([A-Za-z0-9_\-]+)").expect("a fixed pattern");
    let mut out = vec![];
    for p in programs {
        let (Some(name), Some(install), Some(m)) = (&p.name, &p.folder, id.captures(&p.uninstall)) else { continue };
        // The launcher lists itself the same way.
        if !m[1].eq_ignore_ascii_case("riot_client") {
            out.push(Game::new(Store::Riot, &m[1], name, Some(install.clone())));
        }
    }
    out
}
