//! What the stores leave on a computer, as far as it looks the same on more than one system.

pub mod epic;
pub mod gog;
pub mod heroic;
pub mod itch;
pub mod steam;
pub mod vdf;

use crate::backup::Backup;
use crate::folders::Folders;
use crate::names;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Store {
    Steam,
    Epic,
    Gog,
    Ea,
    Ubisoft,
    BattleNet,
    Rockstar,
    Xbox,
    Amazon,
    Itch,
    Riot,
    /// The Mac App Store.
    AppStore,
    /// Added by hand, or by a launcher that doesn't say where the game came from.
    Other,
}

impl Store {
    pub fn name(self) -> &'static str {
        match self {
            Store::Steam => "Steam",
            Store::Epic => "Epic Games",
            Store::Gog => "GOG",
            Store::Ea => "EA",
            Store::Ubisoft => "Ubisoft",
            Store::BattleNet => "Battle.net",
            Store::Rockstar => "Rockstar",
            Store::Xbox => "Xbox",
            Store::Amazon => "Amazon Games",
            Store::Itch => "itch.io",
            Store::Riot => "Riot Games",
            Store::AppStore => "App Store",
            Store::Other => "Added by you",
        }
    }

    /// The short name used in keys, such as "Steam:100".
    pub fn code(self) -> String {
        format!("{self:?}")
    }

    pub fn from_code(code: &str) -> Option<Store> {
        serde_json::from_value(code.into()).ok()
    }

    /// Whether this is the store that the location list means.
    pub fn is_listed_as(self, name: &str) -> bool {
        match self {
            Store::Steam => name == "steam",
            Store::Epic => name == "epic",
            Store::Gog => matches!(name, "gog" | "gogGalaxy"),
            Store::Ea => matches!(name, "origin" | "ea"),
            Store::Ubisoft => matches!(name, "uplay" | "ubisoft"),
            Store::Xbox => name == "microsoft",
            Store::Amazon => matches!(name, "prime" | "amazon"),
            // It could be any of them, except the Xbox app's own layout.
            Store::Other => name != "microsoft",
            Store::BattleNet | Store::Rockstar | Store::AppStore | Store::Itch | Store::Riot => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub store: Store,
    /// The store's own number or code for the game.
    pub id: String,
    pub name: String,
    pub install: Option<PathBuf>,
    /// The game's own set of folders, when it doesn't use the computer's. Games in Proton and Wine have one.
    pub folders: Option<Folders>,
    /// The Steam folder this game belongs to.
    pub steam: Option<PathBuf>,
    /// How the game was found, when that isn't the store itself, such as "Heroic" or "Lutris".
    pub via: Option<&'static str>,
}

impl Game {
    pub fn new(store: Store, id: impl Into<String>, name: impl Into<String>, install: Option<PathBuf>) -> Game {
        Game { store, id: id.into(), name: name.into(), install, folders: None, steam: None, via: None }
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.store.code(), self.id)
    }

    /// The game a backup was made for, when the game itself is no longer installed.
    pub fn from_backup(b: &Backup) -> Game {
        let (store, id) = b.game_key.split_once(':').unwrap_or(("", &b.game_key));
        let install = b.install_dir.clone().filter(|d| d.is_dir());
        let mut game = Game::new(Store::from_code(store).unwrap_or(Store::Other), id, &b.game_name, install);
        if !b.places.is_empty() {
            // Only the folders that are still there, so that a restore can't build up a Proton folder from nothing.
            let at = b.places.iter().filter(|(_, p)| p.is_dir()).map(|(a, p)| (*a, p.clone())).collect();
            game.folders = Some(Folders { at, ..Folders::default() });
        }
        game
    }

    pub fn store_text(&self) -> String {
        match (self.store, self.via) {
            (Store::Other, Some(via)) => via.to_owned(),
            (store, Some(via)) => format!("{}, through {via}", store.name()),
            (store, None) => store.name().to_owned(),
        }
    }
}

/// The games of one or more stores, with a plain sentence for each store that couldn't be read.
#[derive(Default)]
pub struct Found {
    pub games: Vec<Game>,
    pub problems: Vec<String>,
}

impl Found {
    /// Adds one store. A broken store file must not hide the games of the other stores.
    pub fn add(&mut self, what: &str, games: std::io::Result<Vec<Game>>) {
        match games {
            Ok(g) => self.games.extend(g),
            Err(e) => self.problems.push(format!("{what} games couldn't be read: {e}")),
        }
    }

    /// The same folder can be listed twice, such as an EA game that was bought on Steam. The first one stays.
    pub fn without_repeats(mut self) -> Found {
        let mut folders = std::collections::HashSet::new();
        let mut keys = std::collections::HashSet::new();
        self.games.retain(|g| g.install.as_ref().is_none_or(|d| folders.insert(names::path_key(d, names::HOST_FOLDS))) && keys.insert(g.key()));
        self
    }
}

/// Reads a small text file of another program. `None` when it isn't there.
pub fn read_text(path: &std::path::Path) -> std::io::Result<Option<String>> {
    const MOST: u64 = 256 * 1024 * 1024;
    match std::fs::metadata(path) {
        Ok(m) if m.len() > MOST => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a file is far larger than expected")),
        Ok(m) if m.is_file() => std::fs::read(path).map(|b| Some(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned())),
        _ => Ok(None),
    }
}

/// The folders directly inside, in order. Empty when there is no such folder.
pub fn folders_in(path: &std::path::Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    out.sort();
    out
}

/// The files directly inside, in order.
pub fn files_in(path: &std::path::Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    out.sort();
    out
}
