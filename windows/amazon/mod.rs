//! The Amazon Games app on Windows.

use crate::programs::Program;
use gm_core::stores::{Game, Store};
use regex::Regex;

pub fn find(programs: &[Program]) -> Vec<Game> {
    let id = Regex::new(r"(?i)Amazon Game Remover\.exe.*\s-p\s+([A-Za-z0-9.\-]+)").expect("a fixed pattern");
    let mut out = vec![];
    for p in programs {
        let (Some(name), Some(install), Some(m)) = (&p.name, &p.folder, id.captures(&p.uninstall)) else { continue };
        out.push(Game::new(Store::Amazon, &m[1], name, Some(install.clone())));
    }
    out
}
