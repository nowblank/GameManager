//! Places the user added to a game by hand. They go through the same guard, backup and restore as listed ones,
//! with extra rules, because a person can pick any folder at all.

use crate::folders::{Anchor, DataPath, Roots};
use crate::guard::Guard;
use crate::names;
use crate::scan::{self, Kind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// What the user says is in a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Label {
    Settings,
    Saves,
    Cache,
    /// The user isn't sure, so the app isn't either.
    Unsure,
}

impl Label {
    pub const ALL: [Label; 4] = [Label::Settings, Label::Saves, Label::Cache, Label::Unsure];

    pub fn kind(self) -> Kind {
        match self {
            Label::Settings => Kind::Settings,
            Label::Saves => Kind::Save,
            Label::Cache => Kind::Cache,
            Label::Unsure => Kind::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AddedPlace {
    pub path: PathBuf,
    pub label: Label,
    /// Taken off the game's page. It's still remembered, so that older backups of it can be restored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

/// A look at a place before it's added.
#[derive(Clone, Debug)]
pub struct Look {
    pub path: PathBuf,
    pub is_dir: bool,
    pub files: usize,
    pub size: u64,
    /// The first few files, to recognize the place by.
    pub sample: Vec<String>,
    pub guess: Label,
    pub programs: usize,
    /// Photos, documents and the like, which games rarely keep.
    pub personal: usize,
}

const SAMPLE: usize = 6;

const PERSONAL: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "odt", "ods", "rtf", "jpg", "jpeg", "heic", "raw", "cr2", "nef", "mp4", "mov", "mkv", "avi", "mp3",
    "flac", "m4a", "zip", "rar", "7z", "psd", "kdbx", "pst",
];

fn has_ending(path: &Path, list: &[&str]) -> bool {
    path.extension().is_some_and(|e| list.iter().any(|l| e.eq_ignore_ascii_case(l)))
}

/// Programs and their parts. When a place holds these, a game is probably installed there.
pub fn is_program(path: &Path) -> bool {
    has_ending(path, &["exe", "dll", "so", "dylib", "msi", "sys", "appimage"])
}

/// Turns what the user picked into a place that may be added, or says in plain words why not.
pub fn look(picked: &Path, guard: &Guard) -> Result<Look, String> {
    // Links in the way are followed once, here, so that what the user sees is the real place.
    let path = if cfg!(windows) { names::tidy(picked) } else { fs::canonicalize(picked).unwrap_or_else(|_| names::tidy(picked)) };
    let meta = fs::symlink_metadata(&path).map_err(|_| "it isn't there".to_owned())?;
    if names::is_link(&meta) {
        return Err("it's a link to another place".into());
    }
    if !meta.is_dir() && !meta.is_file() {
        return Err("it isn't a file or a folder".into());
    }
    if let Some(why) = guard.check_added(&path) {
        return Err(why);
    }
    if anchor_for(&path, guard).is_none() {
        return Err("its name has a character this app can't handle safely".into());
    }
    let Some(files) = scan::list_files(&path, meta.is_dir()) else { return Err(scan::FAR_MORE.into()) };
    let sample = files.iter().take(SAMPLE).map(|(p, ..)| p.strip_prefix(&path).ok().filter(|b| !b.as_os_str().is_empty()).unwrap_or(p).display().to_string()).collect();
    Ok(Look {
        is_dir: meta.is_dir(),
        size: files.iter().map(|f| f.1).sum(),
        sample,
        guess: guess(&path),
        programs: files.iter().filter(|f| is_program(&f.0)).count(),
        personal: files.iter().filter(|f| has_ending(&f.0, PERSONAL)).count(),
        files: files.len(),
        path,
    })
}

/// Only a first suggestion. The user has the last word.
fn guess(path: &Path) -> Label {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let lower = names::fold(&name);
    if scan::is_cache_name(&name) {
        Label::Cache
    } else if lower == "saved" {
        Label::Unsure // Unreal keeps settings and saves together in here.
    } else if scan::looks_like_save(Path::new(&*name)) {
        Label::Saves
    } else if ["config", "configs", "settings", "options", "preferences"].contains(&lower.as_str()) || has_ending(path, &["ini", "cfg", "conf"]) {
        Label::Settings
    } else {
        Label::Unsure
    }
}

/// The starting folder to write this place with: the closest known one, or [`Anchor::Added`] when it's outside them all.
pub fn anchor_for(full: &Path, guard: &Guard) -> Option<DataPath> {
    let roots: &Roots = &guard.roots;
    let mut near: Vec<(Anchor, usize)> = roots
        .known()
        .filter(|(_, root)| names::is_inside(full, root, names::HOST_FOLDS))
        .map(|(a, root)| (a, root.components().count()))
        .collect();
    near.sort_by_key(|(a, depth)| (std::cmp::Reverse(*depth), *a));
    near.into_iter()
        .map(|(a, _)| a)
        .filter(|a| guard.check(*a, full).is_none())
        .chain([Anchor::Added])
        .find_map(|a| roots.data_path(a, full).filter(|p| roots.is_plain(p)))
}
