//! Saves can move between computers, and a hostile file can't reach anything else.

use gm_core::backup::{Backup, Reason, SavedFile, SavedKey};
use gm_core::catalog::GameData;
use gm_core::changer::Trouble;
use gm_core::file_ops::{Marks, copy_hashed};
use gm_core::folders::{Anchor, DataPath};
use gm_core::registry::{RegKey, RegKind, RegValue, Registry};
use gm_core::save_pack::{PackInfo, Preview, SavePack, export_target};
use gm_core::scan::Group;
use gm_testing::{World, data, l, link};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const KEY: &str = "HKEY_CURRENT_USER/Software/Maker/Farm";
const INFO: &str = "game-manager-saves.json";
const ME: &str = "76561190000000001";

fn farm() -> GameData {
    GameData {
        registry: vec![l(KEY, "save"), l("HKEY_CURRENT_USER/Software/Maker/Setup", "settings")],
        ..data(&[
            l("<winAppData>/Space Farm/<storeUserId>", "save"),
            l("<winAppData>/Space Farm/options.ini", "settings"),
            l("<base>/bin", "settings"),
            l("<winDocuments>/Farm Saves/*.dat", "save"),
        ])
    }
}

fn pack(w: &World) -> SavePack<'_> {
    SavePack { registry: &w.registry, ops: &w.ops, staging: w.app.join("Temp") }
}

fn open(w: &World, zip: &Path) -> Result<Preview, Trouble> {
    let d = farm();
    pack(w).open(zip, &w.game, &d, &w.scanner(&[&d]))
}

fn import(w: &World, p: &Preview) -> Result<Backup, Trouble> {
    let d = farm();
    let guard = w.scanner(&[&d]).guard(&w.game);
    w.with_changer(|c| c.write(&w.game, &d.name, &p.files, &p.registry, &guard, Reason::BeforeImport))
}

fn exported(w: &World) -> PathBuf {
    w.file(Anchor::Roaming, &format!("Space Farm/{ME}/one.dat"), "level 40");
    w.file(Anchor::Roaming, "Space Farm/options.ini", "volume=1");
    w.file(Anchor::Documents, "Farm Saves/two.dat", "level 2");
    w.registry.set(KEY, "progress", "9");
    let zip = w.app.join("out.zip");
    let d = farm();
    let scan = w.scan(&d);
    let saves: Vec<Group> = scan.saves().cloned().collect();
    assert_eq!(pack(w).export(&w.game, &scan, &saves, &w.scanner(&[&d]).guard(&w.game), &zip).unwrap(), 3);
    zip
}

fn info_of(zip: &Path) -> String {
    let mut s = String::new();
    ZipArchive::new(File::open(zip).unwrap()).unwrap().by_name(INFO).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn crafted(w: &World, game: &str, keys: Vec<SavedKey>, files: &[(DataPath, &str)]) -> PathBuf {
    let path = w.app.join(format!("{}.zip", files.len() + keys.len()));
    let mut z = ZipWriter::new(File::create(&path).unwrap());
    let mut list = vec![];
    for (p, text) in files {
        z.start_file(format!("files/{:?}/{}", p.anchor, p.relative), SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
        let (sha256, size) = copy_hashed(&mut text.as_bytes(), &mut std::io::sink(), 1000).unwrap();
        list.push(SavedFile { path: p.clone(), size, sha256, modified_utc: chrono::Utc::now(), attributes: Marks::default() });
    }
    let info = PackInfo { version: 1, game: game.into(), store: "Steam".into(), created: chrono::Utc::now(), files: list, registry: keys };
    z.start_file(INFO, SimpleFileOptions::default()).unwrap();
    z.write_all(&serde_json::to_vec(&info).unwrap()).unwrap();
    z.finish().unwrap();
    path
}

fn good() -> (DataPath, &'static str) {
    (DataPath::new(Anchor::Documents, "Farm Saves/good.dat"), "good")
}

#[test]
fn saves_move_to_another_computer_and_account_and_the_old_ones_can_come_back() {
    let (a, b) = (World::windows(), World::windows());
    let zip = exported(&a);
    assert!(!info_of(&zip).contains(&a.root.to_string_lossy().into_owned()), "an export must not tell where it came from");
    let old = b.file(Anchor::Roaming, "Space Farm/76561190000000002/one.dat", "level 3");
    let p = open(&b, &zip).unwrap();
    assert!(p.moved_account);
    assert_eq!(p.replaces.iter().collect::<Vec<_>>(), [&old]);
    assert_eq!(p.left_out, []);
    let before = b.snapshot();
    let made = import(&b, &p).unwrap();
    assert_eq!(fs::read_to_string(&old).unwrap(), "level 40");
    assert_eq!(fs::read_to_string(b.path(Anchor::Documents, "Farm Saves/two.dat")).unwrap(), "level 2");
    assert_eq!(b.registry.value(KEY, "progress").as_deref(), Some("9"));
    assert!(!b.path(Anchor::Roaming, "Space Farm/options.ini").exists());
    b.restore(&made, &farm()).unwrap();
    assert_eq!(fs::read_to_string(&old).unwrap(), "level 3");
    assert_eq!(b.snapshot().len(), before.len() + 1);
    let staging = p.staging().to_path_buf();
    drop(p);
    assert!(!staging.exists());
}

#[test]
fn saves_from_windows_work_in_proton_whatever_the_capitals() {
    let (a, b) = (World::windows(), World::linux().with_proton());
    let zip = exported(&a);
    let old = b.file(Anchor::Documents, "farm saves/TWO.dat", "level 1");
    let p = open(&b, &zip).unwrap();
    // The registry inside Proton is left alone, and the preview says so.
    assert_eq!(p.registry, []);
    assert_eq!(p.left_out.len(), 1);
    import(&b, &p).unwrap();
    assert_eq!(fs::read_to_string(old).unwrap(), "level 2");
    assert_eq!(fs::read_to_string(b.path(Anchor::Roaming, &format!("Space Farm/{ME}/one.dat"))).unwrap(), "level 40");
    if !gm_core::names::HOST_FOLDS {
        assert!(!b.path(Anchor::Documents, "Farm Saves").exists(), "a second folder with other capitals");
    }
}

#[test]
fn with_several_accounts_it_does_not_guess() {
    let (a, b) = (World::windows(), World::windows());
    let zip = exported(&a);
    b.file(Anchor::Roaming, "Space Farm/76561190000000002/one.dat", "x");
    b.file(Anchor::Roaming, "Space Farm/76561190000000003/one.dat", "x");
    let p = open(&b, &zip).unwrap();
    assert!(!p.moved_account);
    assert!(p.files.iter().any(|f| f.path.relative.contains(ME)));
}

#[test]
fn an_import_stops_when_nobody_knows_whether_the_game_runs() {
    let (a, b) = (World::windows(), World::windows());
    let zip = exported(&a);
    let p = open(&b, &zip).unwrap();
    let before = b.snapshot();
    b.blind.store(true, SeqCst);
    let e = import(&b, &p).unwrap_err();
    assert!(e.nothing_changed && e.text.contains("couldn't check"), "{}", e.text);
    assert_eq!(b.snapshot(), before);
}

#[test]
fn a_failed_import_leaves_the_old_saves() {
    for at in [1, 2] {
        let (a, b) = (World::windows(), World::windows());
        let zip = exported(&a);
        b.file(Anchor::Roaming, &format!("Space Farm/{ME}/one.dat"), "mine");
        b.registry.set(KEY, "progress", "1");
        b.registry.set(KEY, "extra", "1");
        let p = open(&b, &zip).unwrap();
        let before = b.snapshot();
        b.ops.fail_move.store(at, SeqCst);
        assert!(import(&b, &p).unwrap_err().nothing_changed);
        assert_eq!(b.snapshot(), before);
        assert_eq!(b.registry.value(KEY, "progress").as_deref(), Some("1"));
        assert_eq!(b.registry.value(KEY, "extra").as_deref(), Some("1"));
        assert!(b.backups.list().is_empty());
    }
}

#[test]
fn a_save_the_game_writes_during_the_import_is_not_replaced() {
    let (a, b) = (World::windows(), World::windows());
    let p = open(&b, &exported(&a)).unwrap();
    let mine = b.path(Anchor::Documents, "Farm Saves/two.dat");
    let late = mine.clone();
    *b.ops.before_copy.lock().unwrap() = Some(Box::new(move || {
        fs::create_dir_all(late.parent().unwrap()).unwrap();
        fs::write(late, "just now").unwrap();
    }));
    assert!(import(&b, &p).unwrap_err().nothing_changed);
    assert_eq!(fs::read_to_string(&mine).unwrap(), "just now");
    assert_eq!(b.snapshot().len(), 1);
}

#[test]
fn files_that_try_to_go_elsewhere_are_left_out() {
    use Anchor::*;
    for (anchor, below) in [
        (Roaming, "../../../evil.dat"), (Roaming, "Space Farm/76561190000000001/../../../../evil.dat"), (Documents, "Farm Saves/..\\..\\evil.dat"),
        (Documents, "/evil.dat"), (Documents, "C:/evil.dat"), (Documents, "Farm Saves/a.dat:hidden.dat"), (Documents, "Farm Saves/CON.dat"),
        (Documents, "Farm Saves/evil.dat."), (Documents, "Farm Saves//evil.dat"), (Documents, "Other Game/evil.dat"),
        (Roaming, "Microsoft/Windows/Start Menu/Programs/Startup/evil.dat"), (Roaming, "Space Farm/76561190000000001/evil.exe"),
        (Roaming, "Space Farm/76561190000000001/evil.LNK"), (Roaming, "Space Farm/76561190000000001/evil.so.1"),
        (Roaming, "Space Farm/76561190000000001/evil.app/x"), (Install, "bin/evil.dat"), (UserHome, ".bashrc"), (UserConfig, "autostart/evil.dat"),
    ] {
        for w in [World::windows(), World::linux().with_proton()] {
            let zip = crafted(&w, "Space Farm", vec![], &[(DataPath::new(anchor, below), "bad"), good()]);
            let before = w.snapshot();
            let p = open(&w, &zip).unwrap();
            assert_eq!(p.left_out.len(), 1, "{below}");
            assert_eq!(w.snapshot(), before);
            import(&w, &p).unwrap();
            let mut after = w.snapshot();
            after.retain(|k, _| !before.contains_key(k));
            assert_eq!(after.into_values().collect::<Vec<_>>(), ["good"], "{below}");
        }
    }
}

#[test]
fn import_does_not_write_through_a_link() {
    let w = World::windows();
    let family = w.file(Anchor::Documents, "Family/good.dat", "photo");
    link(&w.path(Anchor::Documents, "Farm Saves"), family.parent().unwrap());
    let zip = crafted(&w, "Space Farm", vec![], &[good()]);
    assert!(open(&w, &zip).unwrap_err().text.contains("link"));
    assert_eq!(fs::read_to_string(family).unwrap(), "photo");
}

#[test]
fn registry_keys_elsewhere_are_left_out() {
    let evil = |path: &str, name: &str| SavedKey {
        path: path.into(),
        key: RegKey {
            name: "k".into(),
            values: vec![RegValue { name: "a".into(), kind: RegKind::String, data: "evil".into() }],
            keys: vec![RegKey { name: name.into(), ..RegKey::default() }],
        },
    };
    let w = World::windows();
    for k in [
        evil("HKEY_CURRENT_USER/Software/Microsoft/Windows/CurrentVersion/Run", "x"),
        evil("HKEY_CURRENT_USER/Software/Maker/Farm/../../Microsoft", "x"),
        evil("HKEY_CURRENT_USER/Software/Maker/Setup", "x"),
        evil("HKEY_CURRENT_USER/Software/Maker", "x"),
        evil(KEY, "..\\..\\Microsoft"),
    ] {
        let p = open(&w, &crafted(&w, "Space Farm", vec![k.clone()], &[good()])).unwrap();
        assert_eq!((p.registry.len(), p.left_out.len()), (0, 1), "{}", k.path);
    }
    assert_eq!(open(&w, &crafted(&w, "Space Farm", vec![evil(KEY, "x")], &[good()])).unwrap().registry.len(), 1);
}

#[test]
fn nonsense_and_other_files_are_refused_in_plain_words() {
    let w = World::windows();
    let path = w.app.join("x.zip");
    for json in [
        "{}", "null", "[]", r#"{"Version":1,"Game":"Space Farm","Files":[null],"Registry":[]}"#,
        r#"{"Version":1,"Game":"Space Farm","Files":[{"Path":{"Anchor":"Roaming"},"Size":1}],"Registry":[]}"#,
        r#"{"Version":1,"Game":"Space Farm","Files":[{"Path":{"Anchor":"Moon","Relative":"x"},"Size":1}],"Registry":[]}"#,
        r#"{"Version":2,"Game":"Space Farm"}"#,
    ] {
        let mut z = ZipWriter::new(File::create(&path).unwrap());
        z.start_file(INFO, SimpleFileOptions::default()).unwrap();
        z.write_all(json.as_bytes()).unwrap();
        z.finish().unwrap();
        let e = open(&w, &path).unwrap_err();
        assert!(e.nothing_changed && (e.text.contains("Export saves") || e.text.contains("newer version")), "{e}");
    }
    let mut z = ZipWriter::new(File::create(&path).unwrap());
    z.start_file("a.txt", SimpleFileOptions::default()).unwrap();
    z.finish().unwrap();
    assert!(open(&w, &path).unwrap_err().text.contains("wasn't made by Game Manager"));
    fs::write(&path, "hello").unwrap();
    assert!(open(&w, &path).is_err());
    assert!(open(&w, &w.app.join("not there.zip")).is_err());
    assert!(open(&w, &crafted(&w, "Moon Farm", vec![], &[good()])).unwrap_err().text.contains("Moon Farm"));
    assert!(fs::read_dir(w.app.join("Temp")).into_iter().flatten().next().is_none(), "nothing may stay behind");
}

#[test]
fn a_damaged_save_inside_is_refused() {
    let w = World::windows();
    let zip = exported(&w);
    let mut old = ZipArchive::new(File::open(&zip).unwrap()).unwrap();
    let bad = w.app.join("bad.zip");
    let mut new = ZipWriter::new(File::create(&bad).unwrap());
    for i in 0..old.len() {
        let mut e = old.by_index(i).unwrap();
        let name = e.name().unwrap().into_owned();
        let mut bytes = vec![];
        e.read_to_end(&mut bytes).unwrap();
        if name.ends_with("one.dat") {
            bytes = b"LEVEL 99".to_vec();
        }
        new.start_file(name, SimpleFileOptions::default()).unwrap();
        new.write_all(&bytes).unwrap();
    }
    new.finish().unwrap();
    assert!(open(&w, &bad).unwrap_err().text.contains("damaged"));
}

#[test]
fn an_exported_file_never_lands_on_another_one_unasked() {
    let w = World::windows();
    let dir = w.dir("D/Exports");
    let target = |name: &str| export_target(&dir.join(name)).file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(target("farm.zip"), "farm.zip");
    assert_eq!(target("farm"), "farm.zip");
    assert_eq!(target("Farm v1.2"), "Farm v1.2.zip");
    fs::write(dir.join("farm.zip"), "older saves").unwrap();
    assert_eq!(target("farm"), "farm (2).zip");
    // This name was in the dialog, which has asked about it.
    assert_eq!(target("farm.zip"), "farm.zip");
}

#[test]
fn files_left_by_a_crash_are_cleaned_up() {
    let w = World::windows();
    let left = w.dir("Users/Tester/AppData/Local/GameManager/Temp/import-1");
    let other = w.dir("Users/Tester/AppData/Local/GameManager/Temp/other");
    pack(&w).clean_up();
    assert!(!left.exists() && other.exists());
}
