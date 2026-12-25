//! A pretend game with made-up files, so every button can be tried with nothing real at stake.

use crate::System;
use crate::catalog::{GameData, Location};
use crate::folders::{Anchor, Folders};
use crate::names;
use crate::stores::{Game, Store};
use std::fs;
use std::io;
use std::path::PathBuf;

const FOLDER: &str = "Game Manager Practice Game";
pub const KEY: &str = "Other:practice-game";
const FILES: [(&str, &str); 4] = [
    ("settings.ini", "; Pretend settings, broken by a pretend update.\nresolution=BROKEN\nvolume=80\n"),
    ("Cache/shaders.bin", "pretend cache"),
    ("Saves/farm-year-3.sav", "A pretend save. Reset settings must never remove it."),
    ("Saves/farm-year-4.sav", "Another pretend save."),
];

pub fn game() -> Game {
    Game { via: Some("Practice"), ..Game::new(Store::Other, "practice-game", "Practice game", None) }
}

pub fn data() -> GameData {
    let base = match System::here() {
        System::Windows => "<winLocalAppData>",
        System::Linux => "<xdgData>",
        System::Mac => "<home>/Library/Application Support",
    };
    let place = |name: &str, save: bool| Location { path: format!("{base}/{FOLDER}/{name}"), settings: !save, save, when: vec![] };
    GameData {
        name: "Practice game".into(),
        files: vec![place("settings.ini", false), place("Cache", false), place("Saves", true)],
        ..GameData::default()
    }
}

pub fn folder(folders: &Folders) -> Option<PathBuf> {
    Some(match System::here() {
        System::Windows => folders.get(Anchor::Local)?.join(FOLDER),
        System::Linux => folders.get(Anchor::UserData)?.join(FOLDER),
        System::Mac => folders.get(Anchor::UserLibrary)?.join("Application Support").join(FOLDER),
    })
}

pub fn exists(folders: &Folders) -> bool {
    folder(folders).is_some_and(|f| f.is_dir())
}

pub fn create(folders: &Folders) -> io::Result<()> {
    let root = folder(folders).ok_or_else(|| io::Error::other("this computer has no folder for it"))?;
    for (name, text) in FILES {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap_or(&root))?;
        if !file.exists() {
            fs::write(file, text)?;
        }
    }
    Ok(())
}

/// Removes the pretend files. Only ever deletes the files that [`create`] makes.
pub fn remove(folders: &Folders) -> io::Result<()> {
    let Some(root) = folder(folders) else { return Ok(()) };
    match fs::symlink_metadata(&root) {
        Ok(m) if m.is_dir() && !names::is_link(&m) => {}
        _ => return Ok(()),
    }
    for (name, _) in FILES {
        match fs::remove_file(root.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    for dir in [root.join("Cache"), root.join("Saves"), root] {
        // A folder that holds anything else stays.
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}
