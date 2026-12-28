//! Finds made-up games of every store on a made-up Mac.
#![cfg(unix)]

use gm_core::folders::Anchor;
use gm_mac::Look;
use gm_testing::{World, itch_note};
use std::fs;
use std::path::Path;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn info(name: &str, category: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.maker.{0}</string>
        <key>CFBundleName</key><string>{0}</string><key>LSApplicationCategoryType</key><string>public.app-category.{category}</string></dict></plist>"#,
        name
    )
}

#[test]
fn finds_games_from_every_store() {
    let w = World::mac();
    let apps = w.dir("Applications");
    let support = w.path(Anchor::UserLibrary, "Application Support");
    let j = |p: &Path| serde_json::to_string(p).unwrap();

    let steam = support.join("Steam/steamapps");
    fs::create_dir_all(steam.join("common/Space Farm")).unwrap();
    write(&steam.join("appmanifest_100.acf"), r#""AppState" { "appid" "100" "name" "Space Farm" "installdir" "Space Farm" }"#);
    write(
        &support.join("Epic/EpicGamesLauncher/Data/Manifests/a.item"),
        &format!(r#"{{"AppName":"Fern","DisplayName":"Epic Farm","InstallLocation":{}}}"#, j(&w.dir("Users/Shared/Epic Games/EpicFarm"))),
    );
    write(&apps.join("Gog Farm.app/Contents/Resources/goggame-11.info"), r#"{"gameId":"11","rootGameId":"11","name":"Gog Farm"}"#);
    write(&apps.join("Blizz Farm/.build.info"), "Branch!STRING:0|Active!DEC:1|Product!STRING:0\neu|1|farm_1\n");
    write(&apps.join("Puzzle.app/Contents/_MASReceipt/receipt"), "");
    write(&apps.join("Puzzle.app/Contents/Info.plist"), &info("Puzzle", "puzzle-games"));
    write(&apps.join("Notes.app/Contents/_MASReceipt/receipt"), "");
    write(&apps.join("Notes.app/Contents/Info.plist"), &info("Notes", "productivity"));
    write(&apps.join("Free.app/Contents/Info.plist"), &info("Free", "games")); // Not from the store.

    itch_note(&support.join("itch/apps/itch-farm"), 77, "Itch Farm", "game");

    let heroic = support.join("heroic");
    write(&heroic.join("legendaryConfig/legendary/installed.json"), &format!(r#"{{"Oak":{{"title":"Heroic Farm","platform":"Windows","install_path":{}}}}}"#, j(&w.dir("games/Heroic"))));
    write(&heroic.join("GamesConfig/Oak.json"), r#"{"Oak":{"wineCrossoverBottle":"Games","wineVersion":{"type":"crossover"}}}"#);
    let bottle = support.join("CrossOver/Bottles/Games/drive_c/users/crossover");
    fs::create_dir_all(bottle.join("AppData/Roaming")).unwrap();

    let got = Look { folders: &w.folders, applications: vec![apps, w.root.join("none")] }.find_all();
    assert!(got.found.problems.is_empty());
    let mut list: Vec<String> = got.found.games.iter().map(|g| format!("{}={}", g.key(), g.name)).collect();
    list.sort();
    assert_eq!(
        list,
        ["AppStore:com.maker.Puzzle=Puzzle", "BattleNet:farm_1=Blizz Farm", "Epic:Fern=Epic Farm", "Epic:Oak=Heroic Farm", "Gog:11=Gog Farm", "Itch:77=Itch Farm", "Steam:100=Space Farm"]
    );
    let oak = got.found.games.iter().find(|g| g.id == "Oak").unwrap();
    assert_eq!(oak.folders.as_ref().unwrap().get(Anchor::Roaming), Some(bottle.join("AppData/Roaming").as_path()));
}

#[test]
fn works_with_no_stores_at_all() {
    let w = World::mac();
    let got = Look { folders: &w.folders, applications: vec![] }.find_all();
    assert!(got.found.games.is_empty() && got.found.problems.is_empty() && got.steam.is_none());
}

/// On a real Mac, a setting that was taken away must stay away, and a restored one must come back.
#[cfg(target_os = "macos")]
#[test]
fn the_mac_forgets_old_preferences() {
    use std::process::Command;
    let name = format!("com.gamemanager.test{}", std::process::id());
    let run = |args: &[&str]| Command::new("defaults").args(args).output().unwrap();
    let file = std::env::home_dir().unwrap().join("Library/Preferences").join(format!("{name}.plist"));
    let wait = |there: bool| (0..100).any(|_| { std::thread::sleep(std::time::Duration::from_millis(100)); file.exists() == there });
    // More than once, because a helper that is slow to close only shows now and then.
    // Not too often, because macOS waits ten seconds before it starts one again that has only just started.
    let results: Vec<(bool, String)> = (0..3)
        .map(|n| {
            let volume = n.to_string();
            run(&["write", &name, "volume", &volume]);
            assert!(wait(true));
            let saved = fs::read(&file).unwrap();
            fs::remove_file(&file).unwrap();
            gm_mac::after_change(std::slice::from_ref(&file));
            let gone = !run(&["read", &name, "volume"]).status.success();
            fs::write(&file, saved).unwrap();
            gm_mac::after_change(std::slice::from_ref(&file));
            let got = run(&["read", &name, "volume"]);
            run(&["delete", &name]);
            let _ = fs::remove_file(&file);
            gm_mac::after_change(std::slice::from_ref(&file));
            (gone, String::from_utf8_lossy(&got.stdout).trim().to_string())
        })
        .collect();
    let right: Vec<_> = (0..3).map(|n| (true, n.to_string())).collect();
    assert_eq!(results, right, "whether the old setting was gone, and the restored one");
}
