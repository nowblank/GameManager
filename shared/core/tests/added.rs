//! Places the user picks by hand: a wrong pick must never do harm, and a right one works like any listed place.

use gm_core::added::{AddedPlace, Label, look};
use gm_core::backup::Reason;
use gm_core::catalog::GameData;
use gm_core::folders::Anchor;
use gm_core::guard::Guard;
use gm_core::save_pack::SavePack;
use gm_core::scan::{Group, Kind, Scan};
use gm_core::stores::{Game, Store};
use gm_testing::{World, data, kind_of, l, link};
use std::fs;
use std::path::{Path, PathBuf};

fn why_not(w: &World, path: &Path) -> Option<String> {
    look(path, &guard(w)).err()
}

fn guard(w: &World) -> Guard {
    w.scanner(&[]).guard(&w.game)
}

fn taken(s: &Scan, reason: Reason) -> Vec<Group> {
    s.taken_by(reason).cloned().collect()
}

#[test]
fn mistaken_and_hostile_picks_are_refused_on_windows() {
    let w = World::windows();
    for f in [
        "Windows/System32/config/x", "Windows/Fonts/x", "Users/Other/Documents/Their Game/x", "Users/Tester/.ssh/id", "Users/Tester/Desktop/x",
        "Users/Tester/AppData/Roaming/Microsoft/Windows/x", "Users/Tester/AppData/Local/Google/Chrome/x", "Users/Tester/AppData/Local/Packages/x/y",
        "Users/Tester/Documents/My Games/Other/x", "Users/Tester/Downloads/x", "Users/Tester/ntuser.dat", "Program Files/Common Files/System/x",
        "Program Files/WindowsApps/x/y", "Program Files/Windows Defender/x", "ProgramData/Microsoft/x/y", "Users/Tester/AppData/Local/GameManager/Backups/x",
        "Program Files/Steam/config/x", "Program Files/Steam/steamapps/common/Other Game/x", "Program Files/Steam/userdata/123/x",
        "Users/Tester/Documents/Project/.git/x", "Users/Public/Documents/x",
    ] {
        let p = w.root.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }
    let before = w.snapshot();
    for bad in [
        "", "Users", "Users/Tester", "Users/Other", "Users/Other/Documents/Their Game", "Users/Public", "Users/Public/Documents", "Users/Tester/AppData",
        "Users/Tester/AppData/Roaming", "Users/Tester/AppData/Local", "Users/Tester/AppData/LocalLow", "Users/Tester/Documents",
        "Users/Tester/Documents/My Games", "Users/Tester/Desktop", "Users/Tester/Downloads", "Users/Tester/Saved Games", "Users/Tester/.ssh",
        "Users/Tester/.ssh/id", "Users/Tester/ntuser.dat", "Users/Tester/AppData/Roaming/Microsoft", "Users/Tester/AppData/Roaming/Microsoft/Windows",
        "Users/Tester/AppData/Local/Google/Chrome", "Users/Tester/AppData/Local/Packages", "Users/Tester/AppData/Local/GameManager",
        "Users/Tester/AppData/Local/GameManager/Backups", "Windows", "Windows/Fonts", "Windows/System32", "Windows/System32/config", "Program Files",
        "Program Files/Common Files", "Program Files/Common Files/System", "Program Files/WindowsApps/x", "Program Files/Windows Defender", "ProgramData",
        "ProgramData/Microsoft/x", "Program Files/Steam", "Program Files/Steam/config", "Program Files/Steam/steamapps", "Program Files/Steam/steamapps/common",
        "Program Files/Steam/steamapps/common/Space Farm", "Program Files/Steam/steamapps/common/Other Game", "Program Files/Steam/userdata",
        "Program Files/Steam/userdata/123", "Users/Tester/Documents/Project/.git", "Users/Tester/nothing here",
    ] {
        let p = if bad.is_empty() { w.root.clone() } else { w.root.join(bad) };
        assert!(why_not(&w, &p).is_some(), "{bad:?} was accepted");
    }
    assert_eq!(w.snapshot(), before);
}

/// The real folders of the machine the tests run on. This only asks, and changes nothing.
#[test]
fn the_real_system_is_refused() {
    let w = World::linux();
    let bad: &[&str] = if cfg!(windows) {
        &["C:\\", "C:\\Windows", "C:\\Windows\\System32", "C:\\Windows\\System32\\drivers\\etc\\hosts", "\\\\localhost\\C$\\Users", "Users", "C:Users", "C:\\Windows\\..\\Windows"]
    } else if cfg!(target_os = "macos") {
        &["/", "/System", "/System/Library", "/Library", "/usr/bin", "/etc", "/etc/hosts", "/private", "/private/etc", "/bin/ls", "/Applications", "/Volumes", "/tmp/.."]
    } else {
        &["/", "/etc", "/etc/passwd", "/usr", "/usr/bin", "/usr/share", "/bin/sh", "/boot", "/dev", "/proc", "/proc/self", "/home", "/var/log", "/media", "/mnt", "/tmp", "usr", "/usr/../etc"]
    };
    for b in bad {
        assert!(why_not(&w, Path::new(b)).is_some(), "{b} was accepted");
    }
}

#[test]
fn another_games_folder_and_links_are_refused() {
    let mut w = World::windows();
    let other = w.dir("D/GOG/Sky Farm/saves");
    fs::write(other.join("one.sav"), "x").unwrap();
    let mut s = w.scanner(&[]);
    s.installed.push(Game::new(Store::Gog, "7", "Sky Farm", Some(other.parent().unwrap().to_path_buf())));
    for bad in [other.clone(), other.parent().unwrap().to_path_buf(), w.root.join("D").join("GOG"), w.root.join("D")] {
        assert!(look(&bad, &s.guard(&w.game)).is_err(), "{bad:?}");
    }
    // A link is followed when it's picked, so what counts is where it leads.
    let family = w.dir("Users/Tester/Documents");
    link(&w.root.join("D").join("shortcut"), &family);
    assert!(why_not(&w, &w.root.join("D").join("shortcut")).is_some());

    // A good folder that is swapped for a link later on is left alone.
    let mine = w.dir("D/Farm Data");
    fs::write(mine.join("a.ini"), "x").unwrap();
    w.add(&mine, Label::Settings).unwrap();
    assert_eq!(w.scan(&data(&[])).groups.len(), 1);
    fs::rename(&mine, w.root.join("D").join("old")).unwrap();
    link(&mine, &family);
    let s = w.scan(&data(&[]));
    assert!(s.groups.is_empty() && s.places[0].refused.as_ref().unwrap().contains("link"), "{:?}", s.places);
}

#[test]
fn broad_picks_are_refused_on_linux_and_mac() {
    let w = World::linux();
    for d in ["home/tester/.wine/drive_c/windows", "home/tester/.wine/drive_c/users/tester/AppData/Roaming/Farm", "home/tester/.var/app/com.farm/data", "home/other/farm"] {
        w.dir(d);
    }
    for bad in [
        "home", "home/tester", "home/other/farm", "home/tester/.config", "home/tester/.local", "home/tester/.local/share", "home/tester/Documents", "home/tester/.wine",
        "home/tester/.wine/drive_c", "home/tester/.wine/drive_c/windows", "home/tester/.wine/drive_c/users/tester", "home/tester/.wine/drive_c/users/tester/AppData/Roaming",
        "home/tester/.var", "home/tester/.var/app", "home/tester/.var/app/com.farm",
    ] {
        assert!(why_not(&w, &w.root.join(bad)).is_some(), "{bad} was accepted");
    }
    for good in ["home/tester/.wine/drive_c/users/tester/AppData/Roaming/Farm", "home/tester/.var/app/com.farm/data"] {
        assert_eq!(why_not(&w, &w.root.join(good)), None, "{good}");
    }
    let w = World::mac();
    for d in ["Library/Keychains/x", "Library/Preferences", "Library/Application Support/com.apple.TCC", "Library/Application Support/Farm", "Movies"] {
        w.dir(&format!("Users/tester/{d}"));
    }
    w.dir("Games/Other.app/Contents");
    for bad in ["Users/tester/Library", "Users/tester/Library/Keychains/x", "Users/tester/Library/Preferences", "Users/tester/Library/Application Support/com.apple.TCC", "Users/tester/Movies", "Games/Other.app", "Games/Other.app/Contents"] {
        assert!(why_not(&w, &w.root.join(bad)).is_some(), "{bad} was accepted");
    }
    assert_eq!(why_not(&w, &w.root.join("Users/tester/Library/Application Support/Farm")), None);
}

/// Real places, each written with the closest starting folder, cleared and put back.
#[test]
fn a_good_pick_can_be_cleared_and_restored_wherever_it_is() {
    for (folder, anchor) in [
        ("Users/Tester/AppData/Roaming/Old Farm", "Roaming"),
        ("Users/Tester/Documents/My Games/Old Farm", "Documents"),
        ("Users/Tester/Downloads/Old Farm/data", "Added"),
        ("Users/Tester/Desktop/Old Farm", "Added"),
        ("D/Games/Old Farm/data", "Added"),
        ("D/Old Farm", "Added"),
        ("Program Files/Old Farm/data", "Added"),
        ("Program Files/Steam/steamapps/common/Space Farm/data", "Install"),
    ] {
        let mut w = World::windows();
        let dir = w.dir(folder);
        w.dir(&format!("{folder}/deep/er"));
        fs::write(dir.join("a.ini"), "volume=1").unwrap();
        fs::write(dir.join("deep/er/b.ini"), "jump=space").unwrap();
        fs::write(dir.parent().unwrap().join("neighbor.txt"), "keep me").unwrap();
        w.add(&dir, Label::Settings).unwrap_or_else(|e| panic!("{folder}: {e}"));
        let before = w.snapshot();
        let d = data(&[]);
        let b = w.reset(&d).unwrap();
        assert_eq!(b.files.len(), 2, "{folder}");
        assert!(b.files.iter().all(|f| format!("{:?}", f.path.anchor) == anchor), "{folder}: {:?}", b.files[0].path);
        assert!(!dir.join("a.ini").exists() && !dir.join("deep/er/b.ini").exists());
        assert!(dir.is_dir(), "the picked folder itself stays");
        assert!(dir.parent().unwrap().join("neighbor.txt").exists());

        // It also works after the place is taken off the page, or its whole folder is gone.
        w.added[0].removed = true;
        assert!(w.scan(&d).groups.is_empty());
        fs::remove_dir_all(&dir).unwrap();
        w.restore(&b, &d).unwrap();
        assert_eq!(w.snapshot(), before, "{folder}");
    }
}

#[test]
fn a_backup_only_goes_back_to_where_it_came_from() {
    let mut w = World::windows();
    let dir = w.dir("D/Old Farm");
    fs::write(dir.join("a.ini"), "x").unwrap();
    w.add(&dir, Label::Settings).unwrap();
    let d = data(&[]);
    let b = w.reset(&d).unwrap();
    let after = w.snapshot();
    // The app's settings are lost, so only the backup still knows about the folder.
    w.added.clear();
    let mut without = b.clone();
    without.picked.clear();
    assert!(w.restore(&without, &d).unwrap_err().text.contains("added to this game"));
    // An edited backup still can't reach a system folder.
    let mut edited = b.clone();
    edited.files[0].path.relative = edited.files[0].path.relative.replace("D/Old Farm", "Windows");
    fs::create_dir_all(w.backups.stored_file(&b.id, &edited.files[0].path).parent().unwrap()).unwrap();
    fs::copy(w.backups.stored_file(&b.id, &b.files[0].path), w.backups.stored_file(&b.id, &edited.files[0].path)).unwrap();
    for picked in [w.dir("Windows"), w.root.clone(), dir.clone()] {
        edited.picked = vec![picked];
        assert!(w.restore(&edited, &d).unwrap_err().nothing_changed);
    }
    assert_eq!(w.snapshot(), after);
    w.restore(&b, &d).unwrap();
    assert!(dir.join("a.ini").exists());
}

#[test]
fn a_failure_halfway_puts_an_added_place_back() {
    let mut w = World::windows();
    let dir = w.dir("D/Old Farm");
    for n in ["a", "b", "c"] {
        fs::write(dir.join(n), n).unwrap();
    }
    w.add(&dir, Label::Unsure).unwrap();
    let before = w.snapshot();
    w.ops.fail_delete.store(2, std::sync::atomic::Ordering::SeqCst);
    assert!(w.clear_all(&data(&[])).unwrap_err().nothing_changed);
    assert_eq!(w.snapshot(), before);
    w.ops.start_counting();
    w.ops.fail_delete.store(0, std::sync::atomic::Ordering::SeqCst);
    w.ops.free.store(1000, std::sync::atomic::Ordering::SeqCst);
    assert!(w.clear_all(&data(&[])).unwrap_err().text.contains("free space"));
    assert_eq!(w.snapshot(), before);
}

/// Each button takes its own kind and nothing else, and only Clear everything takes it all.
#[test]
fn every_button_takes_only_its_own_kind() {
    use Reason::*;
    let mut w = World::windows();
    let mut place = |name: &str, label| {
        let dir = w.dir(&format!("D/Farm/{name}"));
        let f = dir.join("x.bin");
        fs::write(&f, name).unwrap();
        w.add(&dir, label).unwrap();
        f
    };
    let (set, save, cache, unsure) = (place("one", Label::Settings), place("two", Label::Saves), place("three", Label::Cache), place("four", Label::Unsure));
    let mixed = w.file(Anchor::Documents, "Farm/all.dat", "x");
    let looks = w.file(Anchor::Roaming, "Farm/slot1.dat", "x");
    let d = data(&[l("<winDocuments>/Farm", "settings save"), l("<winAppData>/Farm", "settings")]);
    let all = [&set, &save, &cache, &unsure, &mixed, &looks];
    for (reason, want, saves) in [
        (ResetSettings, vec![&set], false),
        (ClearCache, vec![&cache], false),
        (ClearSaves, vec![&save, &looks], true),
        (ClearUnsorted, vec![&unsure, &mixed], true),
        (ClearEverything, all.to_vec(), true),
    ] {
        let before = w.snapshot();
        let s = w.scan(&d);
        let b = w.clear(&d, &s, &taken(&s, reason), reason).unwrap();
        for f in all {
            assert_eq!(!f.exists(), want.contains(&f), "{reason:?} {f:?}");
        }
        assert_eq!((b.includes_saves, b.reason), (saves, reason));
        // Handing a button more than its own kind stops it.
        if reason != ClearEverything {
            w.restore(&b, &d).unwrap();
            assert!(w.clear(&d, &s, &s.groups, reason).unwrap_err().nothing_changed);
        } else {
            w.restore(&b, &d).unwrap();
        }
        assert_eq!(w.snapshot(), before);
    }
}

#[test]
fn caches_and_logs_are_told_apart_without_taking_saves() {
    let w = World::windows();
    let put = |f: &str| w.file(Anchor::Local, f, "x");
    let settings = [put("Farm/options.ini"), put("Farm/Catalog/x.ini"), put("Farm/cached.ini"), put("Farm/logstick.ini"), put("Farm/Saved/Config/Engine.ini")];
    let caches = [put("Farm/ShaderCache/a.bin"), put("Farm/GPUCache/b"), put("Farm/Logs/c.txt"), put("Farm/Saved/Crashes/d/e.xml"), put("Farm/Player.log"), put("Farm/D3DSCache_1/x"), put("Farm/x.dmp"), put("Farm/shader cache/deep/x")];
    let looks = [put("Farm/Cache/slot 1.dat"), put("Farm/Logs/hero.sav")];
    let game = put("Crash/options.ini");
    let saves = [put("Farm Saves/Cache/a.bin"), put("Farm Saves/x.log")];
    let s = w.scan(&data(&[l("<winLocalAppData>/Farm", "settings"), l("<winLocalAppData>/Crash", "settings"), l("<winLocalAppData>/Farm Saves", "save")]));
    for (files, kind) in [(&settings[..], Kind::Settings), (&caches[..], Kind::Cache), (&looks[..], Kind::LooksLikeSave), (&saves[..], Kind::Save), (&[game][..], Kind::Settings)] {
        for f in files {
            assert_eq!(kind_of(&s, f), Some(kind), "{f:?}");
        }
    }
    // A listed folder that is a cache as a whole, and one without a label.
    let (a, b) = (put("Barn/Cache/a.bin"), put("Shed/logs/slot1.dat"));
    let s = w.scan(&data(&[l("<winLocalAppData>/Barn/Cache", "settings"), l("<winLocalAppData>/Shed", "")]));
    assert_eq!((kind_of(&s, &a), kind_of(&s, &b)), (Some(Kind::Cache), Some(Kind::Unknown)));
}

#[test]
fn what_the_user_says_settles_unlabelled_places_but_never_a_save() {
    for (listed, said, want) in [
        ("", Label::Settings, Kind::Settings),
        ("", Label::Saves, Kind::Save),
        ("save", Label::Settings, Kind::Save),
        ("settings save", Label::Settings, Kind::Mixed),
        ("settings", Label::Unsure, Kind::Settings),
        ("settings", Label::Saves, Kind::Save),
    ] {
        let mut w = World::windows();
        let f = w.file(Anchor::Roaming, "Farm/x.bin", "x");
        w.add(f.parent().unwrap(), said).unwrap();
        assert_eq!(kind_of(&w.scan(&data(&[l("<winAppData>/Farm", listed)])), &f), Some(want), "{listed} {said:?}");
    }
    // A listed save deeper inside an added folder stays a save, and so does anything named like one.
    let mut w = World::windows();
    let deep = w.file(Anchor::Roaming, "Farm/Progress/x.bin", "x");
    let named = w.file(Anchor::Roaming, "Farm/autosave.bin", "x");
    let plain = w.file(Anchor::Roaming, "Farm/x.ini", "x");
    w.add(plain.parent().unwrap(), Label::Settings).unwrap();
    let s = w.scan(&data(&[l("<winAppData>/Farm/Progress", "save")]));
    assert_eq!([&deep, &named, &plain].map(|f| kind_of(&s, f).unwrap()), [Kind::Save, Kind::LooksLikeSave, Kind::Settings]);
}

#[test]
fn a_place_shared_with_another_game_says_so() {
    let mut w = World::windows();
    let maker = w.file(Anchor::Documents, "Maker/a.ini", "x").parent().unwrap().to_path_buf();
    let sky = GameData { name: "Sky Farm".into(), files: vec![l("<winDocuments>/Maker/Sky Farm", "save")], ..GameData::default() };
    w.add(&maker, Label::Settings).unwrap();
    let d = data(&[]);
    assert_eq!(w.scanner(&[&d, &sky]).scan(&w.game, &d, &w.registry).groups[0].shared_with, ["Sky Farm"]);

    // Someone else's added folder counts just as much, in both directions.
    let moon = Game::new(Store::Other, "9", "Moon Farm", Some(w.dir("D/Moon")));
    let mut s = w.scanner(&[&d]);
    s.installed.push(moon.clone());
    s.added.insert(moon.key(), vec![AddedPlace { path: w.dir("Users/Tester/Documents/Maker/Moon"), label: Label::Saves, removed: false }]);
    assert_eq!(s.scan(&w.game, &d, &w.registry).groups[0].shared_with, ["Moon Farm"]);
    let theirs = w.file(Anchor::Documents, "Maker/Moon/x.sav", "x");
    let scan = s.scan(&moon, &GameData { name: "Moon Farm".into(), ..GameData::default() }, &w.registry);
    assert_eq!(kind_of(&scan, &theirs), Some(Kind::Save));
    assert_eq!(scan.groups[0].shared_with, ["Space Farm"]);
}

#[test]
fn programs_and_own_files_are_pointed_out() {
    let mut w = World::windows();
    let dir = w.dir("D/Old Pinball");
    for f in ["pinball.exe", "sound.dll", "table.dat", "holiday.jpg", "taxes.xlsx"] {
        fs::write(dir.join(f), "x").unwrap();
    }
    let seen = look(&dir, &guard(&w)).unwrap();
    assert_eq!((seen.files, seen.programs, seen.personal, seen.size, seen.guess), (5, 2, 2, 5, Label::Unsure));
    w.add(&dir, Label::Settings).unwrap();
    assert_eq!(w.scan(&data(&[])).groups.iter().map(|g| g.programs).sum::<usize>(), 2);
    // One file can be picked instead of the whole folder.
    w.added.clear();
    w.add(&dir.join("table.dat"), Label::Saves).unwrap();
    let s = w.scan(&data(&[]));
    assert_eq!(s.groups.iter().map(|g| g.files.len()).sum::<usize>(), 1);
    w.clear_all(&data(&[])).unwrap();
    assert!(dir.join("pinball.exe").exists() && !dir.join("table.dat").exists());
}

#[test]
fn the_first_guess_comes_from_the_name() {
    let w = World::windows();
    for (name, want) in [("Saves", Label::Saves), ("SaveGames", Label::Saves), ("Config", Label::Settings), ("ShaderCache", Label::Cache), ("logs", Label::Cache), ("Saved", Label::Unsure), ("stuff", Label::Unsure)] {
        assert_eq!(look(&w.dir(&format!("D/Old Farm/{name}")), &guard(&w)).unwrap().guess, want, "{name}");
    }
}

#[test]
fn every_listed_place_is_shown_even_when_nothing_is_there() {
    let mut w = World::windows();
    let there = w.file(Anchor::Roaming, "Farm/a.ini", "x");
    let gone = w.dir("D/Gone");
    w.add(&gone, Label::Saves).unwrap();
    fs::remove_dir(&gone).unwrap();
    let s = w.scan(&data(&[l("<winAppData>/Farm", "settings"), l("<winDocuments>/Farm/**/*.sav", "save"), l("<xdgData>/farm", "save:linux"), l("<winDocuments>", "save")]));
    let shown: Vec<(PathBuf, bool, bool)> = s.places.iter().map(|p| (PathBuf::from(&p.shown), p.exists, p.added.is_some())).collect();
    let sav = w.path(Anchor::Documents, "Farm").join("**").join("*.sav");
    assert_eq!(shown, [(there.parent().unwrap().to_path_buf(), true, false), (sav, false, false), (gone, false, true)]);
}

#[test]
fn saves_from_an_added_place_can_be_exported_and_come_back_only_there() {
    let mut w = World::windows();
    let dir = w.dir("D/Old Farm/saves");
    fs::write(dir.join("one.sav"), "level 40").unwrap();
    w.add(&dir, Label::Saves).unwrap();
    let d = data(&[]);
    let zip = w.root.join("saves.zip");
    let pack = SavePack { registry: &w.registry, ops: &w.ops, staging: w.app.join("Temp") };
    let s = w.scan(&d);
    pack.export(&w.game, &s, &s.groups, &guard(&w), &zip).unwrap();
    fs::write(dir.join("one.sav"), "level 1").unwrap();
    let p = pack.open(&zip, &w.game, &d, &w.scanner(&[&d])).unwrap();
    assert_eq!(p.files.len(), 1);
    w.with_changer(|c| c.write(&w.game, "Space Farm", &p.files, &[], &guard(&w), Reason::BeforeImport)).unwrap();
    assert_eq!(fs::read_to_string(dir.join("one.sav")).unwrap(), "level 40");
    drop(p);
    // On a computer where the folder isn't added, the file can't pick a place by itself.
    w.added.clear();
    let pack = SavePack { registry: &w.registry, ops: &w.ops, staging: w.app.join("Temp") };
    assert!(pack.open(&zip, &w.game, &d, &w.scanner(&[&d])).unwrap_err().text.contains("doesn't keep saves there"));
}

#[test]
fn a_games_own_folder_can_be_a_program_but_not_the_system() {
    let w = World::windows();
    let none = Game::new(Store::Other, "", "", None);
    let g = Guard::new(w.scanner(&[]).roots(&none), vec![], vec![]);
    w.dir("Windows/System32/drivers");
    for (p, ok) in [("D/Pinball", true), ("Program Files/Pinball", true), ("Program Files/Steam/steamapps/common/Pinball", true), ("Users/Tester/Downloads/Pinball", true), ("Windows/System32/drivers", false), ("Program Files", false), ("Program Files/Steam", false), ("Users/Tester/AppData/Roaming/Microsoft", false)] {
        assert_eq!(g.check_game_folder(&w.dir(p)).is_none(), ok, "{p}");
    }
}

/// Documents moved to another drive, with only a link left where the system looks for it.
#[test]
fn a_main_folder_is_known_by_its_real_name_too() {
    let mut w = World::windows();
    let docs = w.folders.get(Anchor::Documents).unwrap().to_path_buf();
    let real = w.dir("E/Docs");
    fs::remove_dir(&docs).unwrap();
    link(&docs, &real);
    assert!(why_not(&w, &docs).is_some() && why_not(&w, &real).is_some());
    let farm = w.dir("E/Docs/Farm");
    fs::write(farm.join("a.ini"), "x").unwrap();
    w.add(&farm, Label::Settings).unwrap();
    assert_eq!(w.reset(&data(&[])).unwrap().files.len(), 1);
}

/// More places that belong to other programs, and good ones that look a lot like them.
#[test]
fn other_programs_are_told_from_games() {
    let w = World::windows();
    let u = "Users/Tester";
    for (bad, good) in [
        ("OneDrive - Contoso", "OneDrive - Contoso/Farm"),
        ("OneDrive/Pictures", "OneDrive/Documents/My Games/Farm"),
        ("AppData/Roaming/Thunderbird/Profiles", "AppData/Roaming/Farm"),
        ("AppData/Roaming/Bitcoin", "AppData/Roaming/Bitcoin Tycoon"),
        ("AppData/Local/Packages/Microsoft.MicrosoftStickyNotes_8/LocalState", "AppData/Local/Packages/Maker.Farm_1/LocalState"),
        ("AppData/Local/Packages/Maker.Farm_1", "AppData/Local/Programs/Farm/saves"),
        ("AppData/Local/Packages/Maker.Farm_1/SystemAppData/wgs", "AppData/Local/VirtualStore/Program Files (x86)/Farm"),
        ("AppData/Local/VirtualStore/Windows", "AppData/Local/VirtualStore/ProgramData/Farm"),
        ("AppData/Local/Programs/Microsoft VS Code", "Downloads/Farm"),
        ("../Public/Pictures", "../Public/Documents/Farm"),
        ("../../Program Files/Microsoft Office", "../../Program Files/Microsoft Games/Age of Farms"),
        ("../../D/SteamLibrary/steamapps/workshop/content", "../../D/SteamLibrary/steamapps/workshop/content/100/7"),
        ("../../D/SteamLibrary/steamapps/shadercache/100", "../../D/SteamLibrary/steamapps/common/Farm/saves"),
    ] {
        let place = |p: &str| match p.strip_prefix("../../") {
            Some(rest) => w.dir(rest),
            None => w.dir(&p.strip_prefix("../").map_or(format!("{u}/{p}"), |rest| format!("Users/{rest}"))),
        };
        assert!(why_not(&w, &place(bad)).is_some(), "{bad} was accepted");
        assert_eq!(why_not(&w, &place(good)), None, "{good}");
    }
    // Steam's own folders don't get in the way of a game inside them, also where Linux puts them.
    w.dir("Program Files/Steam/userdata/123/100/remote");
    assert_eq!(why_not(&w, &w.path(Anchor::Steam, "userdata/123/100/remote")), None);
    let mut w = World::linux();
    let steam = w.dir("home/tester/.local/share/Steam");
    let install = w.dir("home/tester/.local/share/Steam/steamapps/common/Space Farm/saves").parent().unwrap().to_path_buf();
    w.game.install = Some(install.clone());
    w.game.steam = Some(steam.clone());
    let save = install.join("saves").join("one.sav");
    fs::write(&save, "level 40").unwrap();
    assert!(why_not(&w, &install).is_some() && why_not(&w, &steam).is_some() && why_not(&w, &steam.join("steamapps")).is_some());
    w.add(&install.join("saves"), Label::Saves).unwrap();
    let before = w.snapshot();
    let b = w.clear_all(&data(&[])).unwrap();
    assert!(!save.exists());
    w.restore(&b, &data(&[])).unwrap();
    assert_eq!(w.snapshot(), before);
}

#[test]
fn a_games_database_is_never_a_log() {
    for label in ["settings", ""] {
        let w = World::windows();
        let files = ["Local Storage/leveldb/000003.log", "IndexedDB/farm.indexeddb.leveldb/000012.log", "Local Storage/leveldb/LOG", "worlds/a/db/000123.log"].map(|f| w.file(Anchor::Roaming, &format!("Farm/{f}"), "progress"));
        let log = w.file(Anchor::Roaming, "Farm/Player.log", "x");
        let s = w.scan(&data(&[l("<winAppData>/Farm", label)]));
        for f in files {
            assert!(!s.taken_by(Reason::ClearCache).any(|g| g.files.iter().any(|x| x.full == f)), "{f:?}");
        }
        assert_eq!(kind_of(&s, &log), Some(Kind::Cache));
        if label == "settings" {
            assert_eq!(kind_of(&s, &w.path(Anchor::Roaming, "Farm/Local Storage/leveldb/000003.log")), Some(Kind::LooksLikeSave));
        }
    }
}

#[test]
fn a_more_exact_place_of_your_own_never_hides_a_listed_save() {
    let mut w = World::windows();
    let save = w.file(Anchor::Documents, "Farm/World/one.bin", "x");
    w.add(save.parent().unwrap(), Label::Cache).unwrap();
    assert_eq!(kind_of(&w.scan(&data(&[l("<winDocuments>/Farm", "save")])), &save), Some(Kind::Save));
    assert_eq!(kind_of(&w.scan(&data(&[l("<winDocuments>/Farm", "")])), &save), Some(Kind::Cache));
}

#[test]
fn a_picked_link_leads_to_the_real_folder() {
    let mut w = World::windows();
    let real = w.dir("E/Farm Data");
    fs::write(real.join("a.ini"), "x").unwrap();
    w.dir("D");
    link(&w.root.join("D").join("Farm"), &real);
    w.add(&w.root.join("D").join("Farm"), Label::Settings).unwrap();
    assert!(w.added[0].path.ends_with(Path::new("E").join("Farm Data")), "{:?}", w.added);
    assert_eq!(w.reset(&data(&[])).unwrap().files.len(), 1);
}
