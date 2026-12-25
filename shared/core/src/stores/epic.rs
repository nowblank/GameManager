//! The two Epic Games launchers. The older one runs on Windows and Mac. The new one, still a preview in late 2026,
//! runs on Windows and Linux and keeps its list in another place.

use super::{Game, Store, files_in, read_text};
use crate::names;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};

/// Reads the ".item" files of the older launcher.
pub fn older_launcher(manifests: &Path) -> io::Result<Vec<Game>> {
    let mut out = vec![];
    for file in files_in(manifests).into_iter().filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("item"))) {
        let Ok(Some(text)) = read_text(&file) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        let s = |name: &str| v[name].as_str().filter(|s| !s.is_empty());
        let is_game = match v["AppCategories"].as_array() {
            Some(list) if !list.is_empty() => list.iter().any(|c| c == "games"),
            _ => true,
        };
        let is_addon = s("MainGameAppName").is_some_and(|main| Some(main) != s("AppName"));
        if !is_game || is_addon {
            continue;
        }
        let (Some(id), Some(name), Some(place)) = (s("AppName"), s("DisplayName"), s("InstallLocation")) else { continue };
        if let Some(install) = names::folder_from_text(place) {
            out.push(Game::new(Store::Epic, id, name, Some(install)));
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    installation_id: Option<String>,
    parent_installation_id: Option<String>,
    item_id: Option<String>,
    artifact_id: Option<String>,
    dir: Option<String>,
    complete: Option<bool>,
    #[serde(default)]
    deleted: bool,
}

/// Reads the list of the new launcher. Each game comes with the folder where Proton would keep its Windows.
///
/// The list is a log with one entry per line, and the last line about an installation counts.
pub fn new_launcher(root: &Path) -> io::Result<Vec<(Game, PathBuf)>> {
    let Some(log) = read_text(&root.join("installations.jsonl"))? else { return Ok(vec![]) };
    let titles = titles(&root.join("cache").join("prod").join("catalog-cache.json"));
    let mut last: BTreeMap<String, Line> = BTreeMap::new();
    for line in log.lines() {
        // Lines without an installation, such as the first one, say something about the file itself.
        if let Ok(l) = serde_json::from_str::<Line>(line)
            && let Some(id) = l.installation_id.clone()
        {
            if l.deleted { last.remove(&id) } else { last.insert(id, l) };
        }
    }
    let mut out = vec![];
    for l in last.into_values() {
        if l.complete == Some(false) || l.parent_installation_id.is_some_and(|p| !p.is_empty()) {
            continue;
        }
        let Some(install) = l.dir.as_deref().and_then(names::folder_from_text) else { continue };
        let Some(id) = l.artifact_id.filter(|a| names::is_plain_name(a, true)) else { continue };
        let folder_name = install.file_name().map(|n| n.to_string_lossy().into_owned());
        let Some(name) = l.item_id.and_then(|i| titles.get(&i).cloned()).or(folder_name) else { continue };
        let prefix = root.join("compat").join("compatdata").join(&id).join("pfx");
        out.push((Game::new(Store::Epic, id, name, Some(install)), prefix));
    }
    Ok(out)
}

/// Game titles by item number. Without them the folder's name has to do.
fn titles(file: &Path) -> HashMap<String, String> {
    let text = read_text(file).ok().flatten().unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or_default();
    let Some(items) = v["items"].as_object() else { return HashMap::new() };
    items.iter().filter_map(|(id, w)| Some((id.clone(), w["item"]["title"].as_str().filter(|t| !t.trim().is_empty())?.to_owned()))).collect()
}
