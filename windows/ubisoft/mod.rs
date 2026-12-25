//! Ubisoft Connect on Windows.

use crate::{Look, MACHINE, programs::Program};
use gm_core::stores::{Game, Store};

pub fn find(look: &Look, programs: &[Program]) -> Vec<Game> {
    let mut out = vec![];
    for software in MACHINE {
        let root = format!("{software}/Ubisoft/Launcher/Installs");
        for id in look.keys(&root) {
            let Some(install) = look.folder(&format!("{root}/{id}"), "InstallDir") else { continue };
            let listed = format!("Uplay Install {id}");
            let name = programs.iter().find(|p| p.key.eq_ignore_ascii_case(&listed)).and_then(|p| p.name.clone());
            let folder = install.file_name().map(|n| n.to_string_lossy().into_owned());
            if let Some(name) = name.or(folder) {
                out.push(Game::new(Store::Ubisoft, id, name, Some(install)));
            }
        }
    }
    out
}
