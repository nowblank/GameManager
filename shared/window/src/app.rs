//! What the window knows, and everything its buttons do. Slow work happens on other threads.

use crate::review::{Line, Review};
use crate::settings::{AddedGame, Colours, Settings, Shape};
use crate::shell::{Pick, Shell};
use crate::words;
use eframe::egui;
use gm_core::System;
use gm_core::added::{self, AddedPlace, Label, Look};
use gm_core::backup::{Backup, Reason, State};
use gm_core::catalog::{Catalog, GameData, MatchKind};
use gm_core::changer::Trouble;
use gm_core::names;
use gm_core::pc::Pc;
use gm_core::guard::Guard;
use gm_core::practice;
use gm_core::save_pack::{self, Preview};
use gm_core::scan::{Group, Kind, Scan, Scanner};
use gm_core::stores::{Game, Store};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

/// Something to do on the window's own thread once slow work is finished.
type Then = Box<dyn FnOnce(&mut App) + Send>;

/// A sentence about what happened.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub text: String,
    pub problem: bool,
    /// The backup that takes back what was just done.
    pub undo: Option<String>,
}

impl From<String> for Note {
    fn from(text: String) -> Note {
        Note { text, problem: false, undo: None }
    }
}

impl From<&str> for Note {
    fn from(text: &str) -> Note {
        text.to_owned().into()
    }
}

/// One game: its line in the list and its page.
pub struct Entry {
    pub game: Game,
    pub data: Option<Arc<GameData>>,
    pub matched: MatchKind,
    pub installed: bool,
    pub scan: Option<Arc<Scan>>,
    pub scanning: bool,
    pub result: Option<Note>,
    pub backups: Vec<Backup>,
    /// The user added a place to it.
    pub has_added: bool,
    /// Counts the looks at this game, so that a slow one can't put old news over the newest.
    turn: u64,
}

impl Entry {
    pub fn has_places(&self) -> bool {
        self.has_added || self.data.as_ref().is_some_and(|d| d.has_locations())
    }

    /// What the list knows, or an empty page for a game that isn't in it.
    fn scan_data(&self) -> Arc<GameData> {
        self.data.clone().unwrap_or_else(|| Arc::new(GameData { name: self.game.name.clone(), ..GameData::default() }))
    }

    /// Whether the button behind this has anything to take.
    pub fn can(&self, reason: Reason) -> bool {
        self.scan.as_ref().is_some_and(|s| s.taken_by(reason).next().is_some())
    }

    pub fn is_practice(&self) -> bool {
        self.matched == MatchKind::BuiltIn
    }

    pub fn has_saves(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| s.saves().next().is_some())
    }

    /// Things to know before pressing anything.
    pub fn notices(&self) -> Vec<String> {
        let Some(scan) = &self.scan else { return vec![] };
        let mut out: Vec<String> = self.cloud_notice().into_iter().collect();
        if !scan.save_places_known && self.can(Reason::ResetSettings) {
            out.push("Nothing says where this game keeps its saves. The app holds back anything that looks like one, but check the review before you reset.".into());
        }
        if scan.registry_left {
            out.push("This game also keeps things in the Windows registry of its Proton or Wine folder. This version leaves that alone, so a reset may not cover every setting.".into());
        }
        out
    }

    fn cloud_notice(&self) -> Option<String> {
        self.scan.as_ref().filter(|s| s.cloud).map(|_| {
            format!(
                "{} keeps copies of this game's files online. After a reset or an import it may bring old files back, or ask which copy to keep.",
                self.game.store.name()
            )
        })
    }
}

/// The question which entry in the location list a game is.
pub struct Which {
    pub key: String,
    pub name: String,
    pub search: String,
    /// Names, and whether their places are known.
    pub results: Vec<(String, bool)>,
}

/// The question what a place holds, for one that is being added or that is on the page already.
pub struct PlaceForm {
    pub key: String,
    pub look: Look,
    pub label: Label,
    pub is_new: bool,
}

pub struct NameForm {
    pub key: String,
    pub name: String,
}

/// Which games the list on the left shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    All,
    From(Store),
    WithBackups,
    NoFolders,
    NotInstalled,
}

impl Show {
    pub fn takes(self, e: &Entry) -> bool {
        match self {
            Show::All => true,
            Show::From(store) => e.installed && e.game.store == store,
            Show::WithBackups => !e.backups.is_empty(),
            Show::NoFolders => !e.has_places(),
            Show::NotInstalled => !e.installed,
        }
    }
}

pub enum Dialog {
    Place(PlaceForm),
    Name(NameForm),
    Review(Box<Review>),
    Which(Which),
    /// Who made the parts and the list.
    Credits,
    Options,
}

/// What a button press asks for. The window is drawn first, and then this is done.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Select(String),
    Filter,
    AddGame,
    LookAgain,
    TogglePractice,
    BackupsFolder,
    UpdateList,
    Credits,
    Options,
    Colours(Option<Colours>),
    /// How large everything is drawn, where 1 is the usual size.
    Zoom(f32),
    Welcomed,
    CloseProblem,
    CloseResult,
    ChangeMatch,
    Clear(Reason),
    Export,
    Import,
    OpenSaves,
    AddFolder,
    AddFile,
    ChangeLabel(PathBuf),
    RemovePlace(PathBuf),
    OpenPlace(PathBuf),
    NotListed,
    Rename,
    RemoveGame,
    Restore(String),
    DeleteBackup(String),
    OpenBackup(String),
    Yes,
    No,
    Search,
    PickMatch(String),
}

pub struct App {
    pub pc: Arc<Pc>,
    shell: Arc<dyn Shell>,
    ctx: egui::Context,
    done: (Sender<Then>, Receiver<Then>),
    /// How much work is still going on elsewhere.
    pub waiting: usize,

    pub settings: Settings,
    catalog: Option<Arc<Catalog>>,
    /// A newer list, kept until the user isn't in the middle of something.
    fresh: Option<Arc<Catalog>>,
    found: Vec<Game>,
    steam: Option<PathBuf>,
    scanner: Option<Arc<Scanner>>,
    interrupted: VecDeque<Backup>,

    pub entries: Vec<Entry>,
    pub selected: Option<String>,
    pub filter: String,
    pub show: Show,
    /// The page has to show its top, where a new message is.
    pub to_top: bool,
    /// The list has to scroll to the selected game.
    pub find_row: bool,
    /// A game in the list has the keyboard.
    pub in_rows: bool,
    pub busy: Option<(String, Instant)>,
    pub dialog: Option<Dialog>,
    /// One of the system's own dialogs is open.
    pub picking: bool,
    pub list_status: String,
    pub loading_list: bool,
    pub looking: bool,
    pub problem: Option<String>,
    pub has_practice: bool,
}

const LIST_PROBLEM: &str = "The location list couldn't be downloaded";
const STORE_PROBLEM: &str = "Some games may be missing";
pub const ZOOM: std::ops::RangeInclusive<f32> = 0.8..=1.6;

fn set_colours(ctx: &egui::Context, colours: Option<Colours>) {
    match colours {
        Some(Colours::Light) => ctx.set_theme(egui::Theme::Light),
        Some(Colours::Dark) => ctx.set_theme(egui::Theme::Dark),
        None => {}
    }
}

const INSTALL_NOTE: &str = "This is inside the game's install folder. Some of it may have come with the game, which won't make it again. If the game breaks, use the store's Verify or Repair.";

/// Something to know about a place before clearing it, and whether it may still start with a tick.
fn note_for(g: &Group) -> Option<(String, bool)> {
    if !g.shared_with.is_empty() {
        let names = g.shared_with.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        let more = if g.shared_with.len() > 3 { " and others" } else { "" };
        return Some((format!("Also used by {names}{more}. Ticking this affects them too."), false));
    }
    if g.programs > 0 {
        let what = if g.programs == 1 { "a program".into() } else { format!("{} programs", words::number(g.programs)) };
        return Some((format!("This holds {what}, so a game may be installed here. Clearing it could break that game."), false));
    }
    // A place that the user picked is there on purpose.
    (g.in_install_folder() && matches!(g.kind, Kind::Settings | Kind::Cache | Kind::Unknown)).then(|| (INSTALL_NOTE.to_owned(), g.added))
}

/// Whatever has a serious warning starts without a tick, so it only goes when the user says so.
fn line_for(g: &Group) -> Line {
    let note = note_for(g);
    Line::group(g, note.as_ref().is_none_or(|n| n.1), note.map(|n| n.0))
}

fn why_kept(g: &Group) -> &'static str {
    match g.kind {
        Kind::Save => "Your progress. Reset settings never takes saves.",
        Kind::Mixed => "Settings and saves are in the same place here, so it stays.",
        Kind::Cache => "Clear cache and logs is the button for this.",
        Kind::Unknown => "Nothing says what this is, so it stays.",
        _ => "It's listed as settings, but its name looks like a save, so it stays.",
    }
}

impl App {
    pub fn new(pc: Pc, shell: Arc<dyn Shell>, ctx: &egui::Context) -> App {
        crate::look::set_up(ctx);
        let (settings, problem) = Settings::open(&pc.data_dir);
        if let Some(z) = settings.zoom.filter(|z| ZOOM.contains(z)) {
            ctx.set_zoom_factor(z);
        }
        set_colours(ctx, settings.colours);
        let mut app = App {
            selected: settings.last.clone(),
            settings,
            pc: Arc::new(pc),
            shell,
            ctx: ctx.clone(),
            done: channel(),
            waiting: 0,
            catalog: None,
            fresh: None,
            found: vec![],
            steam: None,
            scanner: None,
            interrupted: VecDeque::new(),
            entries: vec![],
            filter: String::new(),
            show: Show::All,
            to_top: false,
            find_row: true,
            in_rows: false,
            busy: None,
            dialog: None,
            picking: false,
            list_status: String::new(),
            loading_list: false,
            looking: true,
            problem,
            has_practice: false,
        };
        app.away(
            |pc| {
                pc.packs().clean_up();
                pc.lists.load()
            },
            |app, list| {
                app.catalog = list.map(Arc::new);
                app.looking = false;
                app.look_for_games(|app| {
                    app.look_for_interrupted();
                    let week = chrono::TimeDelta::days(7);
                    if app.catalog.is_none() || app.pc.lists.last_checked().is_none_or(|t| chrono::Utc::now() - t > week) {
                        app.update_list();
                    } else {
                        app.show_list_status();
                    }
                });
            },
        );
        app
    }

    // ---- Work on other threads ----

    fn away<T: Send + 'static>(&mut self, work: impl FnOnce(&Pc) -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let (pc, done, ctx) = (self.pc.clone(), self.done.0.clone(), self.ctx.clone());
        self.waiting += 1;
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&pc)));
            let next: Then = match result {
                Ok(v) => Box::new(move |app| then(app, v)),
                Err(_) => Box::new(App::after_crash),
            };
            // This only fails when the window is gone.
            let _ = done.send(next);
            ctx.request_repaint();
        });
    }

    /// Lets a test see what happens when a piece of work crashes.
    #[doc(hidden)]
    pub fn crash_for_test(&mut self) {
        self.busy = Some(("Crashing".into(), Instant::now()));
        self.away(|_| panic!("made-up crash"), |_, ()| {});
    }

    fn after_crash(&mut self) {
        self.busy = None;
        self.picking = false;
        self.looking = false;
        self.loading_list = false;
        self.entries.iter_mut().for_each(|e| e.scanning = false);
        self.problem = Some("Something unexpected went wrong. If you were changing a game, look at Backups on its page.".into());
        self.look_for_interrupted();
    }

    /// Takes in finished work. Called before every drawing of the window.
    pub fn catch_up(&mut self) {
        while let Ok(next) = self.done.1.try_recv() {
            self.waiting -= 1;
            next(self);
        }
        if !self.is_idle() {
            return;
        }
        if let Some(b) = self.interrupted.pop_front() {
            self.ask_about(b);
        } else if let Some(list) = self.fresh.take() {
            self.catalog = Some(list);
            self.rebuild(None, |_| {});
        }
    }

    /// True when the user isn't in the middle of something.
    pub fn is_idle(&self) -> bool {
        self.busy.is_none() && self.dialog.is_none() && !self.picking && !self.looking
    }

    // ---- The list of games ----

    pub fn has_list(&self) -> bool {
        self.catalog.is_some()
    }

    fn show_list_status(&mut self) {
        self.list_status = match self.pc.lists.last_checked() {
            Some(d) => format!("Location list checked {}", words::date(&d)),
            None => "No location list yet".into(),
        };
    }

    fn update_list(&mut self) {
        if self.loading_list {
            return;
        }
        self.loading_list = true;
        self.list_status = "Getting the newest location list".into();
        self.away(
            |pc| pc.lists.refresh(),
            |app, result| {
                app.loading_list = false;
                match result {
                    Ok(fresh) => {
                        if let Some(f) = fresh {
                            app.fresh = Some(Arc::new(f));
                        }
                        app.settle(LIST_PROBLEM);
                        app.show_list_status();
                    }
                    Err(_) if app.catalog.is_some() => app.list_status = "Couldn't check for a newer list".into(),
                    Err(e) => {
                        app.list_status = "No location list yet".into();
                        app.problem = Some(format!("{LIST_PROBLEM}. Check your internet connection, then press Update list. ({e})"));
                    }
                }
            },
        );
    }

    /// Takes back a message that is no longer true. Any other message stays until it's read.
    fn settle(&mut self, about: &str) {
        if self.problem.as_ref().is_some_and(|p| p.starts_with(about)) {
            self.problem = None;
        }
    }

    fn look_for_games(&mut self, then: impl FnOnce(&mut App) + Send + 'static) {
        if self.looking {
            return;
        }
        self.looking = true;
        self.away(
            |pc| (pc.find_games)(),
            |app, got| {
                app.steam = got.steam;
                app.found = got.found.games;
                if !got.found.problems.is_empty() {
                    app.problem = Some(format!("{STORE_PROBLEM}. {}", got.found.problems.join(" ")));
                } else {
                    app.settle(STORE_PROBLEM);
                }
                app.rebuild(None, then);
            },
        );
    }

    /// Puts the list together from the stores, the games the user added and the backups.
    fn rebuild(&mut self, select: Option<String>, then: impl FnOnce(&mut App) + Send + 'static) {
        self.looking = true;
        let (mut games, settings, steam) = (self.found.clone(), self.settings.clone(), self.steam.clone());
        let catalog = self.catalog.clone().unwrap_or_default();
        self.away(
            move |pc| {
                // A store can sell this app too, and it must not clear its own data.
                if let Some(me) = std::env::current_exe().ok().and_then(|p| names::real_path(&p)) {
                    games.retain(|g| !g.install.as_ref().and_then(|d| names::real_path(d)).is_some_and(|d| names::is_inside(&me, &d, names::HOST_FOLDS)));
                }
                let backups: Vec<Backup> = pc.backups.list().into_iter().filter(|b| b.state != State::Copying).collect();
                // A game that was added by hand before its store was known keeps its own page when there is something on it.
                let used = |a: &&AddedGame| {
                    let key = added_key(a);
                    settings.places.contains_key(&key) || settings.matches.contains_key(&key) || backups.iter().any(|b| b.game_key == key)
                };
                let mine: HashSet<String> = settings.added.iter().filter(used).map(|a| names::path_key(&a.folder, names::HOST_FOLDS)).collect();
                games.retain(|g| !g.install.as_ref().is_some_and(|d| mine.contains(&names::path_key(d, names::HOST_FOLDS))));
                let mut folders: HashSet<String> = games.iter().filter_map(|g| g.install.as_ref()).map(|d| names::path_key(d, names::HOST_FOLDS)).collect();
                for a in &settings.added {
                    if folders.insert(names::path_key(&a.folder, names::HOST_FOLDS)) {
                        games.push(Game::new(Store::Other, &a.id, &a.name, Some(a.folder.clone()).filter(|f| f.exists())));
                    }
                }
                let has_practice = practice::exists(&pc.folders);
                if has_practice {
                    games.push(practice::game());
                }
                let installed: HashSet<String> = games.iter().map(Game::key).collect();
                // A game that was removed can still have backups, and they shouldn't be hidden.
                let mut keys = installed.clone();
                let mut by_game: HashMap<String, Vec<Backup>> = HashMap::new();
                for b in backups {
                    if b.game_key != practice::KEY && keys.insert(b.game_key.clone()) {
                        games.push(Game::from_backup(&b));
                    }
                    by_game.entry(b.game_key.clone()).or_default().push(b);
                }
                let mut entries: Vec<Entry> = games
                    .iter()
                    .map(|g| {
                        let key = g.key();
                        let (data, matched) = find_data(g, &key, &catalog, &settings.matches);
                        let has_added = settings.places.get(&key).is_some_and(|p| p.iter().any(|p| !p.removed));
                        Entry { game: g.clone(), data, matched, installed: installed.contains(&key), scan: None, scanning: false, result: None, backups: by_game.remove(&key).unwrap_or_default(), has_added, turn: 0 }
                    })
                    .collect();
                entries.sort_by_key(|e| names::fold(&e.game.name));
                let scanner = Scanner {
                    installed_names: entries.iter().filter_map(|e| Some(e.data.as_ref()?.name.clone())).collect(),
                    catalog,
                    computer: pc.folders.clone(),
                    steam,
                    data_dir: pc.data_dir.clone(),
                    installed: games,
                    added: settings.places,
                };
                (entries, scanner, has_practice)
            },
            move |app, (entries, scanner, has_practice)| {
                app.looking = false;
                // What is on a page stays there until the new look at it is done, so that nothing jumps.
                let mut old: HashMap<String, Entry> = app.entries.drain(..).map(|e| (e.game.key(), e)).collect();
                app.entries = entries;
                for e in &mut app.entries {
                    let Some(o) = old.remove(&e.game.key()) else { continue };
                    (e.turn, e.result) = (o.turn, o.result);
                    if o.data.map(|d| d.name.clone()) == e.data.as_ref().map(|d| d.name.clone()) {
                        e.scan = o.scan;
                    }
                }
                app.scanner = Some(Arc::new(scanner));
                app.has_practice = has_practice;
                app.find_row = select.is_some() || app.find_row;
                // Someone who is answering a question stays on the page it's about.
                let answering = app.busy.is_some() || app.dialog.is_some() || app.picking;
                let wanted = if answering { app.selected.take() } else { select.or(app.selected.take()) };
                app.selected = wanted.filter(|k| app.entry(k).is_some()).or_else(|| Some(app.entries.first()?.game.key()));
                app.refresh_selected();
                then(app);
            },
        );
    }

    /// So that a game that was just added is never hidden.
    fn show_all(&mut self) {
        self.filter.clear();
        self.show = Show::All;
    }

    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.game.key() == key)
    }

    fn entry_mut(&mut self, key: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.game.key() == key)
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entry(self.selected.as_deref()?)
    }

    fn refresh_selected(&mut self) {
        if let Some(key) = self.selected.clone() {
            self.refresh(key, |_| {});
        }
    }

    /// Looks again at one game's files and backups.
    fn refresh(&mut self, key: String, then: impl FnOnce(&mut App) + Send + 'static) {
        let scanner = self.scanner.clone();
        let Some(e) = self.entry_mut(&key) else { return then(self) };
        e.scanning = true;
        e.turn += 1;
        let turn = e.turn;
        let (game, data) = (e.game.clone(), e.scan_data());
        let wanted = key.clone();
        self.away(
            move |pc| {
                let backups = pc.backups.list().into_iter().filter(|b| b.game_key == wanted && b.state != State::Copying).collect();
                let scan = scanner.map(|s| Arc::new(s.scan(&game, &data, &*pc.registry)));
                (scan, backups)
            },
            move |app, (scan, backups): (_, Vec<Backup>)| {
                if let Some(e) = app.entry_mut(&key).filter(|e| e.turn == turn) {
                    (e.scan, e.backups, e.scanning) = (scan, backups, false);
                }
                then(app);
            },
        );
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.pc.data_dir) {
            self.problem = Some(format!("Your choice couldn't be saved. ({e})"));
        }
    }

    // ---- Buttons ----

    pub fn press(&mut self, press: Press) {
        match press {
            Press::Select(key) => {
                self.selected = Some(key);
                self.refresh_selected();
            }
            Press::Options => self.dialog = Some(Dialog::Options),
            Press::Colours(c) => {
                self.settings.colours = c;
                match c {
                    Some(_) => set_colours(&self.ctx, c),
                    None => self.ctx.set_theme(egui::ThemePreference::System),
                }
                self.save_settings();
            }
            // The window itself notices the new size, and keeps it.
            Press::Zoom(z) => self.ctx.set_zoom_factor(z),
            Press::Welcomed => {
                self.settings.welcomed = true;
                self.save_settings();
            }
            Press::Filter => {}
            Press::AddGame => self.pick(Pick::GameFolder, App::add_game),
            Press::LookAgain => self.look_for_games(|_| {}),
            Press::TogglePractice => self.toggle_practice(),
            Press::BackupsFolder => {
                let _ = std::fs::create_dir_all(&self.pc.backups.folder);
                self.shell.show_folder(&self.pc.backups.folder);
            }
            Press::UpdateList => self.update_list(),
            Press::Credits => self.dialog = Some(Dialog::Credits),
            Press::CloseProblem => self.problem = None,
            Press::CloseResult => {
                if let Some(e) = self.selected.clone().and_then(|k| self.entry_mut(&k)) {
                    e.result = None;
                }
            }
            Press::ChangeMatch => self.ask_which(),
            Press::Clear(Reason::ResetSettings) => self.look_first(App::review_reset),
            Press::Clear(reason) => self.look_first(move |app| app.review_clear(reason)),
            Press::AddFolder => self.pick_for(Pick::DataFolder, App::check_place),
            Press::AddFile => self.pick_for(Pick::DataFile, App::check_place),
            Press::ChangeLabel(path) => {
                if let Some(key) = self.selected.clone() {
                    self.check_place(key, path);
                }
            }
            Press::RemovePlace(path) => self.remove_place(&path),
            Press::OpenPlace(path) => self.shell.show_folder(if path.is_dir() { &path } else { path.parent().unwrap_or(&path) }),
            Press::NotListed => self.pick_match(""),
            Press::Rename => {
                if let Some(e) = self.current() {
                    self.dialog = Some(Dialog::Name(NameForm { key: e.game.key(), name: e.game.name.clone() }));
                }
            }
            Press::RemoveGame => self.review_remove_game(),
            Press::Export => self.look_first(App::review_export),
            Press::Import => self.pick_for(Pick::ImportFrom, App::check_import),
            Press::OpenSaves => {
                if let Some(f) = self.current().and_then(|e| e.scan.as_ref()?.saves().find_map(|g| g.folder.clone())) {
                    self.shell.show_folder(&f);
                }
            }
            Press::Restore(id) => self.review_restore(&id),
            Press::DeleteBackup(id) => self.review_delete(&id),
            Press::OpenBackup(id) => self.shell.show_folder(&self.pc.backups.folder_of(&id)),
            Press::Yes if matches!(self.dialog, Some(Dialog::Place(_) | Dialog::Name(_))) => match self.dialog.take() {
                Some(Dialog::Place(f)) => self.save_place(f),
                Some(Dialog::Name(f)) => self.rename_game(f),
                _ => {}
            },
            Press::Yes => {
                if matches!(&self.dialog, Some(Dialog::Review(r)) if r.can_yes())
                    && let Some(Dialog::Review(r)) = self.dialog.take()
                {
                    self.settings.welcomed = true;
                    let chosen = r.chosen().cloned().collect();
                    (r.on_yes)(self, chosen);
                }
            }
            Press::No => self.dialog = None,
            Press::Search => {
                if let (Some(Dialog::Which(w)), Some(c)) = (&mut self.dialog, &self.catalog) {
                    w.results = search(c, &w.search);
                }
            }
            Press::PickMatch(name) => self.pick_match(&name),
        }
    }

    fn pick(&mut self, what: Pick, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
        self.picking = true;
        let waiting = self.shell.pick(what);
        self.away(
            move |_| waiting(),
            |app, got| {
                app.picking = false;
                if let Some(path) = got {
                    then(app, path);
                }
            },
        );
    }

    /// Picks something for the game whose page is open now, whichever page is open afterwards.
    fn pick_for(&mut self, what: Pick, then: impl FnOnce(&mut App, String, PathBuf) + Send + 'static) {
        if let Some(key) = self.selected.clone() {
            self.pick(what, move |app, path| then(app, key, path));
        }
    }

    fn add_game(&mut self, picked: PathBuf) {
        let folder = names::through_links(&picked);
        let holds_more = folder.parent().is_none() || self.pc.folders.all().any(|p| names::is_same_or_inside(p, &folder, names::HOST_FOLDS));
        let shared = System::here() == System::Mac && folder == std::path::Path::new("/Applications");
        if holds_more || shared {
            self.problem = Some("That folder holds more than one game or program. Pick the game's own folder.".into());
            return;
        }
        // Outside the test above, this turns away folders of the system, of other users and of other programs.
        let main_place = self.scanner.as_ref().and_then(|s| {
            let none = Game::new(Store::Other, "", "", None);
            // A folder inside another game is allowed here: some games come with a second one.
            Guard::new(s.roots(&none), vec![self.pc.data_dir.clone()], vec![]).check_game_folder(&folder)
        });
        let holds_games = self.entries.iter().any(|e| e.game.install.as_ref().is_some_and(|d| names::is_inside(d, &folder, names::HOST_FOLDS)));
        if let Some(why) = main_place.or_else(|| holds_games.then(|| "other games are installed inside it".into())) {
            self.problem = Some(format!("That folder can't be added as a game, because {why}. Pick the game's own folder."));
            return;
        }
        let known = self.entries.iter().find(|e| e.game.install.as_ref().is_some_and(|d| names::same_path(d, &folder, names::HOST_FOLDS)));
        if let Some(e) = known.filter(|e| e.installed) {
            return self.press(Press::Select(e.game.key()));
        }
        // Taken off the list before, and still here because of its backups. Adding it again brings back the same page.
        if let Some(e) = known.filter(|e| e.game.store == Store::Other) {
            let key = e.game.key();
            self.settings.added.push(AddedGame { id: e.game.id.clone(), name: e.game.name.clone(), folder });
            self.save_settings();
            return self.rebuild(Some(key), |_| {});
        }
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let name = name.strip_suffix(".app").unwrap_or(&name).to_owned();
        let mut id = format!("{:x}", chrono::Utc::now().timestamp_micros());
        while self.settings.added.iter().any(|a| a.id == id) {
            id.push('0');
        }
        let game = AddedGame { id, name, folder };
        let key = added_key(&game);
        self.settings.added.push(game);
        self.save_settings();
        self.show_all();
        self.rebuild(Some(key.clone()), move |app| {
            if app.is_idle() && app.current().is_some_and(|e| e.game.key() == key && e.data.is_none() && !e.has_added) {
                app.ask_which();
            }
        });
    }

    fn rename_game(&mut self, f: NameForm) {
        let name = f.name.trim();
        if let Some(a) = self.settings.added.iter_mut().find(|a| added_key(a) == f.key)
            && !name.is_empty()
        {
            a.name = name.to_owned();
            // The page keeps its match, which a new name could otherwise change.
            if let Some(e) = self.entries.iter().find(|e| e.game.key() == f.key && self.catalog.is_some()) {
                self.settings.matches.entry(f.key.clone()).or_insert_with(|| e.data.as_ref().map(|d| d.name.clone()).unwrap_or_default());
            }
            self.save_settings();
            self.rebuild(Some(f.key), |_| {});
        }
    }

    pub fn is_added_game(&self, key: &str) -> bool {
        self.settings.added.iter().any(|a| added_key(a) == key)
    }

    fn review_remove_game(&mut self) {
        let Some(e) = self.current().filter(|e| self.is_added_game(&e.game.key())) else { return };
        let key = e.game.key();
        let review = Review {
            title: format!("Remove {} from your list?", e.game.name),
            intro: "The app forgets this game and the folders you added to it. The game's own files stay where they are, and so do its backups.".into(),
            yes: "Remove from list",
            ..Review::new(move |app, _| {
                app.settings.added.retain(|a| added_key(a) != key);
                app.settings.matches.remove(&key);
                app.settings.places.entry(key).or_default().iter_mut().for_each(|p| p.removed = true);
                app.settings.places.retain(|_, p| !p.is_empty());
                app.save_settings();
                app.rebuild(None, |_| {});
            })
        };
        self.ask(review);
    }

    // ---- Places the user adds ----

    /// Looks at what the user picked, and asks what's in it when the app may use it.
    fn check_place(&mut self, key: String, picked: PathBuf) {
        let (Some(e), Some(scanner)) = (self.entry(&key).filter(|e| !e.is_practice()), self.scanner.clone()) else { return };
        let game = e.game.clone();
        self.busy = Some(("Looking at what you picked".into(), Instant::now()));
        self.away(
            move |_| added::look(&picked, &scanner.guard(&game)).map_err(|why| (picked, why)),
            move |app, got| {
                app.busy = None;
                match got {
                    Ok(look) => {
                        let old = app.settings.places.get(&key).and_then(|l| l.iter().find(|p| !p.removed && names::same_path(&p.path, &look.path, names::HOST_FOLDS)));
                        let (label, is_new) = (old.map_or(look.guess, |p| p.label), old.is_none());
                        app.dialog = Some(Dialog::Place(PlaceForm { key, look, label, is_new }));
                    }
                    Err((picked, why)) => app.tell(&key, format!("{} can't be added, because {why}.", picked.display()), true),
                }
            },
        );
    }

    fn save_place(&mut self, f: PlaceForm) {
        let list = self.settings.places.entry(f.key.clone()).or_default();
        list.retain(|p| !names::same_path(&p.path, &f.look.path, names::HOST_FOLDS));
        list.push(AddedPlace { path: f.look.path, label: f.label, removed: false });
        self.save_settings();
        self.rebuild(Some(f.key), |_| {});
    }

    fn remove_place(&mut self, path: &std::path::Path) {
        let Some(key) = self.selected.clone() else { return };
        for p in self.settings.places.entry(key.clone()).or_default() {
            if p.path == path {
                p.removed = true;
            }
        }
        self.save_settings();
        let text = format!("{} is off this page. Its files are still where they were.", path.display());
        self.rebuild(Some(key.clone()), move |app| app.tell(&key, text, false));
    }

    fn tell(&mut self, key: &str, text: String, problem: bool) {
        self.to_top = true;
        if let Some(e) = self.entry_mut(key) {
            e.result = Some(Note { problem, ..text.into() });
        }
    }

    fn toggle_practice(&mut self) {
        let remove = self.has_practice;
        self.settings.welcomed = true;
        self.save_settings();
        self.busy = Some(("Setting up the practice game".into(), Instant::now()));
        self.away(
            move |pc| {
                if !remove {
                    return practice::create(&pc.folders);
                }
                practice::remove(&pc.folders)?;
                pc.backups.list().iter().filter(|b| b.game_key == practice::KEY).try_for_each(|b| pc.backups.delete(&b.id))
            },
            move |app, result| {
                app.busy = None;
                if let Err(e) = result {
                    app.problem = Some(format!("The practice game couldn't be changed. ({e})"));
                }
                app.show_all();
                app.rebuild((!remove).then(|| practice::KEY.to_owned()), |_| {});
            },
        );
    }

    // ---- Which game is this? ----

    fn ask_which(&mut self) {
        let (Some(e), Some(c)) = (self.current(), &self.catalog) else { return };
        let name = e.game.name.clone();
        self.dialog = Some(Dialog::Which(Which { key: e.game.key(), results: search(c, &name), search: name.clone(), name }));
    }

    fn pick_match(&mut self, name: &str) {
        let Some(Dialog::Which(w)) = self.dialog.take() else { return };
        self.settings.matches.insert(w.key.clone(), name.to_owned());
        self.save_settings();
        self.rebuild(Some(w.key), |_| {});
    }

    // ---- What the window remembers ----

    /// Keeps a text size that was changed with the keyboard.
    pub fn note_zoom(&mut self) {
        let now = self.ctx.zoom_factor();
        let kept = now.clamp(*ZOOM.start(), *ZOOM.end());
        if kept != now {
            self.ctx.set_zoom_factor(kept);
        }
        if (self.settings.zoom.unwrap_or(1.0) - kept).abs() > 0.001 {
            self.settings.zoom = Some(kept);
            self.save_settings();
        }
    }

    /// Called when the window closes. Not being able to write this down is no reason to bother anyone.
    pub fn note_closing(&mut self, window: Option<Shape>) {
        let mut new = self.settings.clone();
        new.last = self.selected.clone().or(new.last);
        new.window = window.or(new.window);
        if new != self.settings {
            self.settings = new;
            let _ = self.settings.save(&self.pc.data_dir);
        }
    }

    // ---- Steps that change something ----

    /// Looks at the files once more, so that the review shows them as they are now.
    fn look_first(&mut self, then: impl FnOnce(&mut App) + Send + 'static) {
        let Some(key) = self.selected.clone() else { return };
        self.busy = Some(("Looking at this game's files".into(), Instant::now()));
        self.refresh(key.clone(), move |app| {
            app.busy = None;
            // The list may have been put together again meanwhile. What follows is still about the same game.
            if app.entry(&key).is_some() {
                app.selected = Some(key);
                then(app);
            }
        });
    }

    /// Runs one step, then looks again, and always ends with a plain sentence about what happened.
    fn work(&mut self, busy: &str, key: String, step: impl FnOnce(&Pc) -> Result<Note, Trouble> + Send + 'static) {
        if let Some(e) = self.entry_mut(&key) {
            e.result = None;
        }
        self.pc.backups.progress.start(0);
        self.busy = Some((busy.to_owned(), Instant::now()));
        self.away(step, move |app, result| {
            let problem = result.is_err();
            app.pc.backups.progress.start(0);
            app.to_top = true;
            let note = result.unwrap_or_else(|t| Note { problem: true, ..t.text.into() });
            if let Some(e) = app.entry_mut(&key) {
                e.result = Some(note);
            }
            app.refresh(key, move |app| {
                app.busy = None;
                if problem {
                    app.look_for_interrupted();
                }
            });
        });
    }

    fn ask(&mut self, review: Review) {
        self.dialog = Some(Dialog::Review(Box::new(review)));
    }

    /// The parts of the current game that every step needs.
    fn parts(&self) -> Option<(&Entry, Arc<Scan>, Arc<Scanner>)> {
        self.parts_of(self.selected.as_deref()?)
    }

    /// The same for the game that a question was about. The list can change while the question is open, so what comes
    /// after a yes never goes by which game is selected.
    fn parts_of(&self, key: &str) -> Option<(&Entry, Arc<Scan>, Arc<Scanner>)> {
        let e = self.entry(key)?;
        Some((e, e.scan.clone()?, self.scanner.clone()?))
    }

    fn game_is_gone(&mut self) {
        self.problem = Some("That game isn't in the list any more, so nothing was changed.".into());
    }

    fn review_reset(&mut self) {
        let Some((e, scan, _)) = self.parts().filter(|p| p.0.can(Reason::ResetSettings)) else { return };
        let key = e.game.key();
        let review = Review {
            title: format!("Reset settings for {}?", e.game.name),
            intro: "The ticked files move to a backup, and the game starts with fresh ones. You can restore the backup at any time.".into(),
            lines_title: "Will be reset",
            lines: scan.settings().map(line_for).collect(),
            kept_title: "Will be kept",
            kept: scan.groups.iter().filter(|g| g.kind != Kind::Settings).map(|g| Line { can_tick: false, ..Line::group(g, false, Some(why_kept(g).into())) }).collect(),
            warnings: e.notices(),
            yes: "Reset settings",
            ..Review::new(move |app, chosen| app.clear(&key, chosen, Reason::ResetSettings, "Resetting settings"))
        };
        self.ask(review);
    }

    fn review_clear(&mut self, reason: Reason) {
        let Some((e, scan, _)) = self.parts().filter(|p| p.0.can(reason)) else { return };
        let key = e.game.key();
        let name = &e.game.name;
        let undo = "Everything ticked moves to a backup first, so you can undo it.";
        let (title, intro, yes, busy, consent) = match reason {
            Reason::ClearCache => (
                format!("Clear cache and logs for {name}?"),
                format!("The game makes these again by itself, though its next start may take longer. Settings and saves stay. {undo}"),
                "Clear cache and logs",
                "Clearing cache and logs",
                None,
            ),
            Reason::ClearSaves => (
                format!("Clear the saves of {name}?"),
                format!("This takes your progress, and the settings stay. {undo}"),
                "Clear saves",
                "Clearing saves",
                Some("I understand that my saves for this game will be cleared"),
            ),
            Reason::ClearUnsorted => (
                format!("Clear the unsorted data of {name}?"),
                format!("Nothing says for sure what this is, so your saves may be in here. {undo}"),
                "Clear unsorted data",
                "Clearing unsorted data",
                Some("I understand that this may include my saves"),
            ),
            _ => (
                format!("Clear everything for {name}?"),
                "This takes your saves too, so the game starts as if it was never played. Everything ticked moves to a backup first.".into(),
                "Clear everything",
                "Clearing game data",
                Some("I understand that my saves for this game will be cleared"),
            ),
        };
        let review = Review {
            title,
            intro,
            lines_title: "Will be cleared",
            lines: scan.taken_by(reason).map(line_for).collect(),
            warnings: if consent.is_some() { e.cloud_notice().into_iter().collect() } else { vec![] },
            yes,
            danger: consent.is_some(),
            consent,
            ..Review::new(move |app, chosen| app.clear(&key, chosen, reason, busy))
        };
        self.ask(review);
    }

    fn clear(&mut self, key: &str, chosen: Vec<Group>, reason: Reason, busy: &str) {
        let Some((e, scan, scanner)) = self.parts_of(key) else { return self.game_is_gone() };
        let (game, practice) = (e.game.clone(), e.is_practice());
        self.work(busy, game.key(), move |pc| {
            let b = pc.changer().clear(&game, &scan, &chosen, &scanner.guard(&game), reason)?;
            let next = if practice {
                "A real game would now make fresh files. Try Restore to bring these back."
            } else {
                "Start the game to let it make fresh files. If something is missing, press Restore."
            };
            Ok(Note { undo: Some(b.id.clone()), ..format!("Done. {} moved to a backup. {next}", words::backup_amount(&b)).into() })
        });
    }

    fn review_export(&mut self) {
        let Some((e, scan, _)) = self.parts().filter(|p| p.0.has_saves()) else { return };
        let unclear = |g: &Group| (g.kind != Kind::Save).then(|| "The list isn't clear about this one, so it's included to be safe.".to_owned());
        let (key, name) = (e.game.key(), save_pack::suggested_name(&e.game.name));
        let review = Review {
            title: format!("Export saves for {}", e.game.name),
            intro: "The ticked saves are copied into one .zip file that you can keep or move to another computer. Nothing in the game changes.".into(),
            lines_title: "Will be copied",
            lines: scan.saves().map(|g| Line::group(g, true, unclear(g))).collect(),
            yes: "Choose where to save it",
            ..Review::new(|app, chosen| app.pick(Pick::ExportTo(name), move |app, target| app.export(&key, chosen, target)))
        };
        self.ask(review);
    }

    fn export(&mut self, key: &str, chosen: Vec<Group>, picked: PathBuf) {
        let Some((e, scan, scanner)) = self.parts_of(key) else { return self.game_is_gone() };
        let target = save_pack::export_target(&picked);
        let game = e.game.clone();
        self.work("Exporting saves", game.key(), move |pc| {
            pc.packs().export(&game, &scan, &chosen, &scanner.guard(&game), &target)?;
            Ok(format!("Saves exported to {}", target.display()).into())
        });
    }

    fn check_import(&mut self, key: String, file: PathBuf) {
        let Some((e, _, scanner)) = self.parts_of(&key) else { return self.game_is_gone() };
        let data = e.scan_data();
        let game = e.game.clone();
        self.busy = Some(("Checking the file".into(), Instant::now()));
        self.away(
            move |pc| pc.packs().open(&file, &game, &data, &scanner),
            move |app, result| {
                app.busy = None;
                match result {
                    Ok(p) => app.review_import(key, p),
                    Err(t) => app.tell(&key, t.text, true),
                }
            },
        );
    }

    fn review_import(&mut self, key: String, p: Preview) {
        let Some((e, _, scanner)) = self.parts_of(&key) else { return self.game_is_gone() };
        let mut warnings: Vec<String> = e.cloud_notice().into_iter().collect();
        if p.moved_account {
            warnings.push("These saves came from another account. They'll go to this computer's account folder, but some games only load saves from the account that made them.".into());
        }
        let own_name = e.scan_data().name.clone();
        if p.info.game != own_name {
            warnings.push(format!("This file was exported for \"{}\". Only go on if that's the same game as {own_name}.", p.info.game));
        }
        if let Some(first) = p.left_out.first() {
            warnings.push(format!("{} in this .zip won't be used. First one: {}, because {}.", words::files(p.left_out.len()), first.place, first.reason));
        }
        let roots = scanner.roots(&e.game);
        let mut folders: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
        for f in &p.files {
            let Some(full) = roots.resolve(&f.path) else { continue };
            let what = if p.replaces.contains(&full) { "replaces yours" } else { "new" };
            folders.entry(full.parent().unwrap_or(&full).to_path_buf()).or_default().push(format!("{}  ({what})", f.path.name()));
        }
        let files = folders.into_iter().map(|(folder, items)| Line::plain(folder.display().to_string(), words::files(items.len()), items));
        let keys = p.registry.iter().map(|k| Line::plain(words::key(&k.path), "Registry".into(), vec![]));
        let replaced = match p.replaces.len() {
            0 => "Nothing you have now will be replaced.".to_owned(),
            n => format!("{} you have now will be replaced, after a backup.", words::files(n)),
        };
        let review = Review {
            title: format!("Import saves for {}?", e.game.name),
            intro: format!("Exported on {}. {replaced} Other saves stay.", words::date(&p.info.created)),
            lines_title: "Will be put in place",
            lines: files.chain(keys).collect(),
            warnings,
            yes: "Import saves",
            ..Review::new(move |app, _| app.import(&key, p))
        };
        self.ask(review);
    }

    fn import(&mut self, key: &str, p: Preview) {
        let Some((e, scan, scanner)) = self.parts_of(key) else { return self.game_is_gone() };
        let game = e.game.clone();
        self.work("Importing saves", game.key(), move |pc| {
            let b = pc.changer().write(&game, &scan.data_name, &p.files, &p.registry, &scanner.guard(&game), Reason::BeforeImport)?;
            if b.is_empty() {
                return Ok("Saves imported.".into());
            }
            Ok(Note { undo: Some(b.id), ..Note::from("Saves imported. The ones they replaced are in a backup, and Restore brings them back.") })
        });
    }

    fn backup(&self, id: &str) -> Option<&Backup> {
        self.current()?.backups.iter().find(|b| b.id == id)
    }

    fn review_restore(&mut self, id: &str) {
        let Some(b) = self.backup(id).cloned() else { return };
        let mut warnings = vec![];
        if b.includes_saves && !b.files.is_empty() {
            warnings.push("This backup includes saves. Progress made since then in the same save files will be swapped for the older one.".to_owned());
        }
        // Only the backup itself still knows about these, so say where the files will go.
        let known = self.settings.places.get(&b.game_key);
        let lost = |p: &&PathBuf| !known.is_some_and(|k| k.iter().any(|k| names::same_path(&k.path, p, names::HOST_FOLDS)));
        warnings.extend(b.picked.iter().filter(lost).map(|p| format!("Some of it goes to {}, a folder that was added by hand and that the app no longer has on its list.", p.display())));
        let review = Review {
            title: "Restore this backup?".into(),
            intro: format!(
                "{}. {}. These files go back where they were. Newer versions of the same files are backed up first, so you can undo this too. Files that aren't in this backup stay as they are.",
                words::date(&b.created),
                words::backup_line(&b)
            ),
            warnings,
            yes: "Restore",
            ..Review::new(|app, _| app.restore(b, "Restoring", "The backup is restored."))
        };
        self.ask(review);
    }

    fn restore(&mut self, b: Backup, busy: &str, after: &'static str) {
        let Some(scanner) = self.scanner.clone() else { return };
        let game = self.entry(&b.game_key).map_or_else(|| Game::from_backup(&b), |e| e.game.clone());
        self.work(busy, game.key(), move |pc| {
            pc.changer().restore(&game, &b, &scanner.guard(&game))?;
            Ok(after.into())
        });
    }

    fn review_delete(&mut self, id: &str) {
        let Some(b) = self.backup(id).cloned() else { return };
        let review = Review {
            title: "Delete this backup for good?".into(),
            intro: format!("{}. {}. This frees {}, and it can't be undone.", words::date(&b.created), words::backup_line(&b), names::size_text(b.size())),
            yes: "Delete backup",
            danger: true,
            consent: b.includes_saves.then_some("I understand that the saves in this backup will be gone"),
            ..Review::new(move |app, _| {
                app.work("Deleting the backup", b.game_key.clone(), move |pc| match pc.backups.delete(&b.id) {
                    Ok(()) => Ok("The backup is deleted.".into()),
                    Err(e) => Err(Trouble::unchanged(format!("The backup couldn't be deleted completely. ({e})"))),
                })
            })
        };
        self.ask(review);
    }

    // ---- After a crash or a power cut ----

    fn look_for_interrupted(&mut self) {
        self.away(|pc| pc.changer().find_interrupted(), |app, list| app.interrupted = list.into());
    }

    /// Offers to put back what an unfinished step had moved.
    fn ask_about(&mut self, b: Backup) {
        // New files stay: they are whole, and deleting is never the safer guess.
        let after = if b.added.is_empty() {
            "Everything that was moved is back as it was."
        } else {
            "Everything that was moved is back as it was. New files that the step had already added were left in place."
        };
        let review = Review {
            title: format!("The last step for {} didn't finish", b.game_name),
            intro: format!(
                "It started on {} and was cut off, so some files may be missing. The app has a full copy of everything it moved and can put it back.",
                words::date(&b.created)
            ),
            yes: "Put everything back",
            no: "Decide later",
            ..Review::new(|app, _| {
                app.selected = Some(b.game_key.clone());
                app.restore(b, "Putting everything back", after);
            })
        };
        self.ask(review);
    }
}

fn added_key(a: &AddedGame) -> String {
    Game::new(Store::Other, &a.id, "", None).key()
}

fn find_data(g: &Game, key: &str, catalog: &Catalog, matches: &BTreeMap<String, String>) -> (Option<Arc<GameData>>, MatchKind) {
    if key == practice::KEY {
        return (Some(Arc::new(practice::data())), MatchKind::BuiltIn);
    }
    if matches.get(key).is_some_and(String::is_empty) {
        return (None, MatchKind::None); // The user said that it isn't in the list.
    }
    if let Some(d) = matches.get(key).and_then(|n| catalog.by_exact_name(n)) {
        return (Some(Arc::new(d.clone())), MatchKind::Chosen);
    }
    match catalog.find(g) {
        Some((d, kind)) => (Some(Arc::new(d.clone())), kind),
        None => (None, MatchKind::None),
    }
}

fn search(catalog: &Catalog, text: &str) -> Vec<(String, bool)> {
    catalog.search(text, 40).into_iter().map(|g| (g.name.clone(), g.has_locations())).collect()
}
