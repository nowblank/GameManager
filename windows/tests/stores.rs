//! Finds made-up games of every store on a made-up PC.

use gm_core::folders::Anchor;
use gm_core::registry::{RegKey, RegKind, RegValue, Registry};
use gm_testing::{World, itch_note};
use gm_windows::Look;
use std::fs;

const SOFT: &str = "HKEY_LOCAL_MACHINE/SOFTWARE/WOW6432Node";

#[test]
fn finds_games_from_every_store() {
    let w = World::windows();
    let set = |key: String, values: &[(&str, &str)]| values.iter().for_each(|(n, d)| w.registry.set(&key, n, d));
    let dir = |below: &str| w.dir(below).to_string_lossy().into_owned();
    let un = format!("{SOFT}/Microsoft/Windows/CurrentVersion/Uninstall");

    set("HKEY_CURRENT_USER/Software/Valve/Steam".into(), &[("SteamPath", &w.steam.to_string_lossy().replace('\\', "/"))]);
    fs::write(w.steam.join("steamapps/appmanifest_100.acf"), r#""AppState" { "appid" "100" "name" "Space Farm" "installdir" "Space Farm" }"#).unwrap();

    let place = serde_json::to_string(&dir("D/EpicFarm")).unwrap();
    w.file(Anchor::ProgramData, "Epic/EpicGamesLauncher/Data/Manifests/a.item", &format!(r#"{{"AppName":"Fern","DisplayName":"Epic Farm","InstallLocation":{place}}}"#));
    let place = serde_json::to_string(&dir("D/NewEpicFarm")).unwrap();
    w.file(Anchor::Local, "com.epicgames.eglv2/installations.jsonl", &format!(r#"{{"installationId":"1","artifactId":"abc","dir":{place},"complete":true}}"#));

    set(format!("{SOFT}/GOG.com/Games/11"), &[("gameName", "Gog Farm"), ("path", &dir("D/GogFarm"))]);
    set(format!("{SOFT}/GOG.com/Games/12"), &[("gameName", "Gog Farm DLC"), ("path", &dir("D/GogDlc")), ("dependsOn", "11")]);
    set(format!("{SOFT}/GOG.com/Games/13"), &[("gameName", "Removed"), ("path", "/not/there")]);

    set(format!("{SOFT}/Ubisoft/Launcher/Installs/33"), &[("InstallDir", &(dir("D/UbiFarm").replace('\\', "/") + "/"))]);
    set(format!("{SOFT}/Ubisoft/Launcher/Installs/34"), &[("InstallDir", &dir("D/Ubi Moon"))]);
    set(format!("{un}/Uplay Install 33"), &[("DisplayName", "Ubi Farm")]);

    let ea = r#""C:\Program Files\Common Files\EAInstaller\EA Farm\Cleanup.exe" uninstall_game"#;
    set(format!("{un}/{{EA-1}}"), &[("DisplayName", "EA Farm"), ("InstallLocation", &dir("D/EaFarm")), ("UninstallString", ea)]);
    set(format!("{SOFT}/EA Games/Old Farm"), &[("Install Dir", &dir("D/OldFarm")), ("DisplayName", "Old EA Farm")]);

    let blizz = r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=farm_1 --displayname="Blizz Farm""#;
    set(format!("{un}/Diablo"), &[("DisplayName", "Blizz Farm"), ("InstallLocation", &dir("D/BlizzFarm")), ("UninstallString", blizz)]);
    set(format!("{un}/Battle.net"), &[("DisplayName", "Battle.net"), ("InstallLocation", &dir("D/Bnet")), ("UninstallString", &blizz.replace("farm_1", "battle.net"))]);

    let rock = r#""C:\Program Files\Rockstar Games\Launcher\Launcher.exe" -enableFullMode -uninstall=rockfarm"#;
    set(format!("{un}/{{R-1}}"), &[("DisplayName", "Rock Farm"), ("InstallLocation", &dir("D/RockFarm")), ("UninstallString", rock)]);
    set(format!("{un}/{{R-2}}"), &[("DisplayName", "Rockstar Games Launcher"), ("InstallLocation", &dir("D/Rock")), ("UninstallString", rock)]);
    let amazon = r#""C:\Users\Me\AppData\Local\Amazon Games\App\Amazon Game Remover.exe" -m Game -p amzn1.adg.product.ab-12"#;
    // This key really has a slash in its name.
    let values = [("DisplayName", "Prime Farm"), ("InstallLocation", &dir("D/PrimeFarm")), ("UninstallString", amazon)];
    let values = values.map(|(n, d)| RegValue { name: n.into(), kind: RegKind::String, data: d.into() }).into();
    w.registry.write(&un, &RegKey { name: String::new(), values: vec![], keys: vec![RegKey { name: "AmazonGames/Prime Farm".into(), values, keys: vec![] }] }).unwrap();
    let riot = r#""C:\Riot Games\Riot Client\RiotClientServices.exe" --uninstall-product=riot_farm --uninstall-patchline=live"#;
    set(format!("{un}/Riot Game riot_farm.live"), &[("DisplayName", "Riot Farm"), ("InstallLocation", &dir("D/RiotFarm")), ("UninstallString", riot)]);
    set(format!("{un}/Riot Game Riot_Client."), &[("DisplayName", "Riot Client"), ("InstallLocation", &dir("D/Riot")), ("UninstallString", &riot.replace("riot_farm", "Riot_Client"))]);
    itch_note(&w.path(Anchor::Roaming, "itch/apps/itch-farm"), 77, "Itch Farm", "game");
    itch_note(&w.path(Anchor::Roaming, "itch/apps/farm-music"), 78, "Farm Music", "soundtrack");

    set(format!("{un}/WordThing"), &[("DisplayName", "Not a game"), ("InstallLocation", &dir("D/Word"))]);

    let content = w.dir("D/MyXbox/Xbox Farm/Content");
    fs::write(content.join("MicrosoftGame.config"), "\u{feff}<?xml version=\"1.0\"?><Game configVersion=\"1\"><Identity Name=\"Maker.XboxFarm\"/><ShellVisuals DefaultDisplayName=\"Xbox Farm &amp; Co\"></ShellVisuals></Game>").unwrap();
    fs::write(w.dir("D/MyXbox/Odd/Content").join("MicrosoftGame.config"), "<Game><Identity Name=\"Maker.Odd\"/><ShellVisuals DefaultDisplayName=\"ms-resource:Title\"/></Game>").unwrap();
    let mut mark = b"RGBX\x01\0\0\0".to_vec();
    mark.extend("MyXbox\0".encode_utf16().flat_map(u16::to_le_bytes));
    fs::write(w.dir("D").join(".GamingRoot"), mark).unwrap();
    // On this drive the marker is nonsense, so the usual folder is used.
    fs::write(w.dir("E").join(".GamingRoot"), b"RGBX\x01\0\0\0.\0.\0\\\0.\0.\0\0\0").unwrap();
    fs::write(w.dir("E/XboxGames/Second/Content").join("MicrosoftGame.config"), "<broken").unwrap();

    let got = Look { registry: &w.registry, folders: &w.folders, drives: vec![w.dir("D"), w.dir("E")] }.find_all();
    assert!(got.found.problems.is_empty());
    assert_eq!(got.steam.as_deref(), Some(w.steam.as_path()));
    let mut list: Vec<String> = got.found.games.iter().map(|g| format!("{}={}", g.key(), g.name)).collect();
    list.sort();
    assert_eq!(
        list,
        [
            "Amazon:amzn1.adg.product.ab-12=Prime Farm", "BattleNet:farm_1=Blizz Farm", "Ea:Old Farm=Old EA Farm", "Ea:{EA-1}=EA Farm", "Epic:Fern=Epic Farm", "Epic:abc=NewEpicFarm",
            "Gog:11=Gog Farm", "Itch:77=Itch Farm", "Riot:riot_farm=Riot Farm", "Rockstar:rockfarm=Rock Farm", "Steam:100=Space Farm", "Ubisoft:33=Ubi Farm", "Ubisoft:34=Ubi Moon",
            "Xbox:Maker.Odd=Odd", "Xbox:Maker.XboxFarm=Xbox Farm & Co", "Xbox:Second=Second",
        ]
    );
}

#[test]
fn works_with_no_stores_at_all() {
    let w = World::windows();
    let got = Look { registry: &w.registry, folders: &w.folders, drives: vec![] }.find_all();
    assert!(got.found.games.is_empty() && got.found.problems.is_empty() && got.steam.is_none());
}
