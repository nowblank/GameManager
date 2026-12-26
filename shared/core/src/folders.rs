//! The starting folders that every game location is measured from.

use crate::{System, names};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Anchor {
    // Windows, or the small Windows that Proton and Wine make for a game on Linux.
    Home,
    Roaming,
    Local,
    LocalLow,
    Documents,
    SavedGames,
    ProgramData,
    Public,
    /// The folder the game itself is installed in.
    Install,
    /// The Steam folder, used only for userdata/(user)/(game).
    Steam,
    // Linux and Mac.
    UserHome,
    UserDocuments,
    /// `~/.config`, on Linux and for some games on a Mac.
    UserConfig,
    /// `~/.local/share`, on Linux and for some games on a Mac.
    UserData,
    /// `~/Library` on a Mac.
    UserLibrary,
    /// Anywhere else on a drive. Only for places the user added to a game by hand, and only inside those.
    Added,
}

impl Anchor {
    /// True for the folders that only Windows has.
    pub fn is_windows(self) -> bool {
        use Anchor::*;
        matches!(self, Home | Roaming | Local | LocalLow | Documents | SavedGames | ProgramData | Public)
    }

    pub fn is_game_folder(self) -> bool {
        matches!(self, Anchor::Install | Anchor::Steam)
    }
}

/// A place written as "starting folder + the rest", so a backup or an exported save still points to the right
/// place when the user name or the install folder is different.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPath {
    pub anchor: Anchor,
    /// Always written with "/" between names.
    pub relative: String,
}

impl DataPath {
    pub fn new(anchor: Anchor, relative: impl Into<String>) -> Self {
        DataPath { anchor, relative: relative.into() }
    }

    pub fn steps(&self) -> Vec<&str> {
        self.relative.split('/').collect()
    }

    pub fn name(&self) -> &str {
        self.relative.rsplit('/').next().unwrap_or("")
    }

    pub fn is_plain(&self, windows_names: bool) -> bool {
        self.steps().iter().all(|s| names::is_plain_name(s, windows_names))
    }
}

/// Where this computer, or one game's own little Windows, keeps things.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folders {
    pub at: BTreeMap<Anchor, PathBuf>,
    /// The name of the user inside Windows, or inside Proton and Wine.
    pub windows_user: String,
    pub user: String,
    /// Other folders that must never be touched as a whole.
    pub protected: Vec<PathBuf>,
}

impl Folders {
    pub fn get(&self, anchor: Anchor) -> Option<&Path> {
        self.at.get(&anchor).map(PathBuf::as_path)
    }

    pub fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.at.values().chain(&self.protected)
    }

    /// The systems whose locations make sense with these folders.
    pub fn systems(&self) -> Vec<System> {
        let mut out = vec![];
        if self.at.keys().any(|a| a.is_windows()) {
            out.push(System::Windows);
        }
        if self.at.contains_key(&Anchor::UserHome) {
            out.push(if self.at.contains_key(&Anchor::UserLibrary) { System::Mac } else { System::Linux });
        }
        out
    }

    /// These folders and another set together, for a game that may have been used both ways.
    pub fn with(mut self, other: &Folders) -> Folders {
        for (a, p) in &other.at {
            self.at.entry(*a).or_insert_with(|| p.clone());
        }
        for (mine, theirs) in [(&mut self.windows_user, &other.windows_user), (&mut self.user, &other.user)] {
            if mine.is_empty() {
                mine.clone_from(theirs);
            }
        }
        self.protected.extend(other.protected.iter().cloned());
        self
    }

    /// The Windows that Proton or Wine made for a game. `prefix` is the folder that holds `drive_c`.
    ///
    /// Wine can link Documents and the like to the real folders outside. Such a link is followed once, here, and
    /// left out when it leads to the whole home folder or further up.
    pub fn from_wine(prefix: &Path, real: &Folders) -> Option<Folders> {
        let drive = names::existing_folder(&prefix.join("drive_c"))?;
        let user = wine_user(&drive, &real.user)?;
        let home = drive.join("users").join(&user);
        let mut out = Folders { windows_user: user, ..Folders::default() };
        let mut add = |anchor: Anchor, tries: &[&str], base: &Path| {
            for t in tries {
                let Some(full) = names::existing_folder(&base.join(t)) else { continue };
                let holds_home = real.get(Anchor::UserHome).is_some_and(|h| names::is_same_or_inside(h, &full, names::HOST_FOLDS));
                if !holds_home && full.parent().is_some() {
                    out.at.insert(anchor, full);
                    return;
                }
            }
        };
        add(Anchor::Home, &[""], &home);
        add(Anchor::Roaming, &["AppData/Roaming", "Application Data"], &home);
        add(Anchor::Local, &["AppData/Local", "Local Settings/Application Data"], &home);
        add(Anchor::LocalLow, &["AppData/LocalLow"], &home);
        add(Anchor::Documents, &["Documents", "My Documents"], &home);
        add(Anchor::SavedGames, &["Saved Games"], &home);
        add(Anchor::ProgramData, &["ProgramData"], &drive);
        add(Anchor::Public, &["users/Public"], &drive);
        for p in ["", "users", "windows", "Program Files", "Program Files (x86)"] {
            out.protected.push(names::tidy(&drive.join(p)));
        }
        out.protected.push(home.join("AppData"));
        out.protected.extend(drive.parent().map(Path::to_path_buf));
        out.at.contains_key(&Anchor::Home).then_some(out)
    }
}

/// Proton always calls the user "steamuser". Wine uses the real name.
fn wine_user(drive: &Path, real: &str) -> Option<String> {
    let users = drive.join("users");
    let mut found: Vec<String> = std::fs::read_dir(&users)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.eq_ignore_ascii_case("Public"))
        .collect();
    found.sort();
    for name in ["steamuser", real] {
        if found.iter().any(|f| f == name) {
            return Some(name.to_owned());
        }
    }
    // Several others and no way to tell them apart: better not to guess.
    if found.len() == 1 { found.pop() } else { None }
}

/// Everything needed to turn a [`DataPath`] into a real place for one game.
#[derive(Clone, Debug)]
pub struct Roots {
    pub folders: Folders,
    pub install: Option<PathBuf>,
    pub steam: Option<PathBuf>,
    /// The computer's own folders, which stay protected even when the game has its own set.
    pub computer: Folders,
}

impl Roots {
    pub fn get(&self, anchor: Anchor) -> Option<&Path> {
        match anchor {
            Anchor::Install => self.install.as_deref(),
            Anchor::Steam => self.steam.as_deref(),
            _ => self.folders.get(anchor),
        }
    }

    /// Every starting folder that this computer has for the game.
    pub fn known(&self) -> impl Iterator<Item = (Anchor, &PathBuf)> {
        let game = [(Anchor::Install, &self.install), (Anchor::Steam, &self.steam)];
        self.folders.at.iter().map(|(a, p)| (*a, p)).chain(game.into_iter().filter_map(|(a, p)| Some((a, p.as_ref()?))))
    }

    /// True when the game sees this place the way Windows does, where "Save" and "save" are the same.
    pub fn ignores_case(&self, anchor: Anchor) -> bool {
        names::HOST_FOLDS || anchor.is_windows() || (anchor == Anchor::Install && self.folders.systems().contains(&System::Windows))
    }

    /// True when names have to follow the rules of Windows.
    pub fn windows_names(&self, anchor: Anchor) -> bool {
        cfg!(windows) || anchor.is_windows()
    }

    pub fn is_plain(&self, path: &DataPath) -> bool {
        path.is_plain(self.windows_names(path.anchor))
    }

    /// The real place, or `None` when the starting folder isn't on this computer or the path isn't a plain one.
    pub fn resolve(&self, path: &DataPath) -> Option<PathBuf> {
        if path.anchor == Anchor::Added {
            return if self.is_plain(path) { names::from_drive_steps(&path.steps()) } else { None };
        }
        let root = self.get(path.anchor)?;
        if !self.is_plain(path) {
            return None;
        }
        let ignore_case = self.ignores_case(path.anchor) && !names::HOST_FOLDS;
        let mut at = names::tidy(root);
        for step in path.steps() {
            let next = at.join(step);
            // Inside Proton, "save.dat" has to land on an existing "Save.dat" instead of beside it.
            at = if ignore_case && std::fs::symlink_metadata(&next).is_err() { other_spelling(&at, step).unwrap_or(next) } else { next };
        }
        Some(at)
    }

    /// Writes a real place as starting folder + the rest.
    pub fn data_path(&self, anchor: Anchor, full: &Path) -> Option<DataPath> {
        let steps = match anchor {
            Anchor::Added => names::drive_steps(full)?,
            _ => names::steps_below(self.get(anchor)?, full, names::HOST_FOLDS)?,
        };
        (!steps.is_empty()).then(|| DataPath::new(anchor, steps.join("/")))
    }
}

fn other_spelling(folder: &Path, name: &str) -> Option<PathBuf> {
    let want = names::fold(name);
    let mut hits: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| names::fold(n) == want))
        .map(|e| e.path())
        .collect();
    hits.sort();
    hits.into_iter().next()
}
