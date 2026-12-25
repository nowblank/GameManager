//! The Xbox app and Game Pass on Windows.

use crate::Look;
use gm_core::names;
use gm_core::stores::{Game, Store, folders_in, read_text};
use quick_xml::{Reader, events::Event};
use std::path::{Path, PathBuf};

pub fn find(look: &Look) -> Vec<Game> {
    let mut out = vec![];
    for library in look.drives.iter().filter_map(|d| library_on(d)) {
        for dir in folders_in(&library) {
            let content = dir.join("Content");
            let Ok(Some(config)) = read_text(&content.join("MicrosoftGame.config")) else { continue };
            let folder = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (id, title) = read_config(&config);
            let name = title.unwrap_or_else(|| folder.clone());
            out.push(Game::new(Store::Xbox, id.unwrap_or(folder), name, Some(names::tidy(&content))));
        }
    }
    out
}

/// The game's own code and its title.
fn read_config(text: &str) -> (Option<String>, Option<String>) {
    let mut reader = Reader::from_str(text);
    let (mut id, mut title) = (None, None);
    let mut depth = 0;
    loop {
        let (tag, opens) = match reader.read_event() {
            Ok(Event::Start(t)) => (t, true),
            Ok(Event::Empty(t)) => (t, false),
            Ok(Event::End(_)) => {
                depth -= 1;
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        let attribute = |name: &str| {
            let a = tag.try_get_attribute(name).ok()??;
            let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok()?;
            Some(v.trim().to_owned()).filter(|v| !v.is_empty())
        };
        if depth == 1 {
            match tag.local_name().as_ref() {
                "Identity" => id = id.or(attribute("Name")),
                // Some games only point to a text inside the package.
                "ShellVisuals" => title = title.or(attribute("DefaultDisplayName").filter(|t| !t.to_lowercase().starts_with("ms-resource"))),
                _ => {}
            }
        }
        if opens {
            depth += 1;
        }
    }
    (id, title)
}

/// The Xbox app writes a small ".GamingRoot" file on each drive that names its games folder.
fn library_on(drive: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(drive.join(".GamingRoot")).unwrap_or_default();
    if (9..4096).contains(&bytes.len()) && bytes.starts_with(b"RGBX") {
        let units: Vec<u16> = bytes[8..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|u| *u != 0).collect();
        let text = String::from_utf16_lossy(&units);
        let steps: Vec<&str> = text.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
        if !steps.is_empty() && steps.iter().all(|s| names::is_plain_name(s, true)) {
            return names::existing_folder(&steps.iter().fold(drive.to_path_buf(), |at, s| at.join(s)));
        }
    }
    names::existing_folder(&drive.join("XboxGames"))
}
