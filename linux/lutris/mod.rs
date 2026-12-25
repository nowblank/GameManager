//! Lutris, which can install games from nearly everywhere, among them Battle.net, EA and Ubisoft.

use crate::Look;
use gm_core::names;
use gm_core::stores::{Game, Store, files_in, read_text};
use std::path::{Path, PathBuf};
use yaml_rust2::{Yaml, YamlLoader};

pub fn find(look: &Look) -> Vec<Game> {
    let flatpak = look.home(".var/app/net.lutris.Lutris");
    let mut out: Vec<Game> = vec![];
    for root in [look.data("lutris"), look.config("lutris"), flatpak.join("data/lutris"), flatpak.join("config/lutris")] {
        for file in files_in(&root.join("games")) {
            if file.extension().is_some_and(|e| e == "yml")
                && let Some(game) = read(look, &file)
                && !out.iter().any(|g| g.id == game.id)
            {
                out.push(game);
            }
        }
    }
    out
}

fn text<'a>(y: &'a Yaml, key: &str) -> Option<&'a str> {
    y[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn read(look: &Look, file: &Path) -> Option<Game> {
    let docs = YamlLoader::load_from_str(&read_text(file).ok()??).ok()?;
    let doc = docs.first()?;
    let game = &doc["game"];
    let full = |p: &str| match p.strip_prefix("~/") {
        Some(below) => look.home(below),
        None => PathBuf::from(p),
    };
    let prefix = text(game, "prefix").map(full);
    // Games that Lutris only passes on to Steam have no program here, and Steam lists those itself.
    let mut exe = full(text(game, "exe")?);
    if !exe.is_absolute() {
        exe = prefix.as_ref()?.join(exe);
    }
    let own = names::existing_folder(exe.parent()?)?;
    let work = text(game, "working_dir").map(full).and_then(|d| names::existing_folder(&d));
    let install = work.filter(|w| names::is_same_or_inside(&own, w, false)).unwrap_or(own);
    let id = file.file_stem()?.to_str()?.to_owned();
    // The file is named "space-farm-1700000000".
    let from_file = || id.rsplit_once('-').filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit())).map_or(id.as_str(), |(name, _)| name).replace('-', " ");
    let name = text(doc, "name").map(str::to_owned).or_else(|| text(doc, "game_slug").map(|s| s.replace('-', " "))).unwrap_or_else(from_file);
    let folders = prefix.and_then(|p| look.in_wine(&p, look.folders));
    Some(Game { folders, via: Some("Lutris"), ..Game::new(Store::Other, format!("lutris-{id}"), name, Some(install)) })
}
