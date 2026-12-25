//! Where this Linux keeps the user's folders.

use gm_core::folders::{Anchor, Folders};
use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};

pub fn this_pc() -> Option<Folders> {
    let home = env::home_dir()?;
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let listed = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let mut out = from(&home, config, env::var_os("XDG_DATA_HOME").map(PathBuf::from), &listed);
    out.user = env::var("USER").or_else(|_| env::var("LOGNAME")).unwrap_or_default();
    Some(out)
}

/// `listed` is the text of "user-dirs.dirs", where the desktop writes what Documents and the like are called.
pub fn from(home: &Path, config: PathBuf, data: Option<PathBuf>, listed: &str) -> Folders {
    // Links are resolved here once, because the app never works through a link later on.
    let real = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
    let home = real(home.to_path_buf());
    let mut dirs: BTreeMap<String, PathBuf> = BTreeMap::new();
    for line in listed.lines() {
        if let Some((name, value)) = line.trim().split_once('=')
            && let Some(name) = name.strip_prefix("XDG_").and_then(|n| n.strip_suffix("_DIR"))
        {
            let value = value.trim_matches('"');
            let full = value.strip_prefix("$HOME/").map(|v| home.join(v)).unwrap_or_else(|| PathBuf::from(value));
            if full.is_absolute() {
                dirs.insert(name.to_owned(), real(full));
            }
        }
    }
    // A folder that isn't in use is written as the home folder itself.
    let documents = dirs.remove("DOCUMENTS").filter(|d| *d != home).unwrap_or_else(|| real(home.join("Documents")));
    let mut protected: Vec<PathBuf> = dirs.into_values().filter(|d| *d != home).collect();
    protected.extend([".local", ".cache", ".var", ".var/app", ".steam", "snap", "Desktop", "Downloads", "Games"].map(|n| home.join(n)));
    Folders {
        at: [
            (Anchor::UserConfig, real(config)),
            (Anchor::UserData, real(data.filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".local/share")))),
            (Anchor::UserDocuments, documents),
            (Anchor::UserHome, home),
        ]
        .into(),
        protected,
        ..Folders::default()
    }
}
