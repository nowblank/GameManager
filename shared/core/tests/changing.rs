//! Every change can be undone, and a step that fails leaves everything as it was.

use gm_core::backup::{Reason, SavedFile, State};
use gm_core::catalog::GameData;
use gm_core::folders::{Anchor, DataPath};
use gm_core::registry::{RegKind, Registry};
use gm_core::running::{Program, RunningPrograms};
use gm_core::scan::Group;
use gm_testing::{World, data, l, link};
use std::fs;
use std::sync::atomic::Ordering::SeqCst;

const KEY: &str = "HKEY_CURRENT_USER/Software/Maker/Farm";

fn fill(w: &World) -> GameData {
    w.file(Anchor::Roaming, "Space Farm/options.ini", "volume=1");
    w.file(Anchor::Roaming, "Space Farm/keys/keys.ini", "jump=space");
    w.file(Anchor::Roaming, "Space Farm/Slots/one.dat", "level 40");
    fs::write(w.root.join("homework.txt"), "keep me").unwrap();
    let mut d = data(&[l("<winAppData>/Space Farm", "settings"), l("<winAppData>/Space Farm/Slots", "save")]);
    if w.game.folders.is_none() {
        w.registry.set(KEY, "volume", "7");
        d.registry = vec![l(KEY, "settings")];
    }
    d
}

fn farm() -> (World, GameData) {
    let w = World::windows();
    let d = fill(&w);
    (w, d)
}

#[test]
fn reset_clears_settings_keeps_saves_and_can_be_undone() {
    for (w, folder_of_game) in [(World::windows(), "windows"), (World::linux().with_proton(), "proton")] {
        let d = fill(&w);
        let before = w.snapshot();
        let b = w.reset(&d).unwrap();
        assert_eq!(b.files.len(), 2, "{folder_of_game}");
        assert!(!b.includes_saves);
        assert!(!w.path(Anchor::Roaming, "Space Farm/options.ini").exists());
        assert!(!w.path(Anchor::Roaming, "Space Farm/keys").exists());
        assert_eq!(fs::read_to_string(w.path(Anchor::Roaming, "Space Farm/Slots/one.dat")).unwrap(), "level 40");
        assert_eq!(w.registry.value(KEY, "volume"), None);

        // The game made new files since.
        w.file(Anchor::Roaming, "Space Farm/options.ini", "volume=default");
        let stored = w.backups.list();
        assert_eq!(stored, [b]);
        w.restore(&stored[0], &d).unwrap();
        assert_eq!(w.snapshot(), before);
        // And the restore can be undone as well.
        let undo = w.backups.list().into_iter().find(|b| b.reason == Reason::BeforeRestore).unwrap();
        w.restore(&undo, &d).unwrap();
        assert_eq!(fs::read_to_string(w.path(Anchor::Roaming, "Space Farm/options.ini")).unwrap(), "volume=default");
    }
}

#[test]
fn registry_values_come_back() {
    let (w, d) = farm();
    let b = w.reset(&d).unwrap();
    assert_eq!(w.registry.read(KEY).unwrap(), None);
    w.registry.set(KEY, "new", "1");
    w.restore(&b, &d).unwrap();
    assert_eq!(w.registry.value(KEY, "volume").as_deref(), Some("7"));
}

#[test]
fn clear_everything_takes_saves_too_and_can_be_undone() {
    let (w, d) = farm();
    let before = w.snapshot();
    let b = w.clear_all(&d).unwrap();
    assert!(b.includes_saves);
    assert!(!w.path(Anchor::Roaming, "Space Farm").exists());
    assert!(w.path(Anchor::Roaming, "").exists());
    assert!(w.root.join("homework.txt").exists());
    w.restore(&b, &d).unwrap();
    assert_eq!(w.snapshot(), before);
}

#[test]
fn times_come_back_too() {
    let (w, d) = farm();
    let ini = w.path(Anchor::Roaming, "Space Farm/options.ini");
    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(1_600_000_000_123);
    gm_core::file_ops::set_modified(&ini, long_ago).unwrap();
    let b = w.reset(&d).unwrap();
    w.restore(&w.backups.list()[0], &d).unwrap();
    assert_eq!(fs::metadata(&ini).unwrap().modified().unwrap(), long_ago);
    assert_eq!(b.state, State::Done);
}

#[test]
fn reset_refuses_to_take_a_save() {
    let (w, d) = farm();
    let before = w.snapshot();
    let scan = w.scan(&d);
    assert!(w.clear(&d, &scan, &scan.groups, Reason::ResetSettings).unwrap_err().nothing_changed);
    assert_eq!(w.snapshot(), before);
}

#[test]
fn a_failure_partway_puts_everything_back() {
    for (at, denied) in [(1, false), (2, false), (3, false), (2, true)] {
        let (w, d) = farm();
        let before = w.snapshot();
        w.ops.fail_delete.store(at, SeqCst);
        w.ops.denied.store(denied, SeqCst);
        let e = w.clear_all(&d).unwrap_err();
        assert!(e.nothing_changed, "{e}");
        assert_eq!(w.snapshot(), before);
        assert_eq!(w.registry.value(KEY, "volume").as_deref(), Some("7"));
        assert!(w.backups.list().is_empty());
    }
}

#[test]
fn a_registry_failure_puts_files_back() {
    let (w, d) = farm();
    let before = w.snapshot();
    w.registry.refuse_delete.store(true, SeqCst);
    assert!(w.reset(&d).unwrap_err().nothing_changed);
    assert_eq!(w.snapshot(), before);
    assert_eq!(w.registry.value(KEY, "volume").as_deref(), Some("7"));
}

#[test]
fn when_putting_back_fails_too_the_backup_stays_and_the_user_is_told() {
    let (w, d) = farm();
    let before = w.snapshot();
    w.ops.fail_delete.store(2, SeqCst);
    w.ops.fail_move.store(1, SeqCst);
    let e = w.reset(&d).unwrap_err();
    assert!(!e.nothing_changed);
    assert!(e.text.contains("press Restore"), "{e}");
    let left = w.with_changer(|c| c.find_interrupted());
    assert_eq!(left.len(), 1);
    w.restore(&left[0], &d).unwrap();
    assert_eq!(w.snapshot(), before);
    assert!(w.with_changer(|c| c.find_interrupted()).is_empty());
}

#[test]
fn a_failed_backup_changes_nothing() {
    let (w, d) = farm();
    let before = w.snapshot();
    w.ops.fail_copy.store(2, SeqCst);
    assert!(w.clear_all(&d).unwrap_err().nothing_changed);
    assert_eq!(w.snapshot(), before);
    assert!(w.backups.list().is_empty());
    assert!(fs::read_dir(&w.backups.folder).unwrap().next().is_none());
}

#[test]
fn no_space_changes_nothing() {
    let (w, d) = farm();
    let before = w.snapshot();
    w.ops.free.store(1000, SeqCst);
    assert!(w.clear_all(&d).unwrap_err().text.contains("free space"));
    assert_eq!(w.snapshot(), before);
}

/// Another program holds the file open. On Linux and Mac a program can't see its own open files as "another
/// program's", so a real second one is started.
#[test]
fn a_file_another_program_has_open_stops_it() {
    let (w, d) = farm();
    let before = w.snapshot();
    let ini = w.path(Anchor::Roaming, "Space Farm/options.ini");
    #[cfg(windows)]
    let holder = fs::File::open(&ini).unwrap();
    #[cfg(unix)]
    let mut holder = {
        let mut c = std::process::Command::new("sleep");
        let child = c.arg("60").stdin(fs::File::open(&ini).unwrap()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        child
    };
    let e = w.reset(&d);
    #[cfg(unix)]
    {
        holder.kill().unwrap();
        holder.wait().unwrap();
    }
    #[cfg(windows)]
    drop(holder);
    assert!(e.unwrap_err().text.contains("options.ini"));
    assert_eq!(w.snapshot(), before);
    w.reset(&d).unwrap();
}

#[test]
fn a_file_that_changes_during_the_work_stops_it_and_keeps_the_new_one() {
    let (w, d) = farm();
    let last = w.scan(&d).groups.iter().flat_map(|g| &g.files).last().unwrap().full.clone();
    let late = last.clone();
    *w.ops.before_delete.lock().unwrap() = Some(Box::new(move || fs::write(late, "written by the game just now").unwrap()));
    assert!(w.clear_all(&d).unwrap_err().nothing_changed);
    assert_eq!(fs::read_to_string(last).unwrap(), "written by the game just now");
}

#[test]
fn a_running_game_stops_it() {
    let (w, d) = farm();
    let before = w.snapshot();
    let set = |p: Program| *w.programs.lock().unwrap() = vec![p];
    let program = |name: &str, path: Option<std::path::PathBuf>, command: &[&str]| Program {
        name: name.into(),
        path,
        command: command.iter().map(|s| (*s).to_owned()).collect(),
    };
    set(program("farm.exe", Some(w.path(Anchor::Install, "bin/farm.exe")), &[]));
    assert!(w.reset(&d).unwrap_err().text.contains("running"));
    assert_eq!(w.snapshot(), before);
    w.file(Anchor::Install, "bin/Farm.exe", "x");
    for name in ["farm", "farm.exe"] {
        set(program(name, None, &[])); // Its path is hidden, but the name is one of the game's.
        assert!(w.reset(&d).unwrap_err().text.contains("running"));
    }
    if !cfg!(windows) {
        // In Proton the program is Wine, and the game is in the command.
        set(program("wine64", Some("/usr/bin/wine64".into()), &["wine64", "Z:\\games\\Space Farm\\bin\\farm.exe", "-windowed"]));
        assert!(w.reset(&d).unwrap_err().text.contains("running"));
    }
    // The game's folder is a link to another drive, and the system names the real place.
    let mut game = w.game.clone();
    let linked = w.root.join("Linked Farm");
    link(&linked, w.game.install.as_ref().unwrap());
    game.install = Some(linked);
    set(program("farm.exe", Some(w.path(Anchor::Install, "bin/farm.exe")), &[]));
    assert!(w.running().find(&game).unwrap().is_some());
    fs::remove_dir(game.install.as_ref().unwrap()).or_else(|_| fs::remove_file(game.install.as_ref().unwrap())).unwrap();
    set(program("notepad", None, &[]));
    w.programs.lock().unwrap().push(program("other", Some(w.steam.join("steamapps").join("common").join("Space Farm 2").join("farm.exe")), &[]));
    w.reset(&d).unwrap();
}

#[test]
fn not_knowing_whether_the_game_runs_stops_every_change() {
    let (w, d) = farm();
    let scan = w.scan(&d);
    let all: Vec<Group> = scan.groups.clone();
    let backup = w.reset(&d).unwrap();
    let before = w.snapshot();
    w.blind.store(true, SeqCst);
    let couldnt = |text: String| assert!(text.contains("couldn't check whether Space Farm is running"), "{text}");
    couldnt(w.reset(&d).unwrap_err().text);
    couldnt(w.clear(&d, &scan, &all, Reason::ClearEverything).unwrap_err().text);
    couldnt(w.restore(&backup, &d).unwrap_err().text);
    assert_eq!(w.snapshot(), before);

    // A game folder that can't be read, and a program that hides where it is.
    w.blind.store(false, SeqCst);
    let mut game = w.game.clone();
    game.install = Some(w.file(Anchor::Roaming, "not a folder", "x"));
    w.programs.lock().unwrap().push(Program { name: "hidden".into(), ..Program::default() });
    assert!(w.running().find(&game).is_err());
}

#[test]
fn a_folder_swapped_for_a_link_after_the_scan_is_refused() {
    let (w, d) = farm();
    let family = w.file(Anchor::Documents, "Family/options.ini", "photo");
    let scan = w.scan(&d);
    let dir = w.path(Anchor::Roaming, "Space Farm");
    fs::rename(&dir, dir.with_extension("old")).unwrap();
    link(&dir, family.parent().unwrap());
    let chosen: Vec<Group> = scan.settings().cloned().collect();
    assert!(w.clear(&d, &scan, &chosen, Reason::ResetSettings).unwrap_err().text.contains("link"));
    assert_eq!(fs::read_to_string(family).unwrap(), "photo");
}

#[test]
fn read_only_files_work_both_ways() {
    let (w, d) = farm();
    let ini = w.path(Anchor::Roaming, "Space Farm/options.ini");
    let mut p = fs::metadata(&ini).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(&ini, p.clone()).unwrap();
    let b = w.reset(&d).unwrap();
    assert!(!ini.exists());
    for _ in 0..2 {
        w.restore(&b, &d).unwrap();
        assert_eq!(fs::metadata(&ini).unwrap().permissions(), p);
    }
    w.backups.delete(&b.id).unwrap();
}

#[test]
fn a_damaged_backup_is_not_restored() {
    let (w, d) = farm();
    let b = w.reset(&d).unwrap();
    let after = w.snapshot();
    let stored = w.backups.stored_file(&b.id, &b.files[0].path);
    fs::write(&stored, "?".repeat(b.files[0].size as usize)).unwrap();
    assert!(w.restore(&b, &d).unwrap_err().text.contains("damaged"));
    fs::remove_file(stored).unwrap();
    assert!(w.restore(&b, &d).unwrap_err().text.contains("damaged"));
    assert_eq!(w.snapshot(), after);
}

#[test]
fn a_failed_restore_puts_the_newer_files_back() {
    for at in [1, 2] {
        let (w, d) = farm();
        let b = w.reset(&d).unwrap();
        w.file(Anchor::Roaming, "Space Farm/options.ini", "new");
        let before = w.snapshot();
        w.ops.start_counting();
        w.ops.fail_move.store(at, SeqCst);
        assert!(w.restore(&b, &d).unwrap_err().nothing_changed);
        assert_eq!(w.snapshot(), before);
        assert_eq!(w.backups.list().len(), 1);
    }
}

#[test]
fn a_backup_edited_to_point_elsewhere_is_refused() {
    let (w, d) = farm();
    let b = w.reset(&d).unwrap();
    for bad in [
        DataPath::new(Anchor::Roaming, "../../evil.txt"),
        DataPath::new(Anchor::Roaming, "Microsoft/Windows/Start Menu/Programs/Startup/evil.ini"),
        DataPath::new(Anchor::Documents, "/evil"),
        DataPath::new(Anchor::Documents, "a//evil"),
        DataPath::new(Anchor::UserHome, ".bashrc"),
    ] {
        let mut b = b.clone();
        b.files = vec![SavedFile { path: bad.clone(), ..b.files[0].clone() }];
        let stored = w.backups.stored_file(&b.id, &bad);
        if bad.relative != "/evil" {
            fs::create_dir_all(stored.parent().unwrap()).unwrap();
            let good = w.backups.list()[0].files[0].path.clone();
            fs::copy(w.backups.stored_file(&b.id, &good), stored).unwrap();
        }
        let before = w.snapshot();
        assert!(w.restore(&b, &d).unwrap_err().nothing_changed, "{bad:?}");
        assert_eq!(w.snapshot(), before);
    }
}

#[test]
fn deleting_a_backup_only_takes_a_backup() {
    let w = World::windows();
    w.dir("Users/Tester/AppData/Local/GameManager/Backups/not-a-backup");
    for id in ["..", "../..", "", "a/b", "not-a-backup"] {
        assert!(w.backups.delete(id).is_err(), "{id}");
    }
    assert!(w.app.is_dir());
}

#[test]
fn half_made_copies_are_cleaned_up_at_the_next_start() {
    let (w, d) = farm();
    let mut b = w.reset(&d).unwrap();
    b.state = State::Copying;
    w.backups.save(&b).unwrap();
    assert!(w.with_changer(|c| c.find_interrupted()).is_empty());
    assert!(w.backups.list().is_empty());
}

#[test]
fn looking_for_half_made_copies_waits_for_a_change_that_is_going_on() {
    let (w, d) = farm();
    let mut b = w.reset(&d).unwrap();
    b.state = State::Copying;
    w.backups.save(&b).unwrap();
    std::thread::scope(|s| {
        let busy = w.backups.one_at_a_time();
        let look = s.spawn(|| w.with_changer(|c| c.find_interrupted()).len());
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(!look.is_finished() && w.backups.list().len() == 1, "the copy was thrown away while it was being made");
        b.state = State::Done;
        w.backups.save(&b).unwrap();
        drop(busy);
        assert_eq!(look.join().unwrap(), 0);
    });
    assert_eq!(w.backups.list(), [b]);
}

#[test]
fn a_backup_that_was_only_partly_deleted_is_finished_off_and_nothing_else() {
    let (w, d) = farm();
    let (old, kept) = (w.reset(&d).unwrap(), w.clear_all(&d).unwrap());
    fs::rename(w.backups.folder_of(&old.id), w.backups.folder.join(format!(".deleting-{}", old.id))).unwrap();
    assert_eq!(w.backups.list(), std::slice::from_ref(&kept));
    w.with_changer(|c| c.find_interrupted());
    let left: Vec<_> = fs::read_dir(&w.backups.folder).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    assert_eq!(left, [kept.id]);
}

/// A file inside is open in another program, so Windows won't let the folder go.
#[cfg(windows)]
#[test]
fn a_backup_that_is_in_use_stays_whole_when_it_cannot_be_deleted() {
    let (w, d) = farm();
    let b = w.reset(&d).unwrap();
    let open = fs::File::open(w.backups.stored_file(&b.id, &b.files[0].path)).unwrap();
    assert!(w.backups.delete(&b.id).is_err());
    drop(open);
    w.restore(&b, &d).unwrap();
    w.backups.delete(&b.id).unwrap();
}

#[test]
fn a_backup_works_after_the_proton_game_is_gone_from_the_list() {
    let w = World::linux().with_proton();
    let d = fill(&w);
    let before = w.snapshot();
    let b = w.reset(&d).unwrap();
    assert_eq!(b.places.get(&Anchor::Roaming), Some(&w.path(Anchor::Roaming, "")));
    w.restore(&b, &d).unwrap();
    assert_eq!(w.snapshot(), before);
}

#[cfg(unix)]
#[test]
fn the_right_to_run_a_file_comes_back() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::linux();
    let f = w.file(Anchor::UserData, "SpaceFarm/run.cfg", "x");
    fs::set_permissions(&f, fs::Permissions::from_mode(0o750)).unwrap();
    let d = data(&[l("<xdgData>/SpaceFarm", "settings:linux")]);
    let b = w.reset(&d).unwrap();
    assert!(!f.exists());
    w.restore(&w.backups.list()[0], &d).unwrap();
    assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o750);
    assert_eq!(b.files.len(), 1);
}

/// A backup folder and an export made by the first version of the app, which was written in C#.
#[test]
fn backups_and_exports_of_the_first_version_still_work() {
    let old = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("first-version");
    let w = World::windows();
    let id = "2026-12-25_15-00-00_Space-Farm_ClearEverything_ab12";
    copy_all(&old.join(id), &w.backups.folder_of(id));
    let b = w.backups.list().remove(0);
    assert_eq!((b.files.len(), b.registry.len(), b.reason, b.state), (3, 1, Reason::ClearEverything, State::Done));
    assert_eq!(b.registry[0].key.values[0].kind, RegKind::String);
    let mut d = fill(&World::windows());
    d.name = b.data_name.clone();
    w.restore(&b, &d).unwrap();
    assert_eq!(fs::read_to_string(w.path(Anchor::Roaming, "Space Farm/Slots/one.dat")).unwrap(), "level 40");
    assert_eq!(fs::read_to_string(w.path(Anchor::Roaming, "Space Farm/keys/keys.ini")).unwrap(), "jump=space");
    assert_eq!(w.registry.value(KEY, "volume").as_deref(), Some("7"));

    let w = World::windows();
    let pack = gm_core::save_pack::SavePack { registry: &w.registry, ops: &w.ops, staging: w.app.join("Temp") };
    let p = pack.open(&old.join("Space Farm saves.zip"), &w.game, &d, &w.scanner(&[&d])).unwrap();
    assert_eq!(p.files.iter().map(|f| f.path.relative.as_str()).collect::<Vec<_>>(), ["Space Farm/Slots/one.dat"]);
}

fn copy_all(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        if e.file_type().unwrap().is_dir() {
            copy_all(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}
