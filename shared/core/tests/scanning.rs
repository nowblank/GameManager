//! What counts as settings, what counts as a save, and which places are refused.

use gm_core::catalog::GameData;
use gm_core::folders::Anchor;
use gm_core::registry;
use gm_core::scan::{Kind, Scan};
use gm_core::stores::{Game, Store};
use gm_testing::{World, data, kind_of, l, link};
use std::path::PathBuf;

fn files(s: &Scan) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = s.groups.iter().flat_map(|g| &g.files).map(|f| f.full.clone()).collect();
    v.sort();
    v
}

#[test]
fn a_save_inside_a_settings_folder_is_a_save() {
    let w = World::windows();
    let ini = w.file(Anchor::Roaming, "Space Farm/options.ini", "x");
    let save = w.file(Anchor::Roaming, "Space Farm/Progress/one.dat", "x");
    let s = w.scan(&data(&[l("<winAppData>/Space Farm", "settings"), l("<winAppData>/Space Farm/Progress", "save")]));
    assert_eq!(kind_of(&s, &ini), Some(Kind::Settings));
    assert_eq!(kind_of(&s, &save), Some(Kind::Save));
}

#[test]
fn a_named_settings_file_inside_a_save_folder_is_settings() {
    let w = World::windows();
    let ini = w.file(Anchor::Roaming, "Space Farm/options.ini", "x");
    let save = w.file(Anchor::Roaming, "Space Farm/one.dat", "x");
    let s = w.scan(&data(&[l("<winAppData>/Space Farm", "save"), l("<winAppData>/Space Farm/options.ini", "settings")]));
    assert_eq!(kind_of(&s, &ini), Some(Kind::Settings));
    assert_eq!(kind_of(&s, &save), Some(Kind::Save));
}

#[test]
fn both_or_no_label_is_never_plain_settings() {
    for (tags, want) in [("settings save", Kind::Mixed), ("", Kind::Unknown)] {
        let w = World::windows();
        let f = w.file(Anchor::Local, "Space Farm/a.bin", "x");
        assert_eq!(kind_of(&w.scan(&data(&[l("<winLocalAppData>/Space Farm", tags)])), &f), Some(want));
        for order in [[0, 1], [1, 0]] {
            let both = [l("<winLocalAppData>/Space Farm", "settings"), l("<home>/AppData/Local/Space Farm", tags)];
            assert_eq!(kind_of(&w.scan(&data(&order.map(|i| both[i].clone()))), &f), Some(want));
        }
    }
}

#[test]
fn a_settings_folder_with_something_named_like_a_save_keeps_it() {
    let w = World::windows();
    let kept = ["SaveGames/world1.bin", "data/slot 3/x.bin", "hero.sav", "Autosave_2.dat", "CHECKPOINT/x", "PlayerData.json", "Worlds/a.bin", "quest progress.dat", "slotless.es3"].map(|r| w.file(Anchor::Local, &format!("Space Farm/{r}"), "x"));
    let ini = w.file(Anchor::Local, "Space Farm/Saved/Config/Engine.ini", "x");
    let s = w.scan(&data(&[l("<winLocalAppData>/Space Farm", "settings")]));
    for f in kept {
        assert_eq!(kind_of(&s, &f), Some(Kind::LooksLikeSave), "{f:?}");
    }
    assert_eq!(kind_of(&s, &ini), Some(Kind::Settings));
    assert!(!s.save_places_known);
}

#[test]
fn broad_or_odd_places_are_refused_on_windows() {
    let w = World::windows();
    for (a, f) in [
        (Anchor::Documents, "taxes.ini"), (Anchor::Documents, "other.sav"), (Anchor::Documents, "My Games/Other/a.ini"), (Anchor::Documents, "12345678/x"),
        (Anchor::Home, "secret"), (Anchor::Home, "Desktop/x.txt"), (Anchor::Home, ".ssh/id"), (Anchor::Roaming, "Microsoft/Windows/x"),
        (Anchor::Local, "Packages/x/y"), (Anchor::Local, "GameManager/Backups/x"), (Anchor::Install, "game.exe"), (Anchor::Install, "data/pak.bin"),
        (Anchor::Public, "Documents/x"), (Anchor::Steam, "userdata/12345678/999/remote/x"), (Anchor::Steam, "userdata/12345678/100/remote/x"),
    ] {
        w.file(a, f, "x");
    }
    for path in [
        "<winDocuments>", "<winDocuments>/", "<winDocuments>/*", "<winDocuments>/**", "<winDocuments>/**/*.ini", "<winDocuments>/*.sav",
        "<winDocuments>/<storeUserId>", "<winDocuments>/My Games", "<winDocuments>/../secret", "<winDocuments>/Space Farm/../../secret",
        "<winDocuments>/Space Farm/..", "<winDocuments>/./.", "<winAppData>/Microsoft/Windows", "<winLocalAppData>/Packages",
        "<winLocalAppData>/GameManager/Backups", "<winLocalAppData>/GameManager", "<home>", "<home>/AppData", "<home>/AppData/Local", "<home>/Documents",
        "<home>/Desktop/x.txt", "<home>/.ssh", "<home>/*", "<winDir>/win.ini", "<winPublic>/Documents", "<base>", "<base>/*", "<base>/**", "<base>/*.*",
        "<base>/..", "<root>", "<root>/<game>", "<root>/userdata", "<root>/userdata/<storeUserId>", "<root>/userdata/<storeUserId>/999/remote",
        "<root>/steamapps", "C:/", "C:/Windows", "/etc", "Windows", "", "<unknownThing>/x", "<xdgConfig>/x", "<winDocuments>\\..\\secret",
    ] {
        let s = w.scan(&data(&[l(path, "settings")]));
        assert!(s.groups.is_empty(), "{path} found {:?}", files(&s));
    }
}

#[test]
fn real_places_are_accepted_on_windows() {
    let w = World::windows();
    let mut want = vec![
        w.file(Anchor::Documents, "My Games/Space Farm/a.ini", "x"),
        w.file(Anchor::LocalLow, "Maker/Space Farm/a.ini", "x"),
        w.file(Anchor::SavedGames, "Space Farm/a.ini", "x"),
        w.file(Anchor::Home, ".spacefarm/a.ini", "x"),
        w.file(Anchor::ProgramData, "Space Farm/a.ini", "x"),
        w.file(Anchor::Steam, "userdata/12345678/100/remote/a.ini", "x"),
        w.file(Anchor::Install, "cfg/a.ini", "x"),
        w.file(Anchor::Documents, "SpaceFarm_1.ini", "x"),
        w.file(Anchor::Local, "Packages/Maker.SpaceFarm_x1/LocalState/a.ini", "x"),
        w.file(Anchor::Roaming, "tester farm/a.ini", "x"),
    ];
    want.sort();
    let s = w.scan(&data(&[
        l("<winDocuments>/My Games/Space Farm", "settings"),
        l("<home>/AppData/LocalLow/Maker/Space Farm/*.ini", "settings"),
        l("<home>/Saved Games/Space Farm", "settings"),
        l("<home>/.spacefarm", "settings"),
        l("<winProgramData>/Space Farm/**/*.ini", "settings"),
        l("<root>/userdata/<storeUserId>/100/remote", "settings"),
        l("<base>/cfg", "settings"),
        l("<winDocuments>/SpaceFarm_*.ini", "settings"),
        l("<winLocalAppData>/Packages/Maker.SpaceFarm_x1/LocalState", "settings"),
        l("<winAppData>/<osUserName> farm", "settings"),
    ]));
    assert_eq!(files(&s), want);
    assert_eq!(s.skipped, []);
}

#[test]
fn broad_or_odd_places_are_refused_on_linux() {
    let w = World::linux();
    for (a, f) in [
        (Anchor::UserHome, "notes.txt"), (Anchor::UserHome, ".ssh/id"), (Anchor::UserHome, ".bashrc"), (Anchor::UserHome, ".renpy/other/x"),
        (Anchor::UserHome, "Desktop/x"), (Anchor::UserConfig, "autostart/x"), (Anchor::UserConfig, "kwinrc"), (Anchor::UserConfig, "unity3d/Maker/Farm/prefs"),
        (Anchor::UserData, "applications/x"), (Anchor::UserData, "Steam/x"), (Anchor::UserData, "GameManager/Backups/x"), (Anchor::UserDocuments, "taxes"),
        (Anchor::UserDocuments, "My Games/Other/x"),
    ] {
        w.file(a, f, "x");
    }
    for path in [
        "<home>", "<home>/*", "<home>/**", "<home>/.config", "<home>/.local", "<home>/.local/share", "<home>/.*", "<home>/.ssh", "<home>/.bashrc",
        "<home>/.renpy", "<home>/Desktop/x", "<home>/Documents", "<home>/Documents/My Games", "<home>/Documents/*", "<xdgConfig>", "<xdgConfig>/*",
        "<xdgConfig>/unity3d", "<xdgConfig>/autostart", "<xdgConfig>/kwinrc", "<home>/.config/autostart", "<xdgData>", "<xdgData>/applications",
        "<xdgData>/Steam", "<xdgData>/GameManager", "<xdgData>/../../notes.txt", "<home>/../tester/notes.txt", "/", "/etc/passwd", "/home", "~",
        "<winAppData>/x", "<winDocuments>/taxes",
    ] {
        let s = w.scan(&data(&[l(path, "settings")]));
        assert!(s.groups.is_empty(), "{path} found {:?}", files(&s));
    }
}

/// Some of these names can't exist on Windows.
#[cfg(unix)]
#[test]
fn real_places_are_accepted_on_linux() {
    let w = World::linux();
    let mut want = vec![
        w.file(Anchor::UserConfig, "unity3d/Maker Ltd./Space Farm/prefs", "x"),
        w.file(Anchor::UserData, "SpaceFarm/a.ini", "x"),
        w.file(Anchor::UserHome, ".spacefarm/a.ini", "x"),
        w.file(Anchor::UserHome, ".renpy/SpaceFarm-123/persistent", "x"),
        w.file(Anchor::UserDocuments, "Klei/SpaceFarm/a.ini", "x"),
        w.file(Anchor::Install, "Game: the config/a.ini", "x"),
    ];
    want.sort();
    // Linux tells "SpaceFarm" from "spacefarm".
    if !gm_core::names::HOST_FOLDS {
        w.file(Anchor::UserData, "spacefarm/other.ini", "x");
    }
    let s = w.scan(&data(&[
        l("<home>/.config/unity3d/Maker Ltd./Space Farm", "settings:linux"),
        l("<xdgData>/SpaceFarm", "settings:linux"),
        l("<home>/.spacefarm/*.ini", "settings"),
        l("<home>/.renpy/SpaceFarm-*", "settings"),
        l("<home>/Documents/Klei/SpaceFarm", "settings:linux"),
        l("<base>/Game: the config", "settings:linux"),
        l("<base>", "settings:windows"),
    ]));
    if cfg!(windows) {
        // Windows can't hold a folder with a dot at the end or a colon, so there it's enough that nothing breaks.
        return;
    }
    assert_eq!(files(&s), want, "{:?}", s.skipped);
}

#[test]
fn broad_or_odd_places_are_refused_on_a_mac() {
    let w = World::mac();
    for f in [
        "Application Support/Other/x", "Application Support/com.apple.TCC/x", "Application Support/Google/x", "Application Support/Steam/x", "Keychains/x",
        "Mail/x", "Preferences/com.apple.finder.plist", "Preferences/com.maker.other.plist", "Containers/com.apple.Notes/x", "Mobile Documents/x/y",
        "Group Containers/x/y", "Caches/x/y",
    ] {
        w.file(Anchor::UserLibrary, f, "x");
    }
    w.file(Anchor::UserConfig, "git/config", "x");
    w.file(Anchor::UserHome, ".ssh/id", "x");
    for path in [
        "<home>/Library", "<home>/Library/*", "<home>/Library/**", "<home>/Library/Application Support", "<home>/Library/Application Support/*",
        "<home>/Library/Application Support/**/x", "<home>/Library/Application Support/Steam", "<home>/Library/Application Support/Google",
        "<home>/Library/Application Support/com.apple.TCC", "<home>/Library/Preferences", "<home>/Library/Preferences/*.plist",
        "<home>/Library/Preferences/com.apple.finder.plist", "<home>/Library/Containers/com.apple.Notes", "<home>/Library/Keychains", "<home>/Library/Mail",
        "<home>/Library/Mobile Documents/x", "<home>/Library/Group Containers/x", "<home>/Library/*/x", "<home>/Movies/x", "<home>/Applications",
        "/Applications", "/Library/Preferences/x", "<home>/.config", "<home>/.config/*", "<home>/.config/git", "<home>/.local/share", "<home>/.ssh",
    ] {
        let s = w.scan(&data(&[l(path, "settings")]));
        assert!(s.groups.is_empty(), "{path} found {:?}", files(&s));
    }
}

#[test]
fn real_places_are_accepted_on_a_mac() {
    let w = World::mac();
    let mut want = vec![
        w.file(Anchor::UserLibrary, "Application Support/Space Farm/a.ini", "x"),
        w.file(Anchor::UserLibrary, "Application Support/Epic/SpaceFarm/Saved/Config/a.ini", "x"),
        w.file(Anchor::UserLibrary, "Preferences/com.maker.spacefarm.plist", "x"),
        w.file(Anchor::UserLibrary, "Preferences/unity.Maker.Space Farm.plist", "x"),
        w.file(Anchor::UserLibrary, "Containers/com.maker.spacefarm/Data/a.ini", "x"),
        w.file(Anchor::UserLibrary, "RenPy/SpaceFarm-12/persistent", "x"),
        w.file(Anchor::UserLibrary, "PCX/a.ini", "x"),
        w.file(Anchor::UserDocuments, "Space Farm/a.ini", "x"),
        w.file(Anchor::UserConfig, "SpaceFarm/a.ini", "x"),
        w.file(Anchor::UserData, "SpaceFarm/a.ini", "x"),
    ];
    want.sort();
    let s = w.scan(&data(&[
        l("<home>/.config/SpaceFarm", "settings:mac"),
        l("<home>/.local/share/SpaceFarm", "settings:mac"),
        l("<home>/Library/Application Support/Space Farm", "settings:mac"),
        l("<home>/Library/Application Support/Epic/SpaceFarm/Saved/Config", "settings:mac"),
        l("<home>/Library/Preferences/com.maker.spacefarm.plist", "settings:mac"),
        l("<home>/Library/Preferences/unity.Maker.*.plist", "settings:mac"),
        l("<home>/Library/Containers/com.maker.spacefarm/Data", "settings:mac"),
        l("<home>/Library/RenPy/SpaceFarm-*", "settings:mac"),
        l("<home>/Library/PCX", "settings:mac"),
        l("<home>/Documents/Space Farm", "settings:mac"),
    ]));
    assert_eq!(files(&s), want, "{:?}", s.skipped);
}

#[test]
fn links_are_not_followed_or_taken() {
    let w = World::windows();
    let outside = w.file(Anchor::Documents, "Family/photo.ini", "x");
    let family = outside.parent().unwrap();
    let mine = w.file(Anchor::Roaming, "Space Farm/a.ini", "x");
    link(&w.path(Anchor::Roaming, "Space Farm/linked"), family);
    link(&w.path(Anchor::Roaming, "Other Farm"), family);
    let s = w.scan(&data(&[
        l("<winAppData>/Space Farm", "settings"),
        l("<winAppData>/Space Farm/**/*.ini", "settings"),
        l("<winAppData>/Other Farm", "settings"),
        l("<winAppData>/Other Farm/photo.ini", "settings"),
        l("<winAppData>/Other Farm/*.ini", "settings"),
    ]));
    assert_eq!(files(&s), [mine]);
    assert!(s.skipped.iter().any(|x| x.reason.contains("link")));
}

#[test]
fn a_folder_that_holds_another_game_is_flagged() {
    let w = World::windows();
    w.file(Anchor::Documents, "Maker/a.ini", "x");
    let mine = data(&[l("<winDocuments>/Maker", "settings")]);
    let other = GameData { name: "Sky Farm".into(), files: vec![l("<home>/Documents/Maker/Sky Farm", "save")], ..GameData::default() };
    let s = w.scanner(&[&mine, &other]).scan(&w.game, &mine, &w.registry);
    assert_eq!(s.groups[0].shared_with, ["Sky Farm"]);
}

#[test]
fn another_games_install_folder_is_refused() {
    let w = World::windows();
    let other = w.file(Anchor::Documents, "Farm/Other/game.ini", "x");
    let d = data(&[l("<winDocuments>/Farm", "settings"), l("<winDocuments>/Farm/Other/game.ini", "settings")]);
    let mut scanner = w.scanner(&[&d]);
    scanner.installed.push(Game::new(Store::Other, "o", "Other", other.parent().map(Into::into)));
    assert!(scanner.scan(&w.game, &d, &w.registry).groups.is_empty());
}

#[test]
fn only_places_for_this_store_are_used_and_the_others_still_protect_saves() {
    let w = World::windows();
    w.file(Anchor::Local, "Farm A/a.ini", "x");
    w.file(Anchor::Local, "Farm B/a.ini", "x");
    let s = w.scan(&data(&[l("<winLocalAppData>/Farm A", "settings:steam,gog"), l("<winLocalAppData>/Farm B", "settings:epic")]));
    assert_eq!(s.groups.iter().map(|g| g.location.as_str()).collect::<Vec<_>>(), ["<winLocalAppData>/Farm A"]);

    let f = w.file(Anchor::Local, "Farm A/progress/a.bin", "x");
    let s = w.scan(&data(&[l("<winLocalAppData>/Farm A", "settings"), l("<winLocalAppData>/Farm A/progress", "save:epic")]));
    assert_eq!(kind_of(&s, &f), Some(Kind::LooksLikeSave));
}

#[test]
fn xbox_save_containers_are_left_alone() {
    let w = World::windows();
    w.file(Anchor::Local, "Packages/Maker.Farm_x1/SystemAppData/wgs/0001/container.index", "x");
    w.file(Anchor::Local, "Packages/Maker.Farm_x1/LocalState/a.ini", "x");
    let s = w.scan(&data(&[l("<winLocalAppData>/Packages/Maker.Farm_x1/SystemAppData/wgs", "save"), l("<winLocalAppData>/Packages/Maker.Farm_x1", "settings")]));
    assert!(!s.settings().flat_map(|g| &g.files).any(|f| f.path.relative.contains("wgs")));
    assert!(s.skipped.iter().any(|x| x.reason.contains("Xbox")));
}

#[test]
fn broad_registry_keys_are_refused() {
    for key in [
        "HKEY_CURRENT_USER/Software", "HKEY_CURRENT_USER/Software/", "HKEY_CURRENT_USER", "HKEY_CURRENT_USER/Software/Microsoft/Windows",
        "HKEY_CURRENT_USER/Software/Valve", "HKEY_CURRENT_USER/Software/Wow6432Node", "HKEY_CURRENT_USER/Software/Wow6432Node/Microsoft",
        "HKEY_CURRENT_USER/Software/Maker/../Microsoft", "HKEY_CURRENT_USER/Environment/Farm", "HKEY_LOCAL_MACHINE/Software/Farm",
    ] {
        assert!(registry::refusal(key).is_some(), "{key}");
        let w = World::windows();
        w.registry.set(key.trim_end_matches('/'), "a", "1");
        assert!(w.scan(&GameData { registry: vec![l(key, "settings")], ..data(&[]) }).groups.is_empty());
    }
    assert_eq!(registry::refusal("HKEY_CURRENT_USER/Software/Maker/Farm"), None);
    assert_eq!(registry::refusal("HKEY_CURRENT_USER/Software/Valve/Farm"), None);
}

#[test]
fn a_registry_key_with_saves_inside_is_not_plain_settings() {
    let w = World::windows();
    w.registry.set("HKEY_CURRENT_USER/Software/Maker/Farm", "volume", "1");
    w.registry.set("HKEY_CURRENT_USER/Software/Maker/Farm/Saves", "one", "1");
    let d = GameData {
        registry: vec![l("HKEY_CURRENT_USER/Software/Maker/Farm", "settings"), l("HKEY_CURRENT_USER/Software/Maker/Farm/Saves", "save")],
        ..data(&[])
    };
    assert_eq!(w.scan(&d).settings().count(), 0);
}

// ---- Proton: a small Windows inside a Linux folder ----

#[test]
fn proton_games_use_their_own_windows_and_ignore_capitals() {
    let w = World::linux().with_proton();
    let ini = w.file(Anchor::Roaming, "space farm/Options.INI", "x");
    let low = w.file(Anchor::LocalLow, "Maker/Space Farm/player.log", "x");
    // The same places on the Linux side belong to somebody else.
    let home = w.folders.get(Anchor::UserHome).unwrap().join(".spacefarm");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("a.ini"), "x").unwrap();
    let d = GameData {
        registry: vec![l("HKEY_CURRENT_USER/Software/Maker/Farm", "settings")],
        ..data(&[
            l("<winAppData>/Space Farm/options.ini", "settings:windows"),
            l("<home>/AppData/LocalLow/Maker/Space Farm", "settings"),
            l("<home>/.spacefarm", "settings"),
            l("<winAppData>/Microsoft", "settings"),
            l("<winDocuments>", "settings"),
        ])
    };
    let s = w.scan(&d);
    let mut want = vec![ini, low];
    want.sort();
    assert_eq!(files(&s), want);
    assert!(s.registry_left);
}

#[test]
fn a_game_used_both_ways_shows_both() {
    let mut w = World::linux().with_proton();
    let own = w.game.folders.take().unwrap();
    w.game.folders = Some(own.with(&w.folders));
    let a = w.file(Anchor::Roaming, "Space Farm/a.ini", "x");
    let b = w.file(Anchor::UserConfig, "SpaceFarm/b.ini", "x");
    let c = w.file(Anchor::Install, "cfg/c.ini", "x");
    let s = w.scan(&data(&[l("<winAppData>/Space Farm", "settings:windows"), l("<xdgConfig>/SpaceFarm", "settings:linux"), l("<base>/cfg", "settings")]));
    let mut want = vec![a, b, c];
    want.sort();
    assert_eq!(files(&s), want);
    assert_eq!(s.groups.len(), 3);
}

/// Wine makes such links, and it doesn't run on Windows.
#[cfg(unix)]
#[test]
fn a_wine_folder_that_leads_to_the_whole_home_is_not_used() {
    let w = World::linux();
    let prefix = w.dir("wine");
    let user = w.dir("wine/drive_c/users/tester");
    w.dir("wine/drive_c/users/tester/AppData/Roaming");
    let home = w.folders.get(Anchor::UserHome).unwrap();
    link(&user.join("Documents"), home);
    link(&user.join("Saved Games"), w.folders.get(Anchor::UserDocuments).unwrap());
    let f = gm_core::folders::Folders::from_wine(&prefix, &w.folders).unwrap();
    assert_eq!(f.windows_user, "tester");
    assert_eq!(f.get(Anchor::Documents), None);
    assert_eq!(f.get(Anchor::SavedGames), w.folders.get(Anchor::UserDocuments));
    assert!(f.get(Anchor::Roaming).is_some());
    assert!(gm_core::folders::Folders::from_wine(&w.dir("empty"), &w.folders).is_none());
}
