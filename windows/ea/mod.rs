//! The EA app on Windows, and games that its older app, Origin, installed.

use crate::{Look, MACHINE, programs::Program};
use gm_core::stores::{Game, Store};

pub fn find(look: &Look, programs: &[Program]) -> Vec<Game> {
    let mut out = vec![];
    for p in programs {
        if let (Some(name), Some(install)) = (&p.name, &p.folder)
            && p.uninstall.to_lowercase().contains("eainstaller")
        {
            out.push(Game::new(Store::Ea, &p.key, name, Some(install.clone())));
        }
    }
    for software in MACHINE {
        for maker in ["EA Games", "EA Sports", "Origin Games"] {
            let root = format!("{software}/{maker}");
            for id in look.keys(&root) {
                let key = format!("{root}/{id}");
                if let Some(install) = look.folder(&key, "Install Dir").or_else(|| look.folder(&key, "InstallDir")) {
                    let name = look.registry.value(&key, "DisplayName").unwrap_or_else(|| id.clone());
                    out.push(Game::new(Store::Ea, id, name, Some(install)));
                }
            }
        }
    }
    out
}
