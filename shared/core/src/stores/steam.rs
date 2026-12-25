//! Steam's libraries, which look the same on every system.

use super::{files_in, read_text, vdf::Vdf};
use crate::names;
use std::io;
use std::path::{Path, PathBuf};

pub struct App {
    pub id: String,
    pub name: String,
    pub install: PathBuf,
    /// The library's own "steamapps" folder, which also holds what Proton makes for the game.
    pub steamapps: PathBuf,
}

/// Things that Steam lists like games: runtimes, SteamVR and Proton itself.
const TOOLS: &[&str] = &[
    "228980", "1070560", "1391110", "1628350", "250820", "1493710", "1887720", "2180100", "2348590", "2805730", "3658110", "4183110", "961940",
    "1054830", "1113280", "1245040", "1420170", "1580130",
];

fn is_tool(id: &str, name: &str) -> bool {
    TOOLS.contains(&id) || name.starts_with("Proton ") || name.starts_with("Steam Linux Runtime")
}

pub fn libraries(steam: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = vec![steam.to_path_buf()];
    let text = read_text(&steam.join("steamapps").join("libraryfolders.vdf"))?.unwrap_or_default();
    if let Some(root) = Vdf::parse(&text).as_ref().and_then(|v| v.get("libraryfolders")) {
        for (key, node) in &root.children {
            let path = node.text("path").or(node.value.as_deref()).unwrap_or_default();
            if key.bytes().all(|b| b.is_ascii_digit())
                && let Some(folder) = names::folder_from_text(path)
                && !out.iter().any(|o| names::same_path(o, &folder, names::HOST_FOLDS))
            {
                out.push(folder);
            }
        }
    }
    Ok(out)
}

pub fn apps(steam: &Path) -> io::Result<Vec<App>> {
    let mut out = vec![];
    for library in libraries(steam)? {
        let steamapps = library.join("steamapps");
        for file in files_in(&steamapps) {
            let is_manifest = file.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"));
            if !is_manifest {
                continue;
            }
            // One damaged file only hides its own game.
            let Ok(Some(text)) = read_text(&file) else { continue };
            let Some(root) = Vdf::parse(&text) else { continue };
            let Some(state) = root.get("AppState") else { continue };
            let (Some(id), Some(name), Some(dir)) = (state.text("appid"), state.text("name"), state.text("installdir")) else { continue };
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || name.trim().is_empty() || is_tool(id, name) {
                continue;
            }
            if !names::is_plain_name(dir, cfg!(windows)) {
                continue;
            }
            if let Some(install) = names::existing_folder(&steamapps.join("common").join(dir)) {
                out.push(App { id: id.to_owned(), name: name.to_owned(), install, steamapps: steamapps.clone() });
            }
        }
    }
    Ok(out)
}
