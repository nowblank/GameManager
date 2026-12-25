//! Heroic, a free launcher for games from Epic, GOG and Amazon. It works the same on Linux and Mac.

use super::{Store, gog, read_text};
use crate::names;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct HeroicGame {
    pub store: Store,
    pub id: String,
    pub name: String,
    pub install: PathBuf,
    /// True when this is the Windows version, so it runs in Wine or Proton.
    pub is_windows: bool,
    pub wine: Option<Wine>,
}

#[derive(Debug, PartialEq)]
pub enum Wine {
    Prefix(PathBuf),
    /// A CrossOver bottle, by name. Only on a Mac.
    Bottle(String),
}

fn json(path: &Path) -> Value {
    read_text(path).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

/// All games that Heroic installed. `root` is its "heroic" folder, `more_epic` are other places where its Epic part,
/// called Legendary, may keep a list.
pub fn read(root: &Path, more_epic: &[PathBuf]) -> Vec<HeroicGame> {
    let mut out: Vec<HeroicGame> = vec![];
    let mut add = |store, id: &str, title: Option<&str>, install: Option<&str>, platform: Option<&str>| {
        let Some(install) = install.and_then(names::folder_from_text) else { return };
        if out.iter().any(|g| g.store == store && g.id == id) {
            return;
        }
        let name = title.map(str::to_owned).or_else(|| install.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| id.to_owned());
        // Heroic writes "windows", "Windows" and "Win32".
        let is_windows = platform.is_none_or(|p| p.to_lowercase().starts_with("win"));
        let wine = if is_windows { wine_of(root, id) } else { None };
        out.push(HeroicGame { store, id: id.to_owned(), name, install, is_windows, wine });
    };

    let cache = root.join("store_cache");
    // GOG
    let titles: HashMap<String, String> = [cache.join("gog_library.json"), root.join("gog_store").join("library.json")]
        .iter()
        .flat_map(|f| list(&json(f), "games").filter_map(|g| Some((text(g, "app_name")?.to_owned(), text(g, "title")?.to_owned()))).collect::<Vec<_>>())
        .collect();
    for g in list(&json(&root.join("gog_store").join("installed.json")), "installed") {
        if let Some(id) = text(g, "appName").filter(|_| g["is_dlc"] != true) {
            let place = text(g, "install_path");
            let own = place.and_then(|p| gog::info_in(Path::new(p))).map(|(_, name)| name);
            add(Store::Gog, id, titles.get(id).map(String::as_str).or(own.as_deref()), place, text(g, "platform"));
        }
    }
    // Epic
    for folder in [root.join("legendaryConfig").join("legendary")].iter().chain(more_epic) {
        for (id, g) in json(&folder.join("installed.json")).as_object().into_iter().flatten() {
            if g["is_dlc"] != true {
                add(Store::Epic, id, text(g, "title"), text(g, "install_path"), text(g, "platform"));
            }
        }
    }
    // Amazon
    for g in list(&json(&cache.join("nile_library.json")), "library") {
        if let Some(id) = text(g, "app_name") {
            add(Store::Amazon, id, text(g, "title"), text(&g["install"], "install_path"), text(&g["install"], "platform"));
        }
    }
    // Games the user added to Heroic by hand
    for g in list(&json(&root.join("sideload_apps").join("library.json")), "games") {
        if let Some(id) = text(g, "app_name") {
            let exe = text(&g["install"], "executable").map(Path::new).and_then(Path::parent).and_then(Path::to_str);
            add(Store::Other, id, text(g, "title"), text(g, "folder_name").or(exe), text(&g["install"], "platform"));
        }
    }
    out
}

fn wine_of(root: &Path, id: &str) -> Option<Wine> {
    if !names::is_plain_name(id, true) {
        return None;
    }
    let config = json(&root.join("GamesConfig").join(format!("{id}.json")));
    let own = &config[id];
    if own["wineVersion"]["type"] == "crossover" {
        return text(own, "wineCrossoverBottle").map(|b| Wine::Bottle(b.to_owned()));
    }
    let prefix = PathBuf::from(text(own, "winePrefix")?);
    // Proton adds a folder of its own called "pfx".
    let inner = prefix.join("pfx");
    Some(Wine::Prefix(if inner.join("drive_c").is_dir() { inner } else { prefix }))
}
