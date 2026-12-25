//! Steam on a Mac.

use crate::Look;
use gm_core::names;
use gm_core::stores::{Game, Store, steam};
use std::io;
use std::path::{Path, PathBuf};

pub fn folder(look: &Look) -> Option<PathBuf> {
    names::existing_folder(&look.support("Steam"))
}

pub fn find(steam: Option<&Path>) -> io::Result<Vec<Game>> {
    let Some(root) = steam else { return Ok(vec![]) };
    let apps = steam::apps(root)?;
    Ok(apps.into_iter().map(|a| Game { steam: Some(root.to_path_buf()), ..Game::new(Store::Steam, a.id, a.name, Some(a.install)) }).collect())
}
