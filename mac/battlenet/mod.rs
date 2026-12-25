//! Battle.net on a Mac. Each game sits in its own folder in Applications, with a small ".build.info" table.

use crate::Look;
use gm_core::stores::{Game, Store, folders_in, read_text};

pub fn find(look: &Look) -> Vec<Game> {
    let mut out = vec![];
    for dir in look.applications.iter().flat_map(|a| folders_in(a)) {
        let Ok(Some(text)) = read_text(&dir.join(".build.info")) else { continue };
        let folder = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let id = product(&text).unwrap_or_else(|| folder.clone());
        out.push(Game::new(Store::BattleNet, id, folder, Some(dir)));
    }
    out
}

/// The first line names the columns, as in "Active!DEC:1|Product!STRING:0".
fn product(text: &str) -> Option<String> {
    let mut lines = text.lines();
    let at = lines.next()?.split('|').position(|c| c.split('!').next() == Some("Product"))?;
    lines.find_map(|l| l.split('|').nth(at).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned))
}
