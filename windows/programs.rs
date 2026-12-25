//! Windows' own list of installed programs, where several stores write their games.

use crate::{Look, MACHINE};
use gm_core::names;
use std::path::PathBuf;

pub struct Program {
    pub key: String,
    pub name: Option<String>,
    pub folder: Option<PathBuf>,
    /// The command that removes the program. It shows which store it came from.
    pub uninstall: String,
}

pub fn all(look: &Look) -> Vec<Program> {
    let mut out = vec![];
    for software in [MACHINE[0], MACHINE[1], "HKEY_CURRENT_USER/SOFTWARE"] {
        let root = format!("{software}/Microsoft/Windows/CurrentVersion/Uninstall");
        for key in look.keys(&root) {
            let Some(mut found) = look.registry.peek(&format!("{root}/{key}")) else { continue };
            let mut text = |name: &str| found.values.remove(name).filter(|v| !v.trim().is_empty());
            out.push(Program {
                name: text("displayname"),
                folder: text("installlocation").and_then(|f| names::folder_from_text(&f)),
                uninstall: text("uninstallstring").unwrap_or_default(),
                key,
            });
        }
    }
    out
}
