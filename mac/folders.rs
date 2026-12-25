//! Where this Mac keeps the user's folders.

use gm_core::folders::{Anchor, Folders};
use std::env;
use std::path::PathBuf;

pub fn this_pc() -> Option<Folders> {
    let home = env::home_dir()?;
    let home = std::fs::canonicalize(&home).unwrap_or(home);
    let mut protected: Vec<PathBuf> = ["Desktop", "Downloads", "Movies", "Music", "Pictures", "Applications", "Public"].map(|n| home.join(n)).into();
    protected.push("/Applications".into());
    Some(Folders {
        user: env::var("USER").unwrap_or_default(),
        at: [
            (Anchor::UserLibrary, home.join("Library")),
            (Anchor::UserConfig, home.join(".config")),
            (Anchor::UserData, home.join(".local/share")),
            (Anchor::UserDocuments, home.join("Documents")),
            (Anchor::UserHome, home),
        ]
        .into(),
        protected,
        ..Folders::default()
    })
}
