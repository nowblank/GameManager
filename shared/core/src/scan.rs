//! Looks up what one game has on this computer. It only reads.

use crate::catalog::{Catalog, GameData, Location};
use crate::folders::{Anchor, DataPath, Folders, Roots};
use crate::guard::Guard;
use crate::registry::{self, Registry};
use crate::stores::{Game, Store};
use crate::template::{Context, Match, Template};
use crate::{System, names};
use regex::{Regex, RegexBuilder};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

const MAX_FILES: usize = 100_000;
const FAR_MORE: &str = "it holds far more files than settings or saves should";
const LINK: &str = "it's a link to another place";

/// What a file is. The order is by caution: when two mentions of a file are equally exact, the later kind wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The list says this is settings, and nothing says it's a save.
    Settings,
    /// The list doesn't say what it is.
    Unknown,
    /// Listed as settings, but the name looks like a save.
    LooksLikeSave,
    /// Settings and saves in the same file or key.
    Mixed,
    Save,
}

fn kind_of(l: &Location) -> Kind {
    match (l.settings, l.save) {
        (true, false) => Kind::Settings,
        (false, true) => Kind::Save,
        (true, true) => Kind::Mixed,
        (false, false) => Kind::Unknown,
    }
}

#[derive(Clone, Debug)]
pub struct FoundFile {
    pub path: DataPath,
    pub full: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

/// Everything found at one location that has the same kind. This is one line in the app.
#[derive(Clone, Debug)]
pub struct Group {
    pub kind: Kind,
    pub location: String,
    pub anchor: Anchor,
    /// The folder to open, or to tidy up afterwards. `None` for a registry key.
    pub folder: Option<PathBuf>,
    pub files: Vec<FoundFile>,
    pub registry: Option<String>,
    pub registry_values: usize,
    /// Other games that also use this place.
    pub shared_with: Vec<String>,
}

impl Group {
    pub fn in_install_folder(&self) -> bool {
        self.registry.is_none() && self.anchor == Anchor::Install
    }

    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// A listed place the app refused to use, with the reason in plain words.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Skipped {
    pub place: String,
    pub reason: String,
}

impl Skipped {
    pub fn new(place: impl Into<String>, reason: impl Into<String>) -> Skipped {
        Skipped { place: place.into(), reason: reason.into() }
    }
}

#[derive(Clone, Debug)]
pub struct Scan {
    pub data_name: String,
    pub roots: Roots,
    pub groups: Vec<Group>,
    pub skipped: Vec<Skipped>,
    pub save_places_known: bool,
    /// The store keeps copies of this game's files online.
    pub cloud: bool,
    /// The game also keeps things in Proton's copy of the Windows registry, which this version leaves alone.
    pub registry_left: bool,
}

impl Scan {
    pub fn settings(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(|g| g.kind == Kind::Settings)
    }

    /// Everything that isn't plainly settings.
    pub fn saves(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(|g| g.kind != Kind::Settings)
    }
}

/// Knows all installed games, so one game's folder is never taken for another's.
pub struct Scanner {
    pub catalog: Arc<Catalog>,
    pub computer: Folders,
    pub steam: Option<PathBuf>,
    pub data_dir: PathBuf,
    pub installed: Vec<Game>,
    /// The names of the installed games in the location list.
    pub installed_names: HashSet<String>,
}

struct Hit<'a> {
    location: &'a Location,
    found: Match,
    anchor: Anchor,
    depth: usize,
}

impl Scanner {
    pub fn roots(&self, game: &Game) -> Roots {
        Roots {
            folders: game.folders.clone().unwrap_or_else(|| self.computer.clone()),
            install: game.install.clone(),
            steam: game.steam.clone().or_else(|| self.steam.clone()),
            computer: self.computer.clone(),
        }
    }

    pub fn guard(&self, game: &Game) -> Guard {
        let others = self.installed.iter().filter_map(|g| g.install.clone());
        let off_limits = others
            .filter(|o| !game.install.as_ref().is_some_and(|mine| names::same_path(o, mine, true)))
            .chain([self.data_dir.clone()])
            .collect();
        Guard { roots: self.roots(game), off_limits }
    }

    fn steam_id(game: &Game, data: &GameData) -> Option<String> {
        if game.store == Store::Steam { Some(game.id.clone()) } else { data.steam.first().map(u64::to_string) }
    }

    /// The listed places that apply to this copy of the game, read for each system it can run as.
    pub fn templates<'a>(&self, game: &Game, data: &'a GameData, roots: &Roots) -> Vec<(&'a Location, Result<Template, &'static str>)> {
        let cx = Context { store_game_id: Self::steam_id(game, data), is_steam: matches!(game.store, Store::Steam | Store::Other), roots };
        let mut out: Vec<(&Location, Result<Template, &'static str>)> = vec![];
        for system in roots.folders.systems() {
            for l in data.files.iter().filter(|l| l.applies(system, game.store)) {
                let t = Template::parse(&l.path, system, &cx);
                // The install folder is the same for both systems, so don't list it twice.
                if !matches!(&t, Ok(t) if t.anchor.is_game_folder() && out.iter().any(|(o, r)| std::ptr::eq(*o, l) && r.is_ok())) {
                    out.push((l, t));
                }
            }
        }
        out
    }

    /// Places where another store's copy, or the version for another system, keeps saves. Files there still count
    /// as saves when they turn up inside a settings folder.
    fn other_saves(&self, game: &Game, data: &GameData, roots: &Roots) -> Vec<Template> {
        let cx = Context { store_game_id: Self::steam_id(game, data), is_steam: true, roots };
        let systems = roots.folders.systems();
        data.files
            .iter()
            .filter(|l| !(l.settings && !l.save) && !systems.iter().any(|s| l.applies(*s, game.store)))
            .flat_map(|l| systems.iter().filter_map(|s| Template::parse(&l.path, *s, &cx).ok()).collect::<Vec<_>>())
            .collect()
    }

    pub fn scan(&self, game: &Game, data: &GameData, reg: &dyn Registry) -> Scan {
        let roots = self.roots(game);
        let guard = self.guard(game);
        let mut skipped = vec![];
        let mut hits: Vec<Hit> = vec![];

        for (location, template) in self.templates(game, data, &roots) {
            let template = match template {
                Ok(t) => t,
                Err(why) => {
                    skipped.push(Skipped::new(&location.path, why));
                    continue;
                }
            };
            let Some(root) = roots.get(template.anchor).filter(|r| r.is_dir()) else { continue };
            let Ok(found) = template.find(root) else {
                skipped.push(Skipped::new(&location.path, FAR_MORE));
                continue;
            };
            for found in found {
                if is_xbox_save_store(&found.path) {
                    skipped.push(Skipped::new(&location.path, "Xbox app saves use their own format, which this version leaves alone"));
                } else if let Some(why) = guard.check(template.anchor, &found.path) {
                    skipped.push(Skipped::new(&location.path, why));
                } else {
                    let depth = found.path.components().count();
                    hits.push(Hit { location, found, anchor: template.anchor, depth });
                }
            }
        }

        // A file can be listed more than once. The most exact mention wins; on a tie, the one that keeps it safe.
        let other_saves = self.other_saves(game, data, &roots);
        let mut files: BTreeMap<String, (FoundFile, usize, Kind)> = BTreeMap::new();
        let mut too_many = HashSet::new();
        for (i, hit) in hits.iter().enumerate() {
            let mut inside = vec![];
            if !files_of(&hit.found, &mut inside, &mut skipped) {
                too_many.insert(i);
                skipped.push(Skipped::new(&hit.location.path, FAR_MORE));
                continue;
            }
            for (full, size, modified) in inside {
                let Some(path) = roots.data_path(hit.anchor, &full).filter(|p| roots.is_plain(p)) else {
                    skipped.push(Skipped::new(full.to_string_lossy(), "its name has a character this app can't handle safely"));
                    continue;
                };
                let mut kind = kind_of(hit.location);
                if kind == Kind::Settings && hit.found.is_dir {
                    let below = full.strip_prefix(&hit.found.path).unwrap_or(&full);
                    if looks_like_save(below) || other_saves.iter().any(|t| t.covers(&path, &roots)) {
                        kind = Kind::LooksLikeSave;
                    }
                }
                let key = names::path_key(&full, names::HOST_FOLDS);
                if let Some((_, old, old_kind)) = files.get(&key)
                    && (hits[*old].depth > hit.depth || (hits[*old].depth == hit.depth && *old_kind >= kind))
                {
                    continue;
                }
                files.insert(key, (FoundFile { path, full, size, modified }, i, kind));
            }
        }

        let mut groups: Vec<Group> = vec![];
        let mut index: BTreeMap<(String, Anchor, Kind), usize> = BTreeMap::new();
        for (file, i, kind) in files.into_values().filter(|(_, i, _)| !too_many.contains(i)) {
            let hit = &hits[i];
            let at = *index.entry((hit.location.path.clone(), hit.anchor, kind)).or_insert_with(|| {
                groups.push(Group {
                    kind,
                    location: hit.location.path.clone(),
                    anchor: hit.anchor,
                    folder: None,
                    files: vec![],
                    registry: None,
                    registry_values: 0,
                    shared_with: self.shared_with(&hit.location.path, &data.name),
                });
                groups.len() - 1
            });
            let g = &mut groups[at];
            let top = if hit.found.is_dir { Some(hit.found.path.as_path()) } else { hit.found.path.parent() };
            g.folder = common_folder(g.folder.take(), top);
            g.files.push(file);
        }

        let has_registry = roots.folders.systems().contains(&System::Windows) && !data.registry.is_empty();
        // A game with folders of its own has a registry of its own as well, inside its Proton or Wine folder.
        let registry_left = has_registry && game.folders.is_some();
        if has_registry && !registry_left {
            self.scan_registry(game, data, reg, &mut groups, &mut skipped);
        }
        if registry_left {
            for l in data.registry.iter().filter(|l| l.applies(System::Windows, game.store)) {
                skipped.push(Skipped::new(&l.path, "this version doesn't change the Windows registry that Proton and Wine keep for a game"));
            }
        }

        groups.sort_by_key(|g| (g.in_install_folder(), g.registry.is_some(), names::fold(&g.location), g.kind));
        let mut seen = HashSet::new();
        skipped.retain(|s| seen.insert(s.clone()));
        let save_places_known = roots.folders.systems().iter().any(|s| data.files.iter().chain(&data.registry).any(|l| l.save && l.applies(*s, game.store)));
        Scan {
            data_name: data.name.clone(),
            groups,
            skipped,
            save_places_known,
            cloud: data.cloud.iter().any(|s| game.store.is_listed_as(s)),
            registry_left,
            roots,
        }
    }

    fn scan_registry(&self, game: &Game, data: &GameData, reg: &dyn Registry, groups: &mut Vec<Group>, skipped: &mut Vec<Skipped>) {
        let entries: Vec<&Location> = data.registry.iter().filter(|l| l.applies(System::Windows, game.store)).collect();
        for l in &entries {
            if let Some(why) = registry::refusal(&l.path) {
                if !l.path.contains('<') && reg.peek(&l.path).is_some() {
                    skipped.push(Skipped::new(&l.path, why));
                }
                continue;
            }
            let key = match reg.read(&l.path) {
                Ok(Some(k)) => k,
                Ok(None) => continue,
                Err(_) => {
                    skipped.push(Skipped::new(&l.path, "Windows didn't let the app read all of it"));
                    continue;
                }
            };
            let mut kind = kind_of(l);
            let holds_more = entries.iter().any(|o| {
                !std::ptr::eq(*o, *l) && (registry::is_inside(&o.path, &l.path) || registry::same(&o.path, &l.path)) && kind_of(o) != Kind::Settings
            });
            if kind == Kind::Settings && holds_more {
                kind = Kind::Mixed;
            }
            groups.push(Group {
                kind,
                location: l.path.clone(),
                anchor: Anchor::Home,
                folder: None,
                files: vec![],
                registry_values: key.count(),
                registry: Some(l.path.clone()),
                shared_with: self.shared_with(&l.path, &data.name),
            });
        }
    }

    fn shared_with(&self, location: &str, name: &str) -> Vec<String> {
        let inside = self.catalog.others_inside(location, name).into_iter();
        let at = self.catalog.others_at(location, name).into_iter().filter(|n| self.installed_names.contains(*n));
        let mut out: Vec<String> = vec![];
        for n in inside.chain(at) {
            if !out.iter().any(|o| o == n) {
                out.push(n.to_owned());
            }
        }
        out
    }
}

fn step_names(path: &Path) -> impl Iterator<Item = String> {
    path.components().map(|c| c.as_os_str().to_string_lossy().into_owned())
}

fn is_xbox_save_store(path: &Path) -> bool {
    step_names(path).any(|s| s.eq_ignore_ascii_case("wgs")) && step_names(path).any(|s| s.eq_ignore_ascii_case("SystemAppData"))
}

static SAVE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"save|slot[ _-]?\d|checkpoint|\.(sav|sl2|ess|fos|lsv|rpgsave|rmmzsave|rvdata2?|rxdata|gvas|profile)$").case_insensitive(true).build().unwrap()
});

/// Unreal keeps everything, settings too, in a folder called "Saved", so that word alone says nothing.
fn looks_like_save(below: &Path) -> bool {
    step_names(below).any(|s| s.eq_ignore_ascii_case("wgs") || (!s.eq_ignore_ascii_case("Saved") && SAVE_NAME.is_match(&s)))
}

/// Lists the files of a match, without following links. False when there are far too many.
fn files_of(m: &Match, out: &mut Vec<(PathBuf, u64, SystemTime)>, skipped: &mut Vec<Skipped>) -> bool {
    let mut take = |path: PathBuf, meta: &fs::Metadata| {
        // Pipes, sockets and devices aren't game data, and reading one could hang.
        if meta.is_file() {
            out.push((path, meta.len(), meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        }
        out.len() <= MAX_FILES
    };
    if !m.is_dir {
        return fs::symlink_metadata(&m.path).map_or(true, |meta| take(m.path.clone(), &meta));
    }
    let mut waiting = vec![m.path.clone()];
    while let Some(dir) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            skipped.push(Skipped::new(dir.to_string_lossy(), format!("{} didn't let the app read it", System::here().name())));
            continue;
        };
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if names::is_link(&meta) {
                skipped.push(Skipped::new(e.path().to_string_lossy(), LINK));
            } else if meta.is_dir() {
                waiting.push(e.path());
            } else if !take(e.path(), &meta) {
                return false;
            }
        }
    }
    true
}

fn common_folder(old: Option<PathBuf>, new: Option<&Path>) -> Option<PathBuf> {
    let new = new?;
    let mut common = old.unwrap_or_else(|| new.to_path_buf());
    while !names::is_same_or_inside(new, &common, names::HOST_FOLDS) {
        common = common.parent()?.to_path_buf();
    }
    Some(common)
}
