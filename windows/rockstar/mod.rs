//! The Rockstar Games Launcher on Windows.

use crate::programs::Program;
use gm_core::stores::{Game, Store};
use regex::Regex;

pub fn find(programs: &[Program]) -> Vec<Game> {
    let uid = Regex::new(r"(?i)Rockstar Games.*-uninstall=([A-Za-z0-9_\-]+)").expect("a fixed pattern");
    let mut out = vec![];
    for p in programs {
        let (Some(name), Some(install), Some(m)) = (&p.name, &p.folder, uid.captures(&p.uninstall)) else { continue };
        let low = name.to_lowercase();
        if !low.contains("launcher") && !low.contains("social club") {
            out.push(Game::new(Store::Rockstar, &m[1], name, Some(install.clone())));
        }
    }
    out
}
