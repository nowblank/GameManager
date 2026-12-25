//! Heroic on Linux, for games from Epic, GOG and Amazon.

use crate::Look;
use gm_core::folders::{Anchor, Folders};
use gm_core::stores::{Game, heroic};
use gm_core::stores::heroic::Wine;

pub fn find(look: &Look) -> Vec<Game> {
    let flatpak = look.home(".var/app/com.heroicgameslauncher.hgl");
    // A Flatpak gives programs settings and data folders of their own.
    let mut boxed: Folders = look.folders.clone();
    boxed.at.insert(Anchor::UserConfig, flatpak.join("config"));
    boxed.at.insert(Anchor::UserData, flatpak.join("data"));

    let mut out = vec![];
    for (root, native, is_boxed) in [(look.config("heroic"), look.folders, false), (flatpak.join("config/heroic"), &boxed, true)] {
        let more = if is_boxed { vec![] } else { vec![look.config("legendary")] };
        for g in heroic::read(&root, &more) {
            let wine = match &g.wine {
                Some(Wine::Prefix(p)) => look.in_wine(p, native),
                _ => None,
            };
            let folders = wine.or_else(|| is_boxed.then(|| native.clone()));
            out.push(Game { folders, via: Some("Heroic"), ..Game::new(g.store, g.id, g.name, Some(g.install)) });
        }
    }
    out
}
