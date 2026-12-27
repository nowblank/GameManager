//! Finds made-up games of every store and launcher on a made-up Linux computer.
#![cfg(target_os = "linux")]

use gm_core::backup::Reason;
use gm_core::catalog::Catalog;
use gm_core::folders::Anchor;
use gm_core::scan::Scanner;
use gm_core::stores::Game;
use gm_linux::{Look, folders};
use gm_testing::{World, data, itch_note, l};
use std::fs;
use std::path::Path;
use std::sync::Arc;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn wine(prefix: &Path, user: &str) {
    for p in ["AppData/Roaming", "AppData/Local", "Documents"] {
        fs::create_dir_all(prefix.join("drive_c/users").join(user).join(p)).unwrap();
    }
}

fn steam_game(root: &Path, id: &str, name: &str) {
    fs::create_dir_all(root.join("steamapps/common").join(name)).unwrap();
    write(&root.join(format!("steamapps/appmanifest_{id}.acf")), &format!(r#""AppState" {{ "appid" "{id}" "name" "{name}" "installdir" "{name}" }}"#));
}

fn find(w: &World) -> Vec<Game> {
    let got = Look { folders: &w.folders }.find_all();
    assert_eq!(got.found.problems, Vec::<String>::new());
    got.found.games
}

fn names(games: &[Game]) -> Vec<String> {
    let mut out: Vec<String> = games.iter().map(|g| format!("{}={} [{}]", g.key(), g.name, g.store_text())).collect();
    out.sort();
    out
}

#[test]
fn finds_games_from_every_store() {
    let w = World::linux();
    let home = w.path(Anchor::UserHome, "");
    let j = |p: &Path| serde_json::to_string(p).unwrap();

    // Steam's folder is reached through a link, and so is the Flatpak's.
    let steam = home.join(".local/share/Steam");
    steam_game(&steam, "100", "Space Farm");
    steam_game(&steam, "101", "Windows Farm");
    wine(&steam.join("steamapps/compatdata/101/pfx"), "steamuser");
    fs::create_dir_all(home.join(".steam")).unwrap();
    std::os::unix::fs::symlink(&steam, home.join(".steam/steam")).unwrap();
    let flatpak = home.join(".var/app/com.valvesoftware.Steam");
    steam_game(&flatpak.join(".local/share/Steam"), "102", "Boxed Farm");

    let epic = home.join(".local/share/com.epicgames.eglv2");
    write(&epic.join("installations.jsonl"), &format!(r#"{{"installationId":"1","itemId":"i","artifactId":"abc","dir":{},"complete":true}}"#, j(&w.dir("games/Epic Farm"))));
    wine(&epic.join("compat/compatdata/abc/pfx"), "steamuser");

    write(&home.join("GOG Games/Gog Farm/gameinfo"), "Gog Farm\n1.2.3\n1.2.3-dev\nen-US\n1207658924\n");
    fs::create_dir_all(home.join("GOG Games/Gog Farm/game")).unwrap();
    fs::create_dir_all(home.join("GOG Games/not a game")).unwrap();

    itch_note(&home.join(".config/itch/apps/itch-farm"), 77, "Itch Farm", "game");

    let heroic = home.join(".config/heroic");
    write(&heroic.join("legendaryConfig/legendary/installed.json"), &format!(r#"{{"Fern":{{"title":"Heroic Farm","platform":"Windows","install_path":{}}}}}"#, j(&w.dir("games/Heroic"))));
    let prefix = home.join("Games/Heroic/Prefixes/default/Heroic Farm");
    wine(&prefix.join("pfx"), "steamuser");
    write(&heroic.join("GamesConfig/Fern.json"), &format!(r#"{{"Fern":{{"winePrefix":{},"wineVersion":{{"type":"proton"}}}}}}"#, j(&prefix)));

    let battle = home.join("Games/battle");
    wine(&battle, "tester");
    write(&battle.join("drive_c/Program Files/Blizz Farm/Farm.exe"), "");
    write(&home.join(".local/share/lutris/games/blizz-farm-1700000000.yml"), &format!("game:\n  exe: drive_c/Program Files/Blizz Farm/Farm.exe\n  prefix: {}\nname: Blizz Farm\n", battle.display()));
    write(&w.dir("games/Native").join("start.sh"), "");
    write(&home.join(".config/lutris/games/native-farm-1700000001.yml"), &format!("game: {{ exe: {}/start.sh }}\n", w.dir("games/Native").display()));
    write(&home.join(".config/lutris/games/steam-farm-1.yml"), "game: { appid: 100 }\n");
    write(&home.join(".config/lutris/games/broken-1.yml"), "game: [ {");

    let games = find(&w);
    assert_eq!(
        names(&games),
        [
            "Epic:Fern=Heroic Farm [Epic Games, through Heroic]",
            "Epic:abc=Epic Farm [Epic Games]",
            "Gog:1207658924=Gog Farm [GOG]",
            "Itch:77=Itch Farm [itch.io]",
            "Other:lutris-blizz-farm-1700000000=Blizz Farm [Lutris]",
            "Other:lutris-native-farm-1700000001=native farm [Lutris]",
            "Steam:100=Space Farm [Steam]",
            "Steam:101=Windows Farm [Steam]",
            "Steam:102=Boxed Farm [Steam]",
        ]
    );
    let folder = |key: &str, a: Anchor| games.iter().find(|g| g.key() == key).unwrap().folders.as_ref().and_then(|f| f.get(a)).map(Path::to_path_buf);
    assert_eq!(folder("Steam:100", Anchor::UserHome), None);
    assert_eq!(folder("Steam:101", Anchor::Documents), Some(steam.join("steamapps/compatdata/101/pfx/drive_c/users/steamuser/Documents")));
    assert_eq!(folder("Steam:101", Anchor::UserHome), Some(home.clone()));
    assert_eq!(folder("Steam:102", Anchor::UserData), Some(flatpak.join(".local/share")));
    assert_eq!(folder("Epic:abc", Anchor::Home), Some(epic.join("compat/compatdata/abc/pfx/drive_c/users/steamuser")));
    assert_eq!(folder("Epic:Fern", Anchor::Home), Some(prefix.join("pfx/drive_c/users/steamuser")));
    assert_eq!(folder("Other:lutris-blizz-farm-1700000000", Anchor::Home), Some(battle.join("drive_c/users/tester")));
}

#[test]
fn works_with_no_stores_at_all() {
    assert!(find(&World::linux()).is_empty());
}

/// The whole way for a Windows game in Proton: found, looked at, reset and put back.
#[test]
fn a_proton_game_can_be_reset_and_restored() {
    let w = World::linux();
    let steam = w.path(Anchor::UserData, "Steam");
    steam_game(&steam, "100", "Space Farm");
    let user = steam.join("steamapps/compatdata/100/pfx/drive_c/users/steamuser");
    wine(&steam.join("steamapps/compatdata/100/pfx"), "steamuser");
    write(&user.join("AppData/Roaming/Space Farm/options.ini"), "volume=1");
    write(&user.join("AppData/Roaming/Space Farm/Slots/one.dat"), "level 40");
    let game = find(&w).remove(0);
    let d = data(&[l("<winAppData>/Space Farm/options.ini", "settings:windows"), l("<winAppData>/Space Farm/Slots", "save:windows")]);
    let scanner = Scanner {
        catalog: Arc::new(Catalog::new(vec![d.clone()], &Default::default())),
        computer: w.folders.clone(),
        steam: Some(steam),
        data_dir: w.app.clone(),
        installed: vec![game.clone()],
        installed_names: Default::default(),
        added: Default::default(),
    };
    let before = w.snapshot();
    let scan = scanner.scan(&game, &d, &w.registry);
    let chosen: Vec<_> = scan.settings().cloned().collect();
    let b = w.with_changer(|c| c.clear(&game, &scan, &chosen, &scanner.guard(&game), Reason::ResetSettings)).unwrap();
    assert!(!user.join("AppData/Roaming/Space Farm/options.ini").exists());
    assert!(user.join("AppData/Roaming/Space Farm/Slots/one.dat").exists());
    w.with_changer(|c| c.restore(&game, &b, &scanner.guard(&game))).unwrap();
    assert_eq!(w.snapshot(), before);
}

#[test]
fn reads_what_the_desktop_calls_the_folders() {
    let w = World::linux();
    let home = w.path(Anchor::UserHome, "");
    let f = folders::from(&home, home.join(".config"), None, "# made by xdg-user-dirs\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\nXDG_MUSIC_DIR=\"$HOME/Musik\"\nXDG_DESKTOP_DIR=\"$HOME/\"\n");
    assert_eq!(f.get(Anchor::UserDocuments), Some(home.join("Dokumente").as_path()));
    assert_eq!(f.get(Anchor::UserData), Some(home.join(".local/share").as_path()));
    assert!(f.protected.contains(&home.join("Musik")) && !f.protected.contains(&home));
}
