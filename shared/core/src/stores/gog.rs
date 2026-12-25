//! The small files that GOG leaves inside a game's folder.

use super::{files_in, read_text};
use serde_json::Value;
use std::path::Path;

/// The game's number and name, from its "goggame-(number).info" file. Add-ons have such a file too and are skipped.
pub fn info_in(folder: &Path) -> Option<(String, String)> {
    files_in(folder).into_iter().find_map(|file| {
        let name = file.file_name()?.to_str()?;
        if !name.starts_with("goggame-") || !name.ends_with(".info") {
            return None;
        }
        let v: Value = serde_json::from_str(&read_text(&file).ok()??).ok()?;
        let text = |key: &str| match &v[key] {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        };
        let id = text("gameId")?;
        if text("rootGameId").is_some_and(|root| root != id) {
            return None;
        }
        Some((id, text("name")?))
    })
}
