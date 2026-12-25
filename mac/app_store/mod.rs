//! Games from Apple's own App Store.

use crate::Look;
use gm_core::stores::{Game, Store};
use plist::Value;
use std::path::PathBuf;

pub fn find(look: &Look) -> Vec<Game> {
    look.apps().into_iter().filter_map(read).collect()
}

fn read(app: PathBuf) -> Option<Game> {
    // The store leaves a receipt in everything it installs.
    if !app.join("Contents/_MASReceipt/receipt").is_file() {
        return None;
    }
    let info = Value::from_file(app.join("Contents/Info.plist")).ok()?;
    let text = |key: &str| info.as_dictionary()?.get(key)?.as_string().map(str::trim).filter(|s| !s.is_empty());
    // "public.app-category.games", or one kind of game such as "public.app-category.puzzle-games".
    if !text("LSApplicationCategoryType")?.ends_with("games") {
        return None;
    }
    let file = app.file_stem()?.to_string_lossy().into_owned();
    let name = text("CFBundleDisplayName").or(text("CFBundleName")).unwrap_or(&file).to_owned();
    Some(Game::new(Store::AppStore, text("CFBundleIdentifier")?, name, Some(app.clone())))
}
