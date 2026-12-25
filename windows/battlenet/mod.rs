//! Battle.net on Windows.

use crate::programs::Program;
use gm_core::stores::{Game, Store};
use regex::Regex;

pub fn find(programs: &[Program]) -> Vec<Game> {
    let uid = Regex::new(r"(?i)Battle\.net.*--uid=([A-Za-z0-9_\-]+)").expect("a fixed pattern");
    let mut out = vec![];
    for p in programs {
        let (Some(name), Some(install), Some(m)) = (&p.name, &p.folder, uid.captures(&p.uninstall)) else { continue };
        // The launcher lists itself the same way.
        if name != "Battle.net" && !m[1].to_lowercase().starts_with("battle.net") {
            out.push(Game::new(Store::BattleNet, &m[1], name, Some(install.clone())));
        }
    }
    out
}
