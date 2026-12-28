//! Looks up what one game has on this computer. It only reads.

use crate::added::{self, AddedPlace};
use crate::catalog::{Catalog, GameData, Location};
use crate::backup::Reason;
use crate::folders::{Anchor, DataPath, Folders, Roots};
use crate::guard::{Guard, is_xbox_save_store};
use crate::registry::{self, Registry};
use crate::stores::{Game, Store};
use crate::template::{self, Context, Match, Template};
use crate::{System, names};
use regex::{Regex, RegexBuilder};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

const MAX_FILES: usize = 100_000;
pub(crate) const FAR_MORE: &str = "it holds far more files than settings or saves should";
const XBOX: &str = "Xbox app saves use their own format, which this version leaves alone";
const LINK: &str = "it's a link to another place";

/// What a file is. The order is by caution: when two mentions of a file are equally exact, the later kind wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Caches, logs and crash reports. A game makes these again by itself.
    Cache,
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

impl Kind {
    /// True for everything that isn't plainly something the game makes again.
    pub fn may_be_save(self) -> bool {
        !matches!(self, Kind::Settings | Kind::Cache)
    }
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
    /// The user added this place by hand.
    pub added: bool,
    /// How many programs an added place holds, which is a sign that a game is installed there.
    pub programs: usize,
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

/// One place where the game keeps things, whether or not there is anything in it now.
#[derive(Clone, Debug)]
pub struct Place {
    /// What [`Group::location`] says for the things found here.
    pub location: String,
    /// The full path, or a registry key.
    pub shown: String,
    pub kind: Kind,
    pub registry: bool,
    pub exists: bool,
    pub added: Option<AddedPlace>,
    /// Why the app won't use a place that the user added.
    pub refused: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Scan {
    pub data_name: String,
    pub roots: Roots,
    pub groups: Vec<Group>,
    pub places: Vec<Place>,
    pub skipped: Vec<Skipped>,
    pub save_places_known: bool,
    /// The store keeps copies of this game's files online.
    pub cloud: bool,
    /// The game also keeps things in Proton's copy of the Windows registry, which this version leaves alone.
    pub registry_left: bool,
}

impl Scan {
    pub fn settings(&self) -> impl Iterator<Item = &Group> {
        self.taken_by(Reason::ResetSettings)
    }

    /// Everything that is a save or may be one.
    pub fn saves(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(|g| g.kind.may_be_save())
    }

    /// What the button behind this would take.
    pub fn taken_by(&self, reason: Reason) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(move |g| reason.takes(g.kind))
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
    /// The places the user added, by the key of the game.
    pub added: BTreeMap<String, Vec<AddedPlace>>,
}

struct Hit<'a> {
    location: &'a Location,
    found: Match,
    anchor: Anchor,
    depth: usize,
    kind: Kind,
    added: bool,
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
        let added = self.places_of(game).iter().map(|p| p.path.clone()).collect();
        Guard::new(self.roots(game), off_limits, added)
    }

    fn places_of(&self, game: &Game) -> &[AddedPlace] {
        self.added.get(&game.key()).map_or(&[], Vec::as_slice)
    }

    /// The places that the user added to this game, as far as the app may use them.
    pub fn added_templates(&self, game: &Game, guard: &Guard) -> Vec<(Location, Template)> {
        let usable = self.places_of(game).iter().filter(|p| !p.removed && guard.check_added(&p.path).is_none());
        usable
            .filter_map(|p| {
                let kind = p.label.kind();
                let l = Location { path: p.path.display().to_string(), settings: kind == Kind::Settings, save: kind == Kind::Save, when: vec![] };
                Some((l, Template::exact(&added::anchor_for(&p.path, guard)?, &guard.roots)))
            })
            .collect()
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
        let mut places: Vec<Place> = vec![];

        for (location, template) in self.templates(game, data, &roots) {
            let template = match template {
                Ok(t) => t,
                Err(why) => {
                    skipped.push(Skipped::new(&location.path, why));
                    continue;
                }
            };
            let Some(root) = roots.get(template.anchor) else { continue };
            let shown = template.shown(root).display().to_string();
            if !places.iter().any(|p| p.shown == shown) {
                let place = Place { location: location.path.clone(), shown, kind: kind_of(location), registry: false, exists: false, added: None, refused: None };
                places.push(place);
            }
            if !root.is_dir() {
                continue;
            }
            let Ok(found) = template.find(root) else {
                skipped.push(Skipped::new(&location.path, FAR_MORE));
                continue;
            };
            for found in found {
                if is_xbox_save_store(&found.path) {
                    skipped.push(Skipped::new(&location.path, XBOX));
                } else if let Some(why) = guard.check(template.anchor, &found.path) {
                    skipped.push(Skipped::new(&location.path, why));
                } else {
                    let depth = found.path.components().count();
                    hits.push(Hit { location, found, anchor: template.anchor, depth, kind: kind_of(location), added: false });
                }
            }
        }

        let mine: Vec<(&AddedPlace, Location)> = self
            .places_of(game)
            .iter()
            .filter(|p| !p.removed)
            .map(|p| (p, Location { path: p.path.display().to_string(), ..Location::default() }))
            .collect();
        for (p, location) in &mine {
            let meta = fs::symlink_metadata(&p.path).ok();
            let anchor = added::anchor_for(&p.path, &guard).map(|d| d.anchor);
            // Checked again each time: the folder, or what else lives in it, may have changed since it was added.
            let refused = guard.check_added(&p.path).or_else(|| anchor.is_none().then(|| "its name has a character this app can't handle safely".into()));
            let kind = p.label.kind();
            if let (None, Some(meta), Some(anchor)) = (&refused, &meta, anchor) {
                let found = Match { path: p.path.clone(), is_dir: meta.is_dir() };
                hits.push(Hit { location, found, anchor, depth: p.path.components().count(), kind, added: true });
            }
            let (shown, exists) = (location.path.clone(), meta.is_some());
            places.push(Place { location: shown.clone(), shown, kind, registry: false, exists, added: Some((*p).clone()), refused });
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
                if is_xbox_save_store(&full) {
                    skipped.push(Skipped::new(&hit.location.path, XBOX));
                    continue;
                }
                let Some(path) = roots.data_path(hit.anchor, &full).filter(|p| roots.is_plain(p)) else {
                    skipped.push(Skipped::new(full.to_string_lossy(), "its name has a character this app can't handle safely"));
                    continue;
                };
                let mut kind = hit.kind;
                if !kind.may_be_save() || kind == Kind::Unknown {
                    let below = full.strip_prefix(&hit.found.path).unwrap_or(&full);
                    if hit.found.is_dir && (looks_like_save(below) || other_saves.iter().any(|t| t.covers(&path, &roots))) {
                        // A place without a label stays without one, which protects it just as well.
                        kind = if kind == Kind::Unknown { kind } else { Kind::LooksLikeSave };
                    } else if is_cache(&path, below.components().count(), hit.added) {
                        kind = Kind::Cache;
                    }
                }
                let key = names::path_key(&full, names::HOST_FOLDS);
                if let Some((_, old, old_kind)) = files.get(&key) {
                    let old = &hits[*old];
                    let (exact, same) = (old.depth > hit.depth, old.depth == hit.depth);
                    // What the user says settles a place that the list has no label for. It never makes a save less than
                    // one, however exact the place is, because a save would then go without a warning.
                    let stays = if hit.added && !old.added {
                        let labelled = *old_kind != Kind::Unknown;
                        exact || (labelled && old_kind.may_be_save() && *old_kind > kind) || (same && (hit.kind == Kind::Unknown || (labelled && *old_kind >= kind)))
                    } else {
                        exact || (same && *old_kind >= kind)
                    };
                    if stays {
                        continue;
                    }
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
                    shared_with: self.shared_with(game, data, hit, &roots),
                    added: hit.added,
                    programs: 0,
                });
                groups.len() - 1
            });
            let g = &mut groups[at];
            g.programs += usize::from(hit.added && added::is_program(&file.full));
            let top = if hit.found.is_dir { Some(hit.found.path.as_path()) } else { hit.found.path.parent() };
            g.folder = common_folder(g.folder.take(), top);
            g.files.push(file);
        }

        let has_registry = roots.folders.systems().contains(&System::Windows) && !data.registry.is_empty();
        // A game with folders of its own has a registry of its own as well, inside its Proton or Wine folder.
        let registry_left = has_registry && game.folders.is_some();
        if has_registry && !registry_left {
            self.scan_registry(game, data, reg, &mut groups, &mut places, &mut skipped);
        }
        if registry_left {
            for l in data.registry.iter().filter(|l| l.applies(System::Windows, game.store)) {
                skipped.push(Skipped::new(&l.path, "this version doesn't change the Windows registry that Proton and Wine keep for a game"));
            }
        }

        for p in places.iter_mut().filter(|p| p.added.is_none()) {
            p.exists = groups.iter().any(|g| g.location == p.location);
        }
        groups.sort_by_key(|g| (g.in_install_folder(), g.registry.is_some(), names::fold(&g.location), g.kind));
        let mut seen = HashSet::new();
        skipped.retain(|s| seen.insert(s.clone()));
        let save_places_known = roots.folders.systems().iter().any(|s| data.files.iter().chain(&data.registry).any(|l| l.save && l.applies(*s, game.store)));
        Scan {
            data_name: data.name.clone(),
            groups,
            places,
            skipped,
            save_places_known,
            cloud: data.cloud.iter().any(|s| game.store.is_listed_as(s)),
            registry_left,
            roots,
        }
    }

    fn scan_registry(&self, game: &Game, data: &GameData, reg: &dyn Registry, groups: &mut Vec<Group>, places: &mut Vec<Place>, skipped: &mut Vec<Skipped>) {
        let entries: Vec<&Location> = data.registry.iter().filter(|l| l.applies(System::Windows, game.store)).collect();
        for l in &entries {
            if let Some(why) = registry::refusal(&l.path) {
                if !l.path.contains('<') && reg.peek(&l.path).is_some() {
                    skipped.push(Skipped::new(&l.path, why));
                }
                continue;
            }
            places.push(Place {
                location: l.path.clone(),
                shown: l.path.replace('/', "\\"),
                kind: kind_of(l),
                registry: true,
                exists: false,
                added: None,
                refused: None,
            });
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
                shared_with: self.listed_for_others(&l.path, &data.name),
                added: false,
                programs: 0,
            });
        }
    }

    /// The other games that would lose something too.
    fn shared_with(&self, game: &Game, data: &GameData, hit: &Hit, roots: &Roots) -> Vec<String> {
        let mut out = if hit.added { vec![] } else { self.listed_for_others(&hit.location.path, &data.name) };
        let mut add = |name: &str| {
            if name != data.name && name != game.name && !out.iter().any(|o| o == name) {
                out.push(name.to_owned());
            }
        };
        if hit.added
            && let Some(path) = roots.data_path(hit.anchor, &hit.found.path)
        {
            // The list only knows its own way of writing places, so ask about this one and about each folder around it.
            let steps = path.steps();
            for i in 1..=steps.len() {
                let Some(text) = template::list_text(hit.anchor, &steps[..i].join("/")) else { break };
                if i == steps.len() {
                    self.listed_for_others(&text, &data.name).iter().for_each(|n| add(n));
                } else {
                    self.catalog.others_at(&text, &data.name).into_iter().filter(|n| self.installed_names.contains(*n)).for_each(&mut add);
                }
            }
            if let (Anchor::Steam, [_, _, id, ..]) = (hit.anchor, &steps[..]) {
                self.installed.iter().filter(|g| g.store == Store::Steam && g.id == **id && g.key() != game.key()).for_each(|g| add(&g.name));
            }
        }
        for other in self.installed.iter().filter(|g| g.key() != game.key()) {
            let touches = |p: &AddedPlace| !p.removed && (names::is_same_or_inside(&p.path, &hit.found.path, true) || names::is_same_or_inside(&hit.found.path, &p.path, true));
            if self.places_of(other).iter().any(touches) {
                add(&other.name);
            }
        }
        out
    }

    fn listed_for_others(&self, location: &str, name: &str) -> Vec<String> {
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

static SAVE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"save|slot[ _-]?\d|checkpoint|progress|player ?data|achievement|high ?scores?|^(worlds?|characters?|campaigns?)$|\.(sav|es3|sl2|ess|fos|lsv|rpgsave|rmmzsave|rvdata2?|rxdata|gvas|profile)$").case_insensitive(true).build().unwrap()
});

static CACHE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"^((code|gpu|shader|web|d3ds?|dx|gl|vk|vulkan|pipeline|pso|dawn(graphite|webgpu)?|gr ?shader|service ?worker)?[ _-]?caches?([ _-]?\d+)?|(crash(es|reports?|dumps?|reportclient|pad)?|dumps|logs?))$")
        .case_insensitive(true)
        .build()
        .unwrap()
});

/// Folder names that only ever mean caches, logs and crash reports.
pub(crate) fn is_cache_name(name: &str) -> bool {
    CACHE_NAME.is_match(name)
}

/// True for a file in such a folder, or one that is a log itself. `below` is how many names come after the
/// listed place. The name of a place that the user picked says nothing, because the user has said what it is.
fn is_cache(path: &DataPath, below: usize, picked: bool) -> bool {
    let steps = path.steps();
    let (file, folders) = steps.split_last().unwrap_or((&"", &[]));
    let lower = names::fold(file);
    // Browser parts and some engines keep real data in files such as "000003.log".
    if lower.strip_suffix(".log").is_some_and(|stem| stem.bytes().all(|b| b.is_ascii_digit())) || steps.iter().any(|s| is_database(s)) {
        return false;
    }
    if [".log", ".dmp", ".mdmp", ".upipelinecache", ".ushaderprecache"].iter().any(|e| lower.ends_with(e)) || lower == "output_log.txt" {
        return true;
    }
    // The first name is usually the game's own, and a game may well be called "Crash".
    let from = (steps.len() - below.min(steps.len())).saturating_sub(usize::from(!picked)).max(usize::from(path.anchor != Anchor::Install));
    folders.iter().skip(from).any(|s| is_cache_name(s))
}

/// Folders where games made with browser parts keep their progress.
fn is_database(name: &str) -> bool {
    let lower = names::fold(name);
    lower.ends_with("leveldb") || ["local storage", "indexeddb", "session storage"].contains(&lower.as_str())
}

/// Unreal keeps everything, settings too, in a folder called "Saved", so that word alone says nothing.
pub(crate) fn looks_like_save(below: &Path) -> bool {
    step_names(below).any(|s| s.eq_ignore_ascii_case("wgs") || is_database(&s) || (!s.eq_ignore_ascii_case("Saved") && SAVE_NAME.is_match(&s)))
}

/// Every file of a place that the user picked, or `None` when there are far too many.
pub(crate) fn list_files(path: &Path, is_dir: bool) -> Option<Vec<(PathBuf, u64, SystemTime)>> {
    let mut out = vec![];
    let whole = files_of(&Match { path: path.to_path_buf(), is_dir }, &mut out, &mut vec![]);
    out.sort();
    whole.then_some(out)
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
