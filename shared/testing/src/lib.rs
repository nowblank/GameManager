//! A made-up computer in a temporary folder. Nothing outside that folder is ever used.

use gm_core::added::{AddedPlace, Label};
use gm_core::backup::{Backup, BackupStore, Reason};
use gm_core::catalog::{Catalog, GameData, Location, When};
use gm_core::changer::{Changer, Trouble};
use gm_core::file_ops::{self, FileOps};
use gm_core::folders::{Anchor, Folders};
use gm_core::names;
use gm_core::registry::MemoryRegistry;
use gm_core::running::{Program, Programs, RunningPrograms};
use gm_core::scan::{Group, Kind, Scan, Scanner};
use gm_core::stores::{Game, Store};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

pub struct World {
    pub root: PathBuf,
    pub folders: Folders,
    pub registry: MemoryRegistry,
    pub ops: FaultyOps,
    pub app: PathBuf,
    pub steam: PathBuf,
    pub backups: BackupStore,
    pub programs: Arc<Mutex<Vec<Program>>>,
    /// The list of running programs can't be read.
    pub blind: Arc<AtomicBool>,
    pub game: Game,
    /// Places the user added to the game.
    pub added: Vec<AddedPlace>,
    _temp: tempfile::TempDir,
}

fn made(path: PathBuf) -> PathBuf {
    fs::create_dir_all(&path).unwrap();
    path
}

impl World {
    fn new(fill: impl FnOnce(&Path, &mut Folders)) -> World {
        let temp = tempfile::Builder::new().prefix("gm-test-").tempdir().unwrap();
        // The temporary folder can be behind a link or have a short name, and this app never works through those.
        let root = names::real_path(temp.path()).unwrap();
        let mut folders = Folders { user: "tester".into(), ..Folders::default() };
        fill(&root, &mut folders);
        for p in folders.all() {
            fs::create_dir_all(p).unwrap();
        }
        let steam = made(root.join("Program Files").join("Steam"));
        let install = made(steam.join("steamapps").join("common").join("Space Farm"));
        let app = made(folders.get(Anchor::Local).or(folders.get(Anchor::UserLibrary)).or(folders.get(Anchor::UserData)).unwrap().join("GameManager"));
        World {
            backups: BackupStore::new(app.join("Backups")),
            game: Game { steam: Some(steam.clone()), ..Game::new(Store::Steam, "100", "Space Farm", Some(install)) },
            registry: MemoryRegistry::default(),
            ops: FaultyOps::default(),
            programs: Arc::default(),
            blind: Arc::default(),
            added: vec![],
            root,
            folders,
            app,
            steam,
            _temp: temp,
        }
    }

    /// Laid out like a Windows computer.
    pub fn windows() -> World {
        World::new(|root, f| {
            let home = root.join("Users").join("Tester");
            let data = home.join("AppData");
            f.windows_user = "Tester".into();
            f.at = BTreeMap::from([
                (Anchor::Roaming, data.join("Roaming")),
                (Anchor::Local, data.join("Local")),
                (Anchor::LocalLow, data.join("LocalLow")),
                (Anchor::Documents, home.join("Documents")),
                (Anchor::SavedGames, home.join("Saved Games")),
                (Anchor::ProgramData, root.join("ProgramData")),
                (Anchor::Public, root.join("Users").join("Public")),
                (Anchor::Home, home),
            ]);
            f.protected = vec![root.join("Windows"), root.join("Program Files")];
        })
    }

    pub fn linux() -> World {
        World::new(|root, f| {
            let home = root.join("home").join("tester");
            f.at = BTreeMap::from([
                (Anchor::UserConfig, home.join(".config")),
                (Anchor::UserData, home.join(".local").join("share")),
                (Anchor::UserDocuments, home.join("Documents")),
                (Anchor::UserHome, home),
            ]);
        })
    }

    pub fn mac() -> World {
        World::new(|root, f| {
            let home = root.join("Users").join("tester");
            f.at = BTreeMap::from([
                (Anchor::UserLibrary, home.join("Library")),
                (Anchor::UserConfig, home.join(".config")),
                (Anchor::UserData, home.join(".local").join("share")),
                (Anchor::UserDocuments, home.join("Documents")),
                (Anchor::UserHome, home),
            ]);
        })
    }

    /// Gives the game a Windows of its own, the way Proton does, and makes it a Windows-only game.
    pub fn with_proton(mut self) -> World {
        let prefix = self.steam.join("steamapps").join("compatdata").join("100").join("pfx");
        let home = prefix.join("drive_c").join("users").join("steamuser");
        for p in ["AppData/Roaming", "AppData/Local", "AppData/LocalLow", "Documents", "Saved Games"] {
            fs::create_dir_all(home.join(p)).unwrap();
        }
        fs::create_dir_all(prefix.join("drive_c").join("ProgramData")).unwrap();
        fs::create_dir_all(prefix.join("drive_c").join("users").join("Public")).unwrap();
        self.game.folders = Some(Folders::from_wine(&prefix, &self.folders).unwrap());
        self
    }

    pub fn path(&self, anchor: Anchor, below: &str) -> PathBuf {
        let base = match anchor {
            Anchor::Install => self.game.install.as_deref(),
            Anchor::Steam => Some(self.steam.as_path()),
            a => self.game.folders.as_ref().unwrap_or(&self.folders).get(a),
        };
        let mut p = base.unwrap().to_path_buf();
        p.extend(below.split('/').filter(|s| !s.is_empty()));
        p
    }

    pub fn file(&self, anchor: Anchor, below: &str, text: &str) -> PathBuf {
        let p = self.path(anchor, below);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        p
    }

    pub fn dir(&self, below: &str) -> PathBuf {
        let mut p = self.root.clone();
        p.extend(below.split('/'));
        made(p)
    }

    /// Adds a place to the game the way the window does, or says why it may not be.
    pub fn add(&mut self, path: &Path, label: Label) -> Result<(), String> {
        let guard = self.scanner(&[]).guard(&self.game);
        let look = gm_core::added::look(path, &guard)?;
        self.added.push(AddedPlace { path: look.path, label, removed: false });
        Ok(())
    }

    pub fn scanner(&self, games: &[&GameData]) -> Scanner {
        Scanner {
            catalog: Arc::new(Catalog::new(games.iter().map(|g| (*g).clone()).collect(), &BTreeMap::new())),
            computer: self.folders.clone(),
            steam: Some(self.steam.clone()),
            data_dir: self.app.clone(),
            installed: vec![self.game.clone()],
            installed_names: HashSet::new(),
            added: BTreeMap::from([(self.game.key(), self.added.clone())]),
        }
    }

    pub fn scan(&self, data: &GameData) -> Scan {
        self.scanner(&[data]).scan(&self.game, data, &self.registry)
    }

    pub fn running(&self) -> impl RunningPrograms + use<> {
        let (list, blind) = (self.programs.clone(), self.blind.clone());
        Programs(move || if blind.load(SeqCst) { Err(io::Error::other("no list")) } else { Ok(list.lock().unwrap().clone()) })
    }

    pub fn with_changer<T>(&self, f: impl FnOnce(&Changer) -> T) -> T {
        let running = self.running();
        f(&Changer { backups: &self.backups, registry: &self.registry, ops: &self.ops, running: &running, after: |_| {} })
    }

    pub fn clear(&self, data: &GameData, scan: &Scan, chosen: &[Group], reason: Reason) -> Result<Backup, Trouble> {
        let guard = self.scanner(&[data]).guard(&self.game);
        self.with_changer(|c| c.clear(&self.game, scan, chosen, &guard, reason))
    }

    pub fn reset(&self, data: &GameData) -> Result<Backup, Trouble> {
        let scan = self.scan(data);
        let chosen: Vec<Group> = scan.settings().cloned().collect();
        self.clear(data, &scan, &chosen, Reason::ResetSettings)
    }

    pub fn clear_all(&self, data: &GameData) -> Result<Backup, Trouble> {
        let scan = self.scan(data);
        self.clear(data, &scan, &scan.groups, Reason::ClearEverything)
    }

    pub fn restore(&self, backup: &Backup, data: &GameData) -> Result<Backup, Trouble> {
        let guard = self.scanner(&[data]).guard(&self.game);
        self.with_changer(|c| c.restore(&self.game, backup, &guard))
    }

    /// Every file outside the app's own folder, with its text, to prove that nothing changed.
    pub fn snapshot(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut waiting = vec![self.root.clone()];
        while let Some(d) = waiting.pop() {
            for e in fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p == self.app {
                    continue;
                }
                let t = e.file_type().unwrap();
                if t.is_dir() {
                    waiting.push(p);
                } else if t.is_file() {
                    let below = p.strip_prefix(&self.root).unwrap().to_string_lossy().replace('\\', "/");
                    out.insert(below, String::from_utf8_lossy(&fs::read(&p).unwrap()).into_owned());
                }
            }
        }
        out
    }
}

/// A location: `l("<winAppData>/x", "settings")`, with the stores it applies to after a colon, as in "save:steam,gog".
/// A system can be named the same way.
pub fn l(path: &str, tags: &str) -> Location {
    let (tags, stores) = tags.split_once(':').unwrap_or((tags, ""));
    let when = stores
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| match s {
            "windows" => When { system: Some(gm_core::System::Windows), store: None },
            "linux" => When { system: Some(gm_core::System::Linux), store: None },
            "mac" => When { system: Some(gm_core::System::Mac), store: None },
            s => When { system: None, store: Some(s.into()) },
        })
        .collect();
    Location { path: path.into(), settings: tags.contains("settings"), save: tags.contains("save"), when }
}

pub fn data(files: &[Location]) -> GameData {
    GameData { name: "Space Farm".into(), files: files.to_vec(), steam: vec![100], ..GameData::default() }
}

pub fn kind_of(scan: &Scan, file: &Path) -> Option<Kind> {
    scan.groups.iter().find(|g| g.files.iter().any(|f| f.full == file)).map(|g| g.kind)
}

/// Leaves the note that the itch app leaves inside a game it installed.
pub fn itch_note(game: &Path, id: u32, title: &str, kind: &str) {
    let file = made(game.join(".itch")).join("receipt.json.gz");
    let mut gz = flate2::write::GzEncoder::new(fs::File::create(file).unwrap(), flate2::Compression::fast());
    let text = format!(r#"{{"game":{{"id":{id},"title":"{title}","classification":"{kind}"}},"files":["farm.exe"]}}"#);
    io::Write::write_all(&mut gz, text.as_bytes()).unwrap();
    gz.finish().unwrap();
}

/// Makes a link to a folder. Windows only allows junctions without special rights, and those matter just as much here.
pub fn link(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(target, link).is_err() {
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    }
    assert!(names::is_link(&fs::symlink_metadata(link).unwrap()));
}

type Hook = Mutex<Option<Box<dyn FnOnce() + Send>>>;

/// Real file work that can be told to fail at a chosen moment. The numbers count from 1, and 0 means never.
#[derive(Default)]
pub struct FaultyOps {
    pub fail_delete: AtomicUsize,
    pub fail_move: AtomicUsize,
    pub fail_copy: AtomicUsize,
    pub denied: std::sync::atomic::AtomicBool,
    /// Pretend that this many bytes are free. 0 asks the real drive.
    pub free: AtomicU64,
    /// Runs once, just before the first deletion or the first copy.
    pub before_delete: Hook,
    pub before_copy: Hook,
    counts: [AtomicUsize; 3],
}

impl FaultyOps {
    fn step(&self, which: usize, fail: &AtomicUsize) -> io::Result<()> {
        if self.counts[which].fetch_add(1, SeqCst) + 1 != fail.load(SeqCst) {
            return Ok(());
        }
        Err(if self.denied.load(SeqCst) { io::ErrorKind::PermissionDenied.into() } else { io::Error::other("made-up failure") })
    }

    pub fn start_counting(&self) {
        self.counts.iter().for_each(|c| c.store(0, SeqCst));
    }
}

struct Plain;

impl FileOps for Plain {
    fn in_use(&self, files: &[PathBuf]) -> Option<PathBuf> {
        file_ops::in_use(files)
    }
}

fn run(hook: &Hook) {
    let f = hook.lock().unwrap().take();
    if let Some(f) = f {
        f();
    }
}

impl FileOps for FaultyOps {
    fn copy_checked(&self, from: &Path, to: &Path) -> io::Result<String> {
        self.step(0, &self.fail_copy)?;
        run(&self.before_copy);
        Plain.copy_checked(from, to)
    }

    fn delete(&self, path: &Path) -> io::Result<()> {
        run(&self.before_delete);
        self.step(1, &self.fail_delete)?;
        Plain.delete(path)
    }

    fn move_into(&self, temp: &Path, target: &Path) -> io::Result<()> {
        self.step(2, &self.fail_move)?;
        Plain.move_into(temp, target)
    }

    fn free_space(&self, folder: &Path) -> u64 {
        match self.free.load(SeqCst) {
            0 => Plain.free_space(folder),
            n => n,
        }
    }

    fn in_use(&self, files: &[PathBuf]) -> Option<PathBuf> {
        Plain.in_use(files)
    }
}
