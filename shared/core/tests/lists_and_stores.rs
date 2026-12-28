//! Reading the location list, matching games to it, and the stores' own files.

use gm_core::System;
use gm_core::catalog::{Catalog, GameData, MatchKind};
use gm_core::list_store::{Answer, ListStore, Web};
use gm_core::manifest;
use gm_core::stores::{self, Game, Store, heroic::Wine};
use gm_testing::World;
use std::fs;
use std::io;
use std::sync::{Arc, Mutex};

const LIST: &str = r#"---
Space Farm:
  cloud: { steam: true, epic: false }
  files:
    <base>/save:
      tags: [save]
      when:
        - os: linux
    <base>/dos.cfg:
      tags: [config]
      when: [{ os: dos }]
    <winAppData>/Space Farm:
      tags: [config, save]
      when:
        - os: windows
          store: steam
        - os: windows
          store: epic
    <winDocuments>/Farm:
      tags: [config]
    <winDocuments>/Farm 2: {}
    <winDocuments>/Farm 3:
      tags: [config, somethingNew]
  id: { gogExtra: [7, 8], steamExtra: [101], lutris: space-farm }
  installDir: { SpaceFarm: {} }
  launch: { "<base>/x.exe": [{ when: [{ bit: 64 }] }] }
  registry:
    HKEY_CURRENT_USER/Software/Maker/Farm:
      tags: [config]
  steam: { id: 100 }
  somethingNew: [1, { a: 2 }]
Prey (2006): {}
Prey (2017): {}
Old Name:
  alias: Space Farm
"#;

#[test]
fn reads_the_location_list() {
    let r = manifest::parse(LIST).unwrap();
    assert_eq!(r.games.len(), 3);
    let g = &r.games[0];
    let short: Vec<_> = g.files.iter().map(|f| (f.path.as_str(), f.settings, f.save)).collect();
    assert_eq!(
        short,
        [
            ("<base>/save", false, true),
            ("<winAppData>/Space Farm", true, true),
            ("<winDocuments>/Farm", true, false),
            ("<winDocuments>/Farm 2", false, false),
            ("<winDocuments>/Farm 3", false, false),
        ]
    );
    assert!(g.files[0].applies(System::Linux, Store::Gog) && !g.files[0].applies(System::Windows, Store::Gog));
    assert!(g.files[1].applies(System::Windows, Store::Epic) && !g.files[1].applies(System::Windows, Store::Gog) && !g.files[1].applies(System::Mac, Store::Epic));
    assert_eq!((g.steam.as_slice(), g.gog.as_slice(), g.cloud.as_slice()), ([101, 100].as_slice(), [7, 8].as_slice(), ["steam".to_owned()].as_slice()));

    let c = Catalog::new(r.games, &r.aliases);
    let find = |s, id: &str, name: &str, dir: Option<&str>| c.find(&Game::new(s, id, name, dir.map(Into::into))).map(|(d, k)| (d.name.clone(), k));
    let farm = |k| Some(("Space Farm".to_owned(), k));
    assert_eq!(find(Store::Steam, "101", "?", None), farm(MatchKind::ById));
    assert_eq!(find(Store::Gog, "8", "?", None), farm(MatchKind::ById));
    assert_eq!(find(Store::Epic, "x", "SPACE FARM™", None), farm(MatchKind::ByName));
    assert_eq!(find(Store::Epic, "x", "Old name", None), farm(MatchKind::ByName));
    assert_eq!(find(Store::Epic, "x", "Unknown", Some("/games/SpaceFarm")), farm(MatchKind::ByName));
    assert_eq!(find(Store::Other, "x", "Unknown", Some("/Applications/SpaceFarm.app")), farm(MatchKind::ByName));
    assert_eq!(find(Store::Epic, "x", "Prey", None), None); // Two games share the title, so it isn't guessed.
    assert_eq!(find(Store::Epic, "x", "Prey (2017)", None).unwrap().0, "Prey (2017)");
    // What a store adds for a bigger box is taken off, but a remake can be a game of its own.
    for same in ["Space Farm™ Digital Deluxe Edition", "Space Farm - Game of the Year Edition", "Space Farm (Windows)", "Space Farm: Ultimate Edition for Windows 10", "SPACE FARM GOTY"] {
        assert_eq!(find(Store::Xbox, "x", same, None), farm(MatchKind::ByName), "{same}");
    }
    for other in ["Space Farm Remastered", "Space Farm: Definitive Edition", "Space Farm 2", "Prey Deluxe Edition", "Deluxe Edition", "Edition", "Old name (Windows)", "Old name Gold Edition"] {
        assert_eq!(find(Store::Xbox, "x", other, None), None, "{other}");
    }
    // The edition that has an entry of its own wins over the game it's based on.
    let two = Catalog::new(["Tank Farm", "Tank Farm: Ultimate Edition"].map(|n| GameData { name: n.into(), ..GameData::default() }).into(), &Default::default());
    let found = two.find(&Game::new(Store::Xbox, "x", "Tank Farm: Ultimate Edition for Windows 10", None)).unwrap().0;
    assert_eq!(found.name, "Tank Farm: Ultimate Edition");
    assert_eq!(c.search("ace far", 40).iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Space Farm"]);
    assert_eq!(c.by_exact_name("Prey (2006)").unwrap().wiki_url(), "https://www.pcgamingwiki.com/wiki/Prey_%282006%29");
}

#[test]
fn a_cut_off_list_is_an_error() {
    for text in ["", "just text", "- a\n- b", &LIST[..LIST.len() / 2], "a: { files: { b: "] {
        let r = manifest::parse(text);
        assert!(r.is_err() || r.unwrap().games.len() < 1000, "{text}");
    }
}

struct FakeWeb(Arc<Mutex<(String, usize)>>);

impl Web for FakeWeb {
    fn get(&self, tag: Option<&str>) -> io::Result<Answer> {
        let mut s = self.0.lock().unwrap();
        s.1 += 1;
        if tag == Some("\"v1\"") && s.0.len() > 100 {
            return Ok(Answer::Unchanged);
        }
        Ok(Answer::New { text: s.0.clone(), tag: Some("\"v1\"".into()) })
    }
}

#[test]
fn downloads_once_then_only_asks_for_changes_and_never_keeps_a_broken_list() {
    let w = World::windows();
    let mut text = LIST.to_owned();
    for i in 0..1200 {
        text += &format!("Game {i}: {{}}\n");
    }
    let state = Arc::new(Mutex::new((text, 0)));
    let store = ListStore::new(w.app.join("List"), Box::new(FakeWeb(state.clone())));
    assert!(store.load().is_none() && store.last_checked().is_none());
    assert_eq!(store.refresh().unwrap().unwrap().games.len(), 1203);
    assert!(store.refresh().unwrap().is_none());
    let loaded = store.load().unwrap();
    assert_eq!(loaded.games, Catalog::new(manifest::parse(&state.lock().unwrap().0).unwrap().games, &Default::default()).games);
    state.lock().unwrap().0 = "Only: {}".into();
    assert!(store.refresh().is_err());
    assert_eq!(store.load().unwrap().games.len(), 1203);
    assert_eq!(state.lock().unwrap().1, 3);

    // A connection that drops twice is tried again.
    struct Shaky(std::sync::atomic::AtomicUsize);
    impl Web for Shaky {
        fn get(&self, _: Option<&str>) -> io::Result<Answer> {
            match self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                2 => Ok(Answer::New { text: (0..1000).map(|i| format!("Game {i}: {{}}\n")).collect(), tag: None }),
                _ => Err(io::Error::other("dropped")),
            }
        }
    }
    let shaky = ListStore::new(w.app.join("Other"), Box::new(Shaky(Default::default()))).impatient();
    assert!(shaky.refresh().unwrap().is_some());
    fs::write(w.app.join("List").join("places.json.gz"), "broken").unwrap();
    assert!(store.load().is_none());
}

#[test]
fn reads_steam_libraries() {
    let w = World::windows();
    let lib = w.dir("D/SteamLibrary");
    w.dir("D/SteamLibrary/steamapps/common/Moon Farm");
    w.dir("D/SteamLibrary/steamapps/common/Proton 10.0");
    let q = |p: &std::path::Path| p.to_string_lossy().replace('\\', "\\\\");
    let put = |dir: &std::path::Path, name: &str, text: String| fs::write(dir.join("steamapps").join(name), text).unwrap();
    put(&w.steam, "libraryfolders.vdf", format!("\"libraryfolders\"\n{{\n \"0\" {{ \"path\" \"{}\" }}\n \"1\" {{ \"path\" \"{}\" \"apps\" {{ \"200\" \"5\" }} }}\n \"2\" {{ \"path\" \"/not/there\" }} }}", q(&w.steam), q(&lib)));
    let app = |id: &str, name: &str, dir: &str| format!("\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"installdir\" \"{dir}\" }}");
    put(&w.steam, "appmanifest_100.acf", app("100", "Space Farm", "Space Farm"));
    put(&lib, "appmanifest_200.acf", app("200", "Moon \\\"Farm\\\"", "Moon Farm"));
    put(&lib, "appmanifest_201.acf", app("201", "Bad", "../.."));
    put(&lib, "appmanifest_202.acf", "\"AppState\" {{{ broken".into());
    put(&lib, "appmanifest_3658110.acf", app("3658110", "Proton 10.0", "Proton 10.0"));
    put(&lib, "appmanifest_203.acf", app("203", "Removed", "Gone"));
    let got: Vec<_> = stores::steam::apps(&w.steam).unwrap().into_iter().map(|a| (a.id, a.name)).collect();
    assert_eq!(got, [("100".into(), "Space Farm".into()), ("200".into(), "Moon \"Farm\"".to_owned())]);
}

#[test]
fn reads_both_epic_launchers() {
    let w = World::windows();
    let items = w.dir("items");
    let j = |s: &std::path::Path| serde_json::to_string(s).unwrap();
    fs::write(items.join("a.item"), format!(r#"{{"AppName":"Fern","DisplayName":"Epic Farm","InstallLocation":{},"AppCategories":["public","games"],"MainGameAppName":"Fern"}}"#, j(&w.dir("D/EpicFarm")))).unwrap();
    fs::write(items.join("b.item"), format!(r#"{{"AppName":"UE","DisplayName":"Unreal Engine","InstallLocation":{},"AppCategories":["public","engines"]}}"#, j(&w.dir("D/UE")))).unwrap();
    fs::write(items.join("c.item"), "not json").unwrap();
    fs::write(items.join("d.item"), format!(r#"{{"AppName":"Dlc","DisplayName":"Hats","InstallLocation":{},"AppCategories":["games"],"MainGameAppName":"Fern"}}"#, j(&w.dir("D/EpicFarm")))).unwrap();
    let got: Vec<_> = stores::epic::older_launcher(&items).unwrap().into_iter().map(|g| (g.id, g.name)).collect();
    assert_eq!(got, [("Fern".to_owned(), "Epic Farm".to_owned())]);

    let new = w.dir("eglv2");
    fs::create_dir_all(new.join("cache/prod")).unwrap();
    fs::write(new.join("cache/prod/catalog-cache.json"), r#"{"items":{"i1":{"item":{"id":"i1","title":"Nova Lands"}},"i2":null}}"#).unwrap();
    let (a, b, c) = (w.dir("G/Nova"), w.dir("G/Gone"), w.dir("G/Half"));
    let line = |id: &str, item: &str, art: &str, dir: &std::path::Path, more: &str| {
        format!(r#"{{"installationId":"{id}","itemId":"{item}","artifactId":"{art}","dir":{},"complete":true{more}}}"#, j(dir))
    };
    let log = [
        r#"{"version":1,"writtenAt":"2026-10-14T16:28:27Z","entries":0}"#.to_owned(),
        line("A", "i1", "487b", &a, ""),
        line("B", "i9", "99", &b, ""),
        r#"{"installationId":"B","deleted":true}"#.into(),
        line("C", "i9", "77", &c, "").replace("true", "false"),
        line("D", "i9", "88", &a, r#","parentInstallationId":"A""#),
        "garbage".into(),
    ];
    fs::write(new.join("installations.jsonl"), log.join("\n")).unwrap();
    let got = stores::epic::new_launcher(&new).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].0.id.as_str(), got[0].0.name.as_str()), ("487b", "Nova Lands"));
    assert!(got[0].1.ends_with("compat/compatdata/487b/pfx"));
    assert!(stores::epic::new_launcher(&items).unwrap().is_empty());
}

#[test]
fn reads_heroic() {
    let w = World::linux();
    let h = w.dir("heroic");
    let j = |s: &std::path::Path| serde_json::to_string(s).unwrap();
    let put = |name: &str, text: String| {
        let p = h.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    let prefix = w.dir("prefixes/Gog Farm");
    w.dir("prefixes/Gog Farm/pfx/drive_c");
    let native = w.dir("games/Native");
    fs::write(native.join("goggame-12.info"), r#"{"gameId":"12","rootGameId":"12","name":"Native Farm"}"#).unwrap();
    put("store_cache/gog_library.json", r#"{"games":[{"app_name":"11","title":"Gog Farm"}]}"#.into());
    put("gog_store/installed.json", format!(
        r#"{{"installed":[{{"appName":"11","platform":"windows","install_path":{},"is_dlc":false}},{{"appName":"12","platform":"linux","install_path":{}}},{{"appName":"13","platform":"linux","install_path":"/gone"}}]}}"#,
        j(&w.dir("games/Gog")), j(&native)));
    put("legendaryConfig/legendary/installed.json", format!(r#"{{"Fern":{{"app_name":"Fern","title":"Epic Farm","platform":"Windows","install_path":{},"is_dlc":false}}}}"#, j(&w.dir("games/Epic"))));
    put("store_cache/nile_library.json", format!(r#"{{"library":[{{"app_name":"amzn1","title":"Amazon Farm","install":{{"install_path":{},"platform":"Windows"}}}},{{"app_name":"x","title":"Not installed","install":{{}}}}]}}"#, j(&w.dir("games/Amazon"))));
    put("sideload_apps/library.json", format!(r#"{{"games":[{{"app_name":"s1","title":"My Farm","install":{{"platform":"linux","executable":{}}}}}]}}"#, j(&w.dir("games/Mine").join("run.sh"))));
    put("GamesConfig/11.json", format!(r#"{{"11":{{"winePrefix":{},"wineVersion":{{"type":"proton"}}}},"version":"v0"}}"#, j(&prefix)));
    put("GamesConfig/Fern.json", r#"{"Fern":{"wineCrossoverBottle":"Heroic","wineVersion":{"type":"crossover"}}}"#.into());
    let got = stores::heroic::read(&h, &[]);
    let short: Vec<_> = got.iter().map(|g| (g.store, g.id.as_str(), g.name.as_str(), g.is_windows)).collect();
    assert_eq!(
        short,
        [
            (Store::Gog, "11", "Gog Farm", true),
            (Store::Gog, "12", "Native Farm", false),
            (Store::Epic, "Fern", "Epic Farm", true),
            (Store::Amazon, "amzn1", "Amazon Farm", true),
            (Store::Other, "s1", "My Farm", false),
        ]
    );
    assert_eq!(got[0].wine, Some(Wine::Prefix(prefix.join("pfx"))));
    assert_eq!(got[2].wine, Some(Wine::Bottle("Heroic".into())));
    assert_eq!(got[3].wine, None);
    assert!(stores::heroic::read(&w.dir("nothing"), &[]).is_empty());
}
