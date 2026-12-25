//! What the window knows, and everything its buttons do. Slow work happens on other threads.

use crate::review::{Line, Review};
use crate::settings::{AddedGame, Settings};
use crate::shell::{Pick, Shell};
use crate::words;
use eframe::egui;
use gm_core::System;
use gm_core::backup::{Backup, Reason, State};
use gm_core::catalog::{Catalog, GameData, MatchKind};
use gm_core::changer::Trouble;
use gm_core::names;
use gm_core::pc::Pc;
use gm_core::practice;
use gm_core::save_pack::{self, Preview};
use gm_core::scan::{Group, Kind, Scan, Scanner};
use gm_core::stores::{Game, Store};
use std::collections::{BTreeMap, HashSet, VecDeque};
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
}

impl Entry {
    pub fn has_places(&self) -> bool {
        self.data.as_ref().is_some_and(|d| d.has_locations())
    }

    pub fn is_practice(&self) -> bool {
        self.matched == MatchKind::BuiltIn
    }

    pub fn can_reset(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| s.settings().next().is_some())
    }

    pub fn can_clear(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| !s.groups.is_empty())
    }

    pub fn has_saves(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| s.saves().next().is_some())
    }

    /// Things to know before pressing anything.
    pub fn notices(&self) -> Vec<String> {
        let Some(scan) = &self.scan else { return vec![] };
        let mut out: Vec<String> = self.cloud_notice().into_iter().collect();
        if !scan.save_places_known && self.can_reset() {
            out.push("The list doesn't say where this game keeps its saves. The app holds back anything that looks like one, but check the review before you reset.".into());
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

pub enum Dialog {
    Review(Box<Review>),
    Which(Which),
    /// Who made the parts and the list.
    Credits,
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
    CloseProblem,
    CloseResult,
    ChangeMatch,
    Reset,
    Export,
    Import,
    OpenSaves,
    Clear,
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

const INSTALL_NOTE: &str = "This is inside the game's install folder. Some of it may have come with the game, which won't make it again. If the game breaks, use the store's Verify or Repair.";

fn note_for(g: &Group) -> Option<String> {
    if !g.shared_with.is_empty() {
        let names = g.shared_with.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        let more = if g.shared_with.len() > 3 { " and others" } else { "" };
        return Some(format!("Also used by {names}{more}. Ticking this affects them too."));
    }
    (g.in_install_folder() && matches!(g.kind, Kind::Settings | Kind::Unknown)).then(|| INSTALL_NOTE.to_owned())
}

fn why_kept(g: &Group) -> &'static str {
    match g.kind {
        Kind::Save => "Your progress. Reset settings never takes saves.",
        Kind::Mixed => "Settings and saves are in the same place here, so it stays.",
        Kind::Unknown => "The list doesn't say what this is, so it stays.",
        _ => "It's listed as settings, but its name looks like a save, so it stays.",
    }
}

impl App {
    pub fn new(pc: Pc, shell: Arc<dyn Shell>, ctx: &egui::Context) -> App {
        crate::look::set_up(ctx);
        let mut app = App {
            settings: Settings::load(&pc.data_dir),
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
            selected: None,
            filter: String::new(),
            busy: None,
            dialog: None,
            picking: false,
            list_status: String::new(),
            loading_list: false,
            looking: true,
            problem: None,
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
                        app.problem = None;
                        app.show_list_status();
                    }
                    Err(_) if app.catalog.is_some() => app.list_status = "Couldn't check for a newer list".into(),
                    Err(e) => {
                        app.list_status = "No location list yet".into();
                        app.problem = Some(format!("The location list couldn't be downloaded. Check your internet connection, then press Update list. ({e})"));
                    }
                }
            },
        );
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
                app.problem = (!got.found.problems.is_empty()).then(|| got.found.problems.join(" "));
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
                for b in pc.backups.list() {
                    if b.game_key != practice::KEY && keys.insert(b.game_key.clone()) {
                        games.push(Game::from_backup(&b));
                    }
                }
                let mut entries: Vec<Entry> = games
                    .iter()
                    .map(|g| {
                        let key = g.key();
                        let (data, matched) = find_data(g, &key, &catalog, &settings.matches);
                        Entry { game: g.clone(), data, matched, installed: installed.contains(&key), scan: None, scanning: false, result: None, backups: vec![] }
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
                };
                (entries, scanner, has_practice)
            },
            move |app, (entries, scanner, has_practice)| {
                app.looking = false;
                app.entries = entries;
                app.scanner = Some(Arc::new(scanner));
                app.has_practice = has_practice;
                let wanted = select.or(app.selected.take());
                app.selected = wanted.filter(|k| app.entry(k).is_some()).or_else(|| Some(app.entries.first()?.game.key()));
                app.refresh_selected();
                then(app);
            },
        );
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
        let (game, data) = (e.game.clone(), e.data.clone().filter(|d| d.has_locations()));
        let wanted = key.clone();
        self.away(
            move |pc| {
                let backups = pc.backups.list().into_iter().filter(|b| b.game_key == wanted && b.state != State::Copying).collect();
                let scan = scanner.zip(data).map(|(s, d)| Arc::new(s.scan(&game, &d, &*pc.registry)));
                (scan, backups)
            },
            move |app, (scan, backups): (_, Vec<Backup>)| {
                if let Some(e) = app.entry_mut(&key) {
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
            Press::Reset => self.look_first(App::review_reset),
            Press::Clear => self.look_first(App::review_clear),
            Press::Export => self.look_first(App::review_export),
            Press::Import => self.pick(Pick::ImportFrom, App::check_import),
            Press::OpenSaves => {
                if let Some(f) = self.current().and_then(|e| e.scan.as_ref()?.saves().find_map(|g| g.folder.clone())) {
                    self.shell.show_folder(&f);
                }
            }
            Press::Restore(id) => self.review_restore(&id),
            Press::DeleteBackup(id) => self.review_delete(&id),
            Press::OpenBackup(id) => self.shell.show_folder(&self.pc.backups.folder_of(&id)),
            Press::Yes => {
                if matches!(&self.dialog, Some(Dialog::Review(r)) if r.can_yes())
                    && let Some(Dialog::Review(r)) = self.dialog.take()
                {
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

    fn add_game(&mut self, picked: PathBuf) {
        let folder = names::tidy(&picked);
        let holds_more = folder.parent().is_none() || self.pc.folders.all().any(|p| names::is_same_or_inside(p, &folder, names::HOST_FOLDS));
        let shared = System::here() == System::Mac && folder == std::path::Path::new("/Applications");
        if holds_more || shared {
            self.problem = Some("That folder holds more than one game or program. Pick the game's own folder.".into());
            return;
        }
        let known = self.entries.iter().find(|e| e.game.install.as_ref().is_some_and(|d| names::same_path(d, &folder, names::HOST_FOLDS)));
        if let Some(e) = known {
            return self.press(Press::Select(e.game.key()));
        }
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let name = name.strip_suffix(".app").unwrap_or(&name).to_owned();
        let mut id = format!("{:x}", chrono::Utc::now().timestamp_micros());
        while self.settings.added.iter().any(|a| a.id == id) {
            id.push('0');
        }
        let key = Game::new(Store::Other, &id, "", None).key();
        self.settings.added.push(AddedGame { id, name, folder });
        self.save_settings();
        self.filter.clear();
        self.rebuild(Some(key), |app| {
            if app.current().is_some_and(|e| e.data.is_none()) {
                app.ask_which();
            }
        });
    }

    fn toggle_practice(&mut self) {
        let remove = self.has_practice;
        self.away(
            move |pc| {
                if !remove {
                    return practice::create(&pc.folders);
                }
                practice::remove(&pc.folders)?;
                pc.backups.list().iter().filter(|b| b.game_key == practice::KEY).try_for_each(|b| pc.backups.delete(&b.id))
            },
            move |app, result| {
                if let Err(e) = result {
                    app.problem = Some(format!("The practice game couldn't be changed. ({e})"));
                }
                app.filter.clear();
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

    // ---- Steps that change something ----

    /// Looks at the files once more, so that the review shows them as they are now.
    fn look_first(&mut self, then: impl FnOnce(&mut App) + Send + 'static) {
        let Some(key) = self.selected.clone() else { return };
        self.busy = Some(("Looking at this game's files".into(), Instant::now()));
        self.refresh(key, |app| {
            app.busy = None;
            then(app);
        });
    }

    /// Runs one step, then looks again, and always ends with a plain sentence about what happened.
    fn work(&mut self, busy: &str, key: String, step: impl FnOnce(&Pc) -> Result<String, Trouble> + Send + 'static) {
        if let Some(e) = self.entry_mut(&key) {
            e.result = None;
        }
        self.busy = Some((busy.to_owned(), Instant::now()));
        self.away(step, move |app, result| {
            let problem = result.is_err();
            let text = result.unwrap_or_else(|t| t.text);
            if let Some(e) = app.entry_mut(&key) {
                e.result = Some(Note { text, problem });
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
        let e = self.current()?;
        Some((e, e.scan.clone()?, self.scanner.clone()?))
    }

    fn review_reset(&mut self) {
        let Some((e, scan, _)) = self.parts().filter(|p| p.0.can_reset()) else { return };
        let review = Review {
            title: format!("Reset settings for {}?", e.game.name),
            intro: "The ticked files move to a backup, and the game starts with fresh ones. You can restore the backup at any time.".into(),
            lines_title: "Will be reset",
            // Whatever has a warning starts without a tick, so it only goes when the user says so.
            lines: scan.settings().map(|g| Line::group(g, note_for(g).is_none(), note_for(g))).collect(),
            kept_title: "Will be kept",
            kept: scan.saves().map(|g| Line { can_tick: false, ..Line::group(g, false, Some(why_kept(g).into())) }).collect(),
            warnings: e.notices(),
            yes: "Reset settings",
            ..Review::new(|app, chosen| app.clear(chosen, Reason::ResetSettings, "Resetting settings"))
        };
        self.ask(review);
    }

    fn review_clear(&mut self) {
        let Some((e, scan, _)) = self.parts().filter(|p| p.0.can_clear()) else { return };
        let review = Review {
            title: format!("Clear everything for {}?", e.game.name),
            intro: "This takes your saves too, so the game starts as if it was never played. Everything ticked moves to a backup first.".into(),
            lines_title: "Will be cleared",
            lines: scan.groups.iter().map(|g| Line::group(g, note_for(g).is_none(), note_for(g))).collect(),
            warnings: e.cloud_notice().into_iter().collect(),
            yes: "Clear everything",
            danger: true,
            consent: Some("I understand that my saves for this game will be cleared"),
            ..Review::new(|app, chosen| app.clear(chosen, Reason::ClearEverything, "Clearing game data"))
        };
        self.ask(review);
    }

    fn clear(&mut self, chosen: Vec<Group>, reason: Reason, busy: &str) {
        let Some((e, scan, scanner)) = self.parts() else { return };
        let (game, practice) = (e.game.clone(), e.is_practice());
        self.work(busy, game.key(), move |pc| {
            let b = pc.changer().clear(&game, &scan, &chosen, &scanner.guard(&game), reason)?;
            let next = if practice {
                "A real game would now make fresh files. Try Restore below."
            } else {
                "Start the game to let it make fresh files. If something is missing, press Restore below."
            };
            Ok(format!("Done. {} moved to a backup. {next}", words::backup_amount(&b)))
        });
    }

    fn review_export(&mut self) {
        let Some((e, scan, _)) = self.parts().filter(|p| p.0.has_saves()) else { return };
        let unclear = |g: &Group| (g.kind != Kind::Save).then(|| "The list isn't clear about this one, so it's included to be safe.".to_owned());
        let name = save_pack::suggested_name(&e.game.name);
        let review = Review {
            title: format!("Export saves for {}", e.game.name),
            intro: "The ticked saves are copied into one .zip file that you can keep or move to another computer. Nothing in the game changes.".into(),
            lines_title: "Will be copied",
            lines: scan.saves().map(|g| Line::group(g, true, unclear(g))).collect(),
            yes: "Choose where to save it",
            ..Review::new(|app, chosen| app.pick(Pick::ExportTo(name), |app, target| app.export(chosen, target)))
        };
        self.ask(review);
    }

    fn export(&mut self, chosen: Vec<Group>, mut target: PathBuf) {
        let Some((e, scan, scanner)) = self.parts() else { return };
        if target.extension().is_none() {
            target.set_extension("zip");
        }
        let game = e.game.clone();
        self.work("Exporting saves", game.key(), move |pc| {
            pc.packs().export(&game, &scan, &chosen, &scanner.guard(&game), &target)?;
            Ok(format!("Saves exported to {}", target.display()))
        });
    }

    fn check_import(&mut self, file: PathBuf) {
        let Some((e, _, scanner)) = self.parts() else { return };
        let Some(data) = e.data.clone() else { return };
        let game = e.game.clone();
        self.busy = Some(("Checking the file".into(), Instant::now()));
        self.away(
            move |pc| pc.packs().open(&file, &game, &data, &scanner),
            |app, result| {
                app.busy = None;
                match result {
                    Ok(p) => app.review_import(p),
                    Err(t) => {
                        if let Some(e) = app.selected.clone().and_then(|k| app.entry_mut(&k)) {
                            e.result = Some(Note { text: t.text, problem: true });
                        }
                    }
                }
            },
        );
    }

    fn review_import(&mut self, p: Preview) {
        let Some((e, _, scanner)) = self.parts() else { return };
        let mut warnings: Vec<String> = e.cloud_notice().into_iter().collect();
        if p.moved_account {
            warnings.push("These saves came from another account. They'll go to this computer's account folder, but some games only load saves from the account that made them.".into());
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
            ..Review::new(|app, _| app.import(p))
        };
        self.ask(review);
    }

    fn import(&mut self, p: Preview) {
        let Some((e, scan, scanner)) = self.parts() else { return };
        let game = e.game.clone();
        self.work("Importing saves", game.key(), move |pc| {
            pc.changer().write(&game, &scan.data_name, &p.files, &p.registry, &scanner.guard(&game), Reason::BeforeImport)?;
            Ok(if p.replaces.is_empty() { "Saves imported." } else { "Saves imported. The ones they replaced are in a backup below." }.into())
        });
    }

    fn backup(&self, id: &str) -> Option<&Backup> {
        self.current()?.backups.iter().find(|b| b.id == id)
    }

    fn review_restore(&mut self, id: &str) {
        let Some(b) = self.backup(id).cloned() else { return };
        let warning = "This backup includes saves. Progress made since then in the same save files will be swapped for the older one.";
        let review = Review {
            title: "Restore this backup?".into(),
            intro: format!(
                "{}. {}. These files go back where they were. Newer versions of the same files are backed up first, so you can undo this too.",
                words::date(&b.created),
                words::backup_line(&b)
            ),
            warnings: if b.includes_saves && !b.files.is_empty() { vec![warning.into()] } else { vec![] },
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

fn find_data(g: &Game, key: &str, catalog: &Catalog, matches: &BTreeMap<String, String>) -> (Option<Arc<GameData>>, MatchKind) {
    if key == practice::KEY {
        return (Some(Arc::new(practice::data())), MatchKind::BuiltIn);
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
