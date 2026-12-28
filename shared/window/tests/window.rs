//! Opens the real window on a made-up computer and presses the real buttons.

use eframe::egui::{self, Theme, accesskit::Role};
use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
use gm_core::backup::{Reason, State};
use gm_core::folders::Anchor;
use gm_core::list_store::{Answer, ListStore, Web};
use gm_core::pc::{Installed, Pc};
use gm_core::registry::MemoryRegistry;
use gm_core::running::Program;
use gm_core::stores::{Found, Game, Store};
use gm_testing::{FaultyOps, World};
use gm_window::App;
use gm_window::app::{Dialog, Press, Show};
use gm_window::settings::{Colours, Settings};
use gm_window::shell::{Pick, Shell, Waiting};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LIST: &str = "
Space Farm:
  cloud: { steam: true }
  files:
    <winAppData>/Space Farm: { tags: [config] }
    <winAppData>/Space Farm/Slots: { tags: [save] }
    <winAppData>/Space Farm/data.bin: {}
    <base>/config: { tags: [config] }
    <winDir>/farm.ini: { tags: [config] }
  steam: { id: 100 }
Moon Farm (2005): { files: { <winDocuments>/Moon Farm: { tags: [config, save] } } }
Moon Farm (2012): {}
";

struct FakeWeb(Arc<AtomicBool>);

impl Web for FakeWeb {
    fn get(&self, _: Option<&str>) -> io::Result<Answer> {
        if self.0.load(SeqCst) {
            return Err(io::Error::other("offline"));
        }
        let mut text = LIST.to_owned();
        (0..1000).for_each(|i| text += &format!("Filler {i}: {{}}\n"));
        Ok(Answer::New { text, tag: None })
    }
}

#[derive(Default)]
struct FakeShell {
    pick: Mutex<Option<PathBuf>>,
    suggested: Mutex<String>,
    opened: Mutex<Vec<PathBuf>>,
}

impl Shell for FakeShell {
    fn pick(&self, what: Pick) -> Waiting {
        if let Pick::ExportTo(name) = what {
            *self.suggested.lock().unwrap() = name;
        }
        let path = self.pick.lock().unwrap().clone();
        Box::new(move || path)
    }

    fn show_folder(&self, folder: &Path) {
        self.opened.lock().unwrap().push(folder.to_path_buf());
    }
}

struct Test {
    w: World,
    shell: Arc<FakeShell>,
    offline: Arc<AtomicBool>,
    games: Vec<Game>,
}

impl Test {
    fn empty() -> Test {
        Test { w: World::windows(), shell: Arc::default(), offline: Arc::default(), games: vec![] }
    }

    fn full() -> Test {
        let mut t = Test::empty();
        t.games = vec![t.w.game.clone()];
        for (id, name) in [("11", "Harbor Lights"), ("12", "Tiny Rail Yard"), ("13", "Moon Farm")] {
            t.games.push(Game::new(Store::Gog, id, name, Some(t.w.dir(&format!("D/GOG/{name}")))));
        }
        t.w.file(Anchor::Roaming, "Space Farm/options.ini", "volume=1");
        t.w.file(Anchor::Roaming, "Space Farm/controls.ini", "jump=space");
        t.w.file(Anchor::Roaming, "Space Farm/Slots/one.dat", "level 40");
        t.w.file(Anchor::Roaming, "Space Farm/data.bin", "?");
        t.w.file(Anchor::Install, "config/default.ini", "came with the game");
        t
    }

    fn open(&self, theme: Theme) -> Screen {
        let (games, steam) = (self.games.clone(), self.w.steam.clone());
        let pc = Pc {
            folders: self.w.folders.clone(),
            registry: Box::new(MemoryRegistry::default()),
            running: Box::new(self.w.running()),
            ops: Box::new(FaultyOps::default()),
            find_games: Box::new(move || Installed { found: Found { games: games.clone(), problems: vec![] }, steam: Some(steam.clone()) }),
            after_change: |_| {},
            data_dir: self.w.app.clone(),
            lists: ListStore::new(self.w.app.join("List"), Box::new(FakeWeb(self.offline.clone()))).impatient(),
            backups: Pc::backups_in(&self.w.app),
        };
        let shell = self.shell.clone();
        let builder = Harness::builder().with_size([1100.0, 760.0]).with_theme(theme).with_max_steps(200);
        let mut s = Screen(builder.build_eframe(move |cc| App::new(pc, shell, &cc.egui_ctx)));
        s.settle();
        s
    }

    fn snapshot(&self) -> Vec<(String, String)> {
        self.w.snapshot().into_iter().collect()
    }
}

struct Screen(Harness<'static, App>);

impl Screen {
    fn app(&self) -> &App {
        self.0.state()
    }

    /// Draws until all work in the background is done.
    fn settle(&mut self) {
        for _ in 0..2000 {
            self.0.step();
            let a = self.app();
            if a.waiting == 0 && !a.looking && a.busy.is_none() && !a.picking {
                self.0.run_steps(12);
                if self.app().waiting == 0 {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the window never settled");
    }

    /// Presses the topmost button with this text, the way a mouse does.
    fn press(&mut self, text: &str) {
        let at = |s: &Screen| s.0.query_all_by_role_and_label(Role::Button, text).rfind(|n| !n.accesskit_node().is_disabled()).map(|n| n.rect().center());
        // What lies outside the window isn't drawn, so scroll down until it shows.
        for by in [700.0; 6].into_iter().chain([-500.0; 8]) {
            if at(self).is_none() && self.app().dialog.is_none() {
                self.scroll(by);
            }
        }
        let found = at(self).unwrap_or_else(|| panic!("no button \"{text}\" to press"));
        if found.y > 750.0 {
            self.scroll(700.0 - found.y - 60.0);
        } else if found.y < 20.0 {
            self.scroll(200.0 - found.y);
        }
        let p = at(self).unwrap();
        assert!(p.y < 760.0, "\"{text}\" is off the screen");
        self.0.hover_at(p);
        self.0.run_steps(2);
        self.0.drag_at(p);
        self.0.run_steps(1);
        self.0.drop_at(p);
        self.settle();
    }

    fn scroll(&mut self, by: f32) {
        self.0.hover_at(egui::pos2(700.0, 400.0));
        self.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, by), phase: egui::TouchPhase::Move, modifiers: Default::default(), source: egui::MouseWheelSource::Wheel });
        self.0.run_steps(40);
    }

    fn can_press(&self, text: &str) -> bool {
        self.0.query_all_by_role_and_label(Role::Button, text).any(|n| !n.accesskit_node().is_disabled())
    }

    fn shows(&self, text: &str) -> bool {
        self.0.query_all_by_label_contains(text).next().is_some()
    }

    fn tick(&mut self, text: &str) {
        let p = self.0.query_all_by_role_and_label(Role::CheckBox, text).last().unwrap().rect().left_center() + egui::vec2(9.0, 0.0);
        self.0.drag_at(p);
        self.0.run_steps(1);
        self.0.drop_at(p);
        self.settle();
    }

    fn result(&self) -> (String, bool) {
        let r = self.app().current().unwrap().result.clone().expect("no message about what happened");
        (r.text, r.problem)
    }

    fn review(&self) -> &gm_window::review::Review {
        match &self.app().dialog {
            Some(Dialog::Review(r)) => r,
            _ => panic!("no review is open"),
        }
    }

    /// Saves a picture to look at, when `GM_PICTURES` names a folder.
    fn picture(&mut self, name: &str) {
        let Some(folder) = std::env::var_os("GM_PICTURES").map(PathBuf::from) else { return };
        fs::create_dir_all(&folder).unwrap();
        self.0.remove_cursor();
        self.0.run_steps(20);
        self.0.render().unwrap().save(folder.join(format!("{name}.png"))).unwrap();
    }
}

fn reset_then_restore(theme: Theme) {
    let t = Test::full();
    let before = t.snapshot();
    let mut s = t.open(theme);
    let end = if theme == Theme::Dark { "-dark" } else { "" };
    assert_eq!(s.app().entries.iter().map(|e| e.game.name.as_str()).collect::<Vec<_>>(), ["Harbor Lights", "Moon Farm", "Space Farm", "Tiny Rail Yard"]);
    s.press("Space Farm");
    assert!(s.shows("Found 2 files"));
    s.picture(&format!("page{end}"));
    s.press("Reset settings");
    assert_eq!(s.review().lines.iter().map(|l| l.ticked).collect::<Vec<_>>(), [true, false]); // The one in the install folder starts unticked.
    assert_eq!(s.review().kept.len(), 2);
    s.picture(&format!("review{end}"));
    assert_eq!(t.snapshot(), before, "nothing may happen before the yes");
    s.press("Reset settings");
    let (text, problem) = s.result();
    assert!(!problem && text.contains("2 files"), "{text}");
    assert!(!t.w.path(Anchor::Roaming, "Space Farm/options.ini").exists());
    assert!(t.w.path(Anchor::Roaming, "Space Farm/Slots/one.dat").exists());
    assert!(t.w.path(Anchor::Install, "config/default.ini").exists());
    assert!(!s.can_press("Export") && s.can_press("Export saves"));
    s.picture(&format!("after{end}"));
    s.press("Restore");
    s.press("Restore");
    assert!(s.result().0.contains("restored"));
    assert_eq!(t.snapshot(), before);
}

#[test]
fn reset_then_restore_in_light_colours() {
    reset_then_restore(Theme::Light);
}

#[test]
fn reset_then_restore_in_dark_colours() {
    reset_then_restore(Theme::Dark);
}

#[test]
fn cancel_changes_nothing_and_clear_everything_needs_the_tick() {
    let t = Test::full();
    let before = t.snapshot();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    s.press("Reset settings");
    s.press("Cancel");
    assert!(s.app().dialog.is_none());
    s.press("Reset settings");
    s.0.key_press(egui::Key::Escape);
    s.settle();
    assert!(s.app().dialog.is_none());
    s.press("Clear everything");
    s.picture("clear");
    assert!(!s.can_press("Clear everything"));
    s.0.state_mut().press(Press::Yes);
    s.settle();
    assert_eq!(t.snapshot(), before);
    s.tick("I understand that my saves for this game will be cleared");
    s.press("Clear everything");
    assert!(!s.result().1, "{}", s.result().0);
    assert!(!t.w.path(Anchor::Roaming, "Space Farm").exists());
    assert!(t.w.path(Anchor::Install, "config/default.ini").exists());
}

#[test]
fn unticking_everything_leaves_nothing_to_press() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    s.press("Reset settings");
    let line = s.review().lines[0].title.clone();
    s.tick(&line);
    assert!(s.shows("Nothing is ticked") && !s.can_press("Reset settings"));
}

#[test]
fn export_then_import() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    let zip = t.w.app.join("my saves");
    *t.shell.pick.lock().unwrap() = Some(zip.clone());
    s.press("Export saves");
    s.press("Choose where to save it");
    assert!(!s.result().1, "{}", s.result().0);
    assert!(t.shell.suggested.lock().unwrap().starts_with("Space Farm saves 2"));
    let zip = zip.with_extension("zip");
    assert!(zip.is_file());
    let save = t.w.file(Anchor::Roaming, "Space Farm/Slots/one.dat", "level 1");
    *t.shell.pick.lock().unwrap() = Some(zip);
    s.press("Import saves");
    assert!(s.review().intro.contains("2 files you have now will be replaced"));
    s.picture("import");
    s.press("Import saves");
    assert!(s.result().0.contains("imported"), "{}", s.result().0);
    assert_eq!(fs::read_to_string(save).unwrap(), "level 40");
    // Any other file is turned away in plain words.
    *t.shell.pick.lock().unwrap() = Some(t.w.path(Anchor::Install, "config/default.ini"));
    s.press("Import saves");
    assert!(s.result().1 && s.result().0.contains("Export saves"));
    // Closing the file dialog without a choice does nothing.
    *t.shell.pick.lock().unwrap() = None;
    s.press("Import saves");
    assert!(s.app().dialog.is_none());
}

#[test]
fn a_running_game_is_explained() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    t.w.programs.lock().unwrap().push(Program { name: "farm".into(), path: Some(t.w.path(Anchor::Install, "farm.exe")), command: vec![] });
    s.press("Reset settings");
    s.press("Reset settings");
    assert!(s.result().1);
    assert!(s.shows("is still running"));
    s.picture("running");

    // When nobody can tell, it's treated as running.
    t.w.programs.lock().unwrap().clear();
    t.w.blind.store(true, SeqCst);
    let before = t.snapshot();
    s.press("Reset settings");
    s.press("Reset settings");
    assert!(s.result().1);
    assert!(s.shows("couldn't check whether Space Farm is running"));
    assert_eq!(t.snapshot(), before);
}

#[test]
fn the_credits_name_every_license() {
    let t = Test::full();
    let mut s = t.open(Theme::Dark);
    s.press("Credits");
    for text in ["PCGamingWiki", "CC BY-NC-SA 3.0", "Ludusavi Manifest", "MIT", "Close"] {
        assert!(s.can_press(text), "{text}");
    }
    assert!(s.shows("Parts written by others"));
    s.picture("credits");
    s.press("Close");
    assert!(s.app().dialog.is_none());
}

#[test]
fn a_title_shared_by_two_games_is_asked_about_and_remembered() {
    let t = Test::full();
    t.w.file(Anchor::Documents, "Moon Farm/all.dat", "x");
    let mut s = t.open(Theme::Light);
    s.press("Moon Farm");
    s.press("Pick the game");
    s.picture("which-game");
    s.press("Moon Farm (2005)");
    assert!(s.app().dialog.is_none());
    assert_eq!(s.app().current().unwrap().game.name, "Moon Farm");
    assert!(!s.can_press("Reset settings"), "settings and saves are together, so there's no safe reset");
    assert_eq!(Settings::load(&t.w.app).matches["Gog:13"], "Moon Farm (2005)");
}

#[test]
fn the_practice_game_works_with_no_games_and_no_internet() {
    let t = Test::empty();
    t.offline.store(true, SeqCst);
    let mut s = t.open(Theme::Light);
    assert!(s.shows("internet") && s.app().entries.is_empty());
    s.picture("empty");
    s.press("Try a practice game");
    // The practice game sits where this system keeps things, which this made-up Windows only has on Windows.
    if !cfg!(windows) {
        return assert!(s.app().problem.is_some());
    }
    s.press("Reset settings");
    s.press("Reset settings");
    assert!(s.result().0.contains("Try Restore to bring"));
    let folder = t.w.path(Anchor::Local, "Game Manager Practice Game");
    assert_eq!(fs::read_dir(folder.join("Saves")).unwrap().count(), 2);
    assert!(!folder.join("settings.ini").exists());
    s.press("Remove practice game");
    assert!(s.app().entries.is_empty() && !folder.exists());
}

#[test]
fn an_interrupted_step_is_offered_back_at_the_next_start() {
    let t = Test::full();
    let before = t.snapshot();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    s.press("Reset settings");
    s.press("Reset settings");
    drop(s);
    // As if the power went out before the last note was written.
    let mut b = t.w.backups.list().remove(0);
    b.state = State::Changing;
    t.w.backups.save(&b).unwrap();
    let mut s = t.open(Theme::Light);
    assert!(s.review().title.contains("didn't finish"));
    s.picture("interrupted");
    s.press("Put everything back");
    assert!(s.result().0.contains("back as it was"));
    assert_eq!(t.snapshot(), before);
    drop(s);
    assert!(t.open(Theme::Light).app().dialog.is_none());
}

#[test]
fn adding_a_shared_folder_as_a_game_is_refused() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    for bad in [t.w.folders.get(Anchor::Documents).unwrap().to_path_buf(), t.w.root.join("Users")] {
        *t.shell.pick.lock().unwrap() = Some(bad);
        s.press("Add game");
        assert!(s.app().problem.is_some());
        s.press("Close");
        assert!(s.app().problem.is_none());
    }
    assert_eq!(s.app().entries.len(), 4);
    *t.shell.pick.lock().unwrap() = Some(t.w.dir("D/Loose/Old Pinball"));
    s.press("Add game");
    s.press("Cancel"); // It asks which game this is.
    assert_eq!(s.app().current().unwrap().game.name, "Old Pinball");
    assert_eq!(Settings::load(&t.w.app).added.len(), 1);
    // Adding the same one again only shows it.
    s.press("Space Farm");
    s.press("Add game");
    assert_eq!(s.app().current().unwrap().game.name, "Old Pinball");
    assert_eq!(s.app().entries.len(), 5);
}

/// A game that isn't in any store or list: add it, name it, add its folders, clear them and bring them back.
#[test]
fn a_custom_game_with_custom_folders() {
    let t = Test::full();
    let pick = |p: &Path| *t.shell.pick.lock().unwrap() = Some(p.to_path_buf());
    let game = t.w.dir("D/Loose/pinball_v2");
    let data = t.w.dir("D/Loose/pinball data");
    for (f, text) in [("table.ini", "lights=on"), ("saves/best.sav", "9000"), ("Cache/a.bin", "x")] {
        fs::create_dir_all(data.join(f).parent().unwrap()).unwrap();
        fs::write(data.join(f), text).unwrap();
    }
    let before = t.snapshot();
    let mut s = t.open(Theme::Light);
    pick(&game);
    s.press("Add game");
    s.picture("add-game");
    s.press("It isn't in this list");
    assert!(s.shows("add its folders yourself") && !s.can_press("Reset settings"));
    s.press("Rename");
    let Some(Dialog::Name(f)) = &mut s.0.state_mut().dialog else { panic!("no name is asked") };
    f.name = "Old Pinball".into();
    s.press("Save");
    assert_eq!(s.app().current().unwrap().game.name, "Old Pinball");
    s.picture("custom-empty");

    // A wrong pick is explained, and changes nothing.
    for bad in [t.w.root.join("Users"), t.w.folders.get(Anchor::Documents).unwrap().to_path_buf(), t.w.path(Anchor::Install, "config")] {
        pick(&bad);
        s.press("Add folder");
        assert!(s.app().dialog.is_none() && s.result().1 && s.result().0.contains("can't be added"), "{bad:?}");
    }
    s.picture("custom-refused");

    pick(&data);
    s.press("Add folder");
    assert!(s.shows("3 files"));
    s.0.get_by_label("Settings").click();
    s.settle();
    s.picture("custom-folder");
    s.press("Add");
    assert!(s.shows("You said: Settings"));
    s.picture("custom-page");
    s.scroll(-500.0);
    s.picture("custom-places");
    s.scroll(500.0);
    s.press("Reset settings");
    assert_eq!((s.review().lines.len(), s.review().kept.len()), (1, 2));
    s.picture("custom-review");
    s.press("Reset settings");
    assert!(!data.join("table.ini").exists() && data.join("saves/best.sav").exists() && data.join("Cache/a.bin").exists());
    s.press("Clear cache and logs");
    s.press("Clear cache and logs");
    assert!(!data.join("Cache").exists() && data.join("saves/best.sav").exists());
    s.press("Clear saves");
    s.picture("custom-saves");
    assert!(!s.can_press("Clear saves"));
    s.tick("I understand that my saves for this game will be cleared");
    s.press("Clear saves");
    assert!(fs::read_dir(&data).unwrap().next().is_none(), "only the empty folder is left");
    assert_eq!(s.app().current().unwrap().backups.len(), 3);

    // Everything is still known after a restart, and comes back even when the folder is off the page.
    drop(s);
    let mut s = t.open(Theme::Dark);
    s.press("Old Pinball");
    assert!(s.shows("You said: Settings"));
    s.picture("custom-page-dark");
    s.press("Remove");
    assert!(s.result().0.contains("off this page") && !s.shows("You said"));
    for id in s.app().current().unwrap().backups.iter().map(|b| b.id.clone()).collect::<Vec<_>>() {
        s.0.state_mut().press(Press::Restore(id));
        s.settle();
        s.press("Restore");
        assert!(!s.result().1, "{}", s.result().0);
    }
    assert_eq!(t.snapshot(), before);
    s.press("Remove from list");
    s.press("Remove from list");
    assert_eq!(t.snapshot(), before);
    assert!(Settings::load(&t.w.app).added.is_empty());

    // Its backups keep it in the list, and adding the folder again brings back the same page.
    assert_eq!(s.app().entries.iter().filter(|e| e.game.name == "Old Pinball").map(|e| e.installed).collect::<Vec<_>>(), [false]);
    pick(&game);
    s.press("Add game");
    assert_eq!(s.app().entries.iter().filter(|e| e.game.name == "Old Pinball").map(|e| (e.installed, e.backups.len())).collect::<Vec<_>>(), [(true, 3)]);

    // A damaged settings file falls back to the one before.
    drop(s);
    fs::write(t.w.app.join("settings.json"), "{").unwrap();
    assert!(!Settings::load(&t.w.app).places.is_empty());
}

#[test]
fn a_listed_game_shows_every_place_and_takes_a_folder_of_your_own() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    let shown = |s: &Screen, p: PathBuf| s.shows(&p.display().to_string());
    assert!(shown(&s, t.w.path(Anchor::Roaming, "Space Farm")) && shown(&s, t.w.path(Anchor::Install, "config/default.ini")));
    assert!(s.shows("From PCGamingWiki") && !s.shows("Added by you"));
    // Something without a label has a button of its own.
    s.press("Clear unsorted data");
    assert_eq!(s.review().lines.len(), 1);
    s.press("Cancel");
    // The user knows what it is, so it moves to the right button.
    *t.shell.pick.lock().unwrap() = Some(t.w.path(Anchor::Roaming, "Space Farm/data.bin"));
    s.press("Add file");
    s.0.get_by_label("Cache and logs").click();
    s.settle();
    s.press("Add");
    assert!(!s.can_press("Clear unsorted data") && s.can_press("Clear cache and logs"));
    s.press("Change");
    s.0.get_by_label("Saves").click();
    s.settle();
    s.press("Save");
    assert!(!s.can_press("Clear cache and logs"));
    assert_eq!(Settings::load(&t.w.app).places["Steam:100"].len(), 1);
    s.press("Open folder");
    assert!(!t.shell.opened.lock().unwrap().is_empty());
}

#[test]
fn a_system_folder_is_refused_as_a_game() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    for bad in [t.w.dir("Windows/System32"), t.w.dir("Users/Other/Games/Farm"), t.w.root.join("D")] {
        *t.shell.pick.lock().unwrap() = Some(bad.clone());
        s.press("Add game");
        assert!(s.app().problem.is_some(), "{bad:?}");
        s.press("Close");
    }
    assert!(Settings::load(&t.w.app).added.is_empty());
}

#[test]
fn a_deleted_backup_is_gone_and_folders_open() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    s.press("Open save folder");
    assert_eq!(t.shell.opened.lock().unwrap()[0], t.w.path(Anchor::Roaming, "Space Farm"));
    s.press("Reset settings");
    s.press("Reset settings");
    s.press("Delete");
    s.press("Cancel");
    assert_eq!(t.w.backups.list().len(), 1);
    s.press("Delete");
    s.press("Delete backup");
    assert!(t.w.backups.list().is_empty() && s.app().current().unwrap().backups.is_empty());
}

#[test]
fn a_crash_inside_never_leaves_the_window_stuck() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.0.state_mut().press(Press::Select("Steam:100".into()));
    s.settle();
    s.0.state_mut().crash_for_test();
    s.settle();
    assert!(s.app().is_idle() && s.app().problem.as_ref().unwrap().contains("unexpected"));
    s.press("Reset settings");
}

#[test]
fn newcomers_get_a_few_words_once() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    assert!(s.shows("New here?"));
    s.press("Got it");
    assert!(!s.shows("New here?"));
    drop(s);
    assert!(!t.open(Theme::Light).shows("New here?"));
}

#[test]
fn the_keyboard_walks_through_the_list_and_the_app_opens_where_it_was() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    let now = |s: &Screen| s.app().current().unwrap().game.name.clone();
    let key = |s: &mut Screen, k: egui::Key| {
        s.0.key_press(k);
        s.settle();
    };
    assert_eq!(now(&s), "Harbor Lights");
    key(&mut s, egui::Key::ArrowUp);
    assert_eq!(now(&s), "Harbor Lights");
    key(&mut s, egui::Key::ArrowDown);
    key(&mut s, egui::Key::ArrowDown);
    assert_eq!(now(&s), "Space Farm");
    // Also from the search box, and only through what it shows.
    s.0.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    s.0.run_steps(2);
    s.0.event(egui::Event::Text("RAIL-yard".into()));
    s.settle();
    assert!(!s.shows("Harbor Lights"));
    key(&mut s, egui::Key::ArrowDown);
    assert_eq!(now(&s), "Tiny Rail Yard");
    key(&mut s, egui::Key::Escape);
    assert!(s.app().filter.is_empty() && s.shows("Harbor Lights"));
    // A dialog keeps the keys to itself.
    s.press("Options");
    key(&mut s, egui::Key::ArrowUp);
    assert_eq!(now(&s), "Tiny Rail Yard");
    key(&mut s, egui::Key::Escape);
    s.0.state_mut().note_closing(None);
    drop(s);
    assert_eq!(now(&t.open(Theme::Light)), "Tiny Rail Yard");
}

/// Tab puts the keyboard on a game, and from there the arrows and Space stay on the same one.
#[test]
fn the_keyboard_stays_on_the_game_it_picked() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    let row = |s: &Screen, name: &str| s.0.get_by_role_and_label(Role::Button, name).accesskit_node().is_focused();
    s.0.get_by_role_and_label(Role::Button, "Harbor Lights").focus();
    s.settle();
    assert!(row(&s, "Harbor Lights"));
    for name in ["Moon Farm", "Space Farm", "Tiny Rail Yard", "Tiny Rail Yard"] {
        s.0.key_press(egui::Key::ArrowDown);
        s.settle();
        assert_eq!(s.app().current().unwrap().game.name, name);
        assert!(row(&s, name), "the keyboard isn't on {name}");
    }
}

/// The list is put together again while a question is open, and the page changes under it.
#[test]
fn a_yes_is_always_about_the_game_that_was_asked_about() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    s.press("Reset settings");
    s.0.state_mut().selected = Some("Gog:12".into());
    s.press("Reset settings");
    assert!(!t.w.path(Anchor::Roaming, "Space Farm/options.ini").exists());
    assert_eq!(t.w.backups.list()[0].game_key, "Steam:100");

    // The game itself is gone from the list.
    let before = t.snapshot();
    s.press("Space Farm");
    s.press("Clear saves");
    s.tick("I understand that my saves for this game will be cleared");
    s.0.state_mut().entries.retain(|e| e.game.key() != "Steam:100");
    s.0.state_mut().press(Press::Yes);
    s.settle();
    assert!(s.shows("isn't in the list any more"));
    assert_eq!(t.snapshot(), before);
}

/// Someone added a game by hand, and a newer version of the app finds it in its store.
#[test]
fn a_game_added_by_hand_keeps_its_folders_when_its_store_is_known_later() {
    let mut t = Test::full();
    let (game, data) = (t.w.dir("D/itch/farm"), t.w.dir("D/farm data"));
    fs::write(data.join("a.ini"), "x").unwrap();
    let mut s = t.open(Theme::Light);
    *t.shell.pick.lock().unwrap() = Some(game.clone());
    s.press("Add game");
    s.press("It isn't in this list");
    *t.shell.pick.lock().unwrap() = Some(data);
    s.press("Add folder");
    s.press("Add");
    drop(s);
    t.games.push(Game::new(Store::Itch, "77", "Farm", Some(game)));
    let mut s = t.open(Theme::Light);
    assert_eq!(s.app().entries.len(), 5);
    s.press("farm");
    assert!(s.shows("You said: not sure"));
}

#[test]
fn the_list_can_show_one_store_or_only_games_with_backups() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.0.get_by_role_and_label(Role::ComboBox, "Which games to show").click();
    s.settle();
    s.picture("show");
    s.0.get_by_label("Steam (1)").click();
    s.settle();
    assert!(s.shows("Space Farm") && !s.shows("Moon Farm"));
    s.press("Space Farm");
    s.press("Reset settings");
    s.press("Reset settings");
    s.0.state_mut().show = Show::WithBackups;
    s.settle();
    assert!(s.shows("Steam · 1 backup") && !s.shows("Moon Farm"));
    // When the last backup goes, the list shows everything again.
    s.press("Delete");
    s.press("Delete backup");
    assert!(s.shows("Moon Farm"));
}

#[test]
fn the_options_are_kept() {
    let t = Test::full();
    let mut s = t.open(Theme::Light);
    s.press("Options");
    s.picture("options");
    s.0.get_by_label("Dark").click();
    s.settle();
    s.press("Larger");
    s.press("Larger");
    s.press("Close");
    assert!(s.0.ctx.global_style().visuals.dark_mode);
    s.picture("larger");
    // Everything stays in reach with the largest text in the smallest window.
    s.0.state_mut().press(Press::Zoom(1.6));
    s.settle();
    s.0.set_size(egui::vec2(820.0 / 1.6, 560.0 / 1.6));
    s.0.state_mut().press(Press::Select("Steam:100".into()));
    s.settle();
    s.0.state_mut().press(Press::Options);
    s.settle();
    s.picture("small-options");
    s.press("Close");
    s.0.state_mut().press(Press::Clear(Reason::ClearEverything));
    s.settle();
    s.picture("small-review");
    s.press("Cancel");
    s.picture("small");
    s.0.state_mut().press(Press::Zoom(1.2));
    s.settle();
    let kept = Settings::load(&t.w.app);
    assert_eq!((kept.colours, kept.zoom), (Some(Colours::Dark), Some(1.2)));
    drop(s);
    let s = t.open(Theme::Light);
    assert!((s.0.ctx.zoom_factor() - 1.2).abs() < 0.001);
}

/// The app forgot the folder, and the backup still knows it.
#[test]
fn a_backup_of_an_added_folder_outlives_damaged_settings() {
    let t = Test::full();
    let data = t.w.dir("D/Loose/farm data");
    fs::write(data.join("table.ini"), "lights=on").unwrap();
    let before = t.snapshot();
    let mut s = t.open(Theme::Light);
    s.press("Space Farm");
    *t.shell.pick.lock().unwrap() = Some(data.clone());
    s.press("Add folder");
    s.0.get_by_label("Settings").click();
    s.settle();
    s.press("Add");
    s.press("Reset settings");
    s.press("Reset settings");
    assert!(!data.join("table.ini").exists());
    drop(s);
    for name in ["settings.json", "settings.json.old"] {
        fs::write(t.w.app.join(name), "{").unwrap();
    }
    let mut s = t.open(Theme::Light);
    assert!(s.shows("settings were damaged"));
    assert_eq!(fs::read_to_string(t.w.app.join("settings-damaged.json")).unwrap(), "{");
    s.press("Space Farm");
    s.press("Restore");
    assert!(s.review().warnings.iter().any(|w| w.contains("farm data") && w.contains("added by hand")), "{:?}", s.review().warnings);
    s.press("Restore");
    assert!(!s.result().1, "{}", s.result().0);
    assert_eq!(t.snapshot(), before);
}

#[test]
fn many_games_and_long_names_still_fit() {
    let mut t = Test::full();
    for i in 0..500 {
        t.games.push(Game::new(Store::Epic, i.to_string(), format!("A game with a very long name that never seems to end, part {i}"), None));
    }
    let mut s = t.open(Theme::Light);
    s.0.state_mut().filter = "part 49".into();
    s.settle();
    s.picture("many");
    assert!(s.shows("part 499") && !s.shows("Harbor Lights"));
}
