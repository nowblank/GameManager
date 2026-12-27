//! All games in the location list, with quick ways to find the right one.

use crate::System;
use crate::names;
use crate::stores::{Game, Store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;
use regex::{Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;

/// When a location applies. An empty field means "any".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct When {
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "o")]
    pub system: Option<System>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "s")]
    pub store: Option<String>,
}

fn no(b: &bool) -> bool {
    !b
}

/// One file, folder or registry key from the list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Location {
    #[serde(rename = "p")]
    pub path: String,
    #[serde(default, skip_serializing_if = "no", rename = "c")]
    pub settings: bool,
    #[serde(default, skip_serializing_if = "no", rename = "s")]
    pub save: bool,
    /// Empty means always.
    #[serde(default, skip_serializing_if = "Vec::is_empty", rename = "w")]
    pub when: Vec<When>,
}

impl Location {
    pub fn applies(&self, system: System, store: Store) -> bool {
        self.when.is_empty()
            || self.when.iter().any(|w| w.system.is_none_or(|s| s == system) && w.store.as_deref().is_none_or(|s| store.is_listed_as(s)))
    }
}

/// What the location list knows about one game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameData {
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Location>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub registry: Vec<Location>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub install_dirs: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steam: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gog: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cloud: Vec<String>,
}

impl GameData {
    pub fn has_locations(&self) -> bool {
        !self.files.is_empty() || !self.registry.is_empty()
    }

    /// The article this came from, for credit and for the user to check.
    pub fn wiki_url(&self) -> String {
        let mut url = String::from("https://www.pcgamingwiki.com/wiki/");
        for b in self.name.replace(' ', "_").bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' | b'/' => url.push(b as char),
                _ => url.push_str(&format!("%{b:02X}")),
            }
        }
        url
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    None,
    ById,
    ByName,
    /// Picked by the user.
    Chosen,
    /// The practice game.
    BuiltIn,
}

#[derive(Default)]
pub struct Catalog {
    pub games: Vec<GameData>,
    steam: HashMap<u64, usize>,
    gog: HashMap<u64, usize>,
    exact: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
    by_folder: HashMap<String, Vec<usize>>,
    /// Which games use which place, sorted so that everything inside a place comes right after it.
    places: BTreeMap<String, Vec<usize>>,
}

fn add(map: &mut HashMap<String, Vec<usize>>, key: String, i: usize) {
    if !key.is_empty() {
        let list = map.entry(key).or_default();
        if !list.contains(&i) {
            list.push(i);
        }
    }
}

fn add_name(map: &mut HashMap<String, Vec<usize>>, name: &str, i: usize) {
    add(map, normalize(name), i);
    // "Need for Speed: Most Wanted (2005)" is also a candidate for the plain title, so that a title shared by two
    // games is never matched to one of them by luck.
    if let Some(plain) = without_year(name) {
        add(map, normalize(plain), i);
    }
}

fn without_year(name: &str) -> Option<&str> {
    let (plain, year) = name.trim_end().strip_suffix(')')?.rsplit_once('(')?;
    (year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) && (year.starts_with("19") || year.starts_with("20"))).then_some(plain)
}

/// What stores add to a title for the same game with more in the box. "Remastered", "Definitive Edition" and the like
/// aren't in here, because those are often a game of their own, with folders of their own.
static SAME_GAME: LazyLock<Regex> = LazyLock::new(|| {
    let box_of = r"((super|digital|gold|standard|premium|deluxe|ultimate|complete|launch|day one|game of the year|goty)\s+)+edition|goty|game of the year";
    RegexBuilder::new(&format!(r"[\s:(\[–—-]+({box_of}|(for )?windows( 1[01])?( edition)?|pc)[)\]]?\s*$")).case_insensitive(true).build().expect("a fixed pattern")
});

/// The title without the last thing the store added, or `None` when there is nothing to take off.
fn without_edition(name: &str) -> Option<String> {
    let clean: String = name.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    let short = &clean[..SAME_GAME.find(&clean)?.start()];
    (!normalize(short).is_empty()).then(|| short.to_owned())
}

/// Letters and digits only, so that "SPACE FARM™" and "Space Farm" are the same.
pub fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '™' | '®' | '©'))
        .collect::<String>()
        .replace('&', "and")
        .nfkc()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A comparable form of a location, or `None` for places inside a game's own install folder.
fn place_key(path: &str) -> Option<String> {
    let p = names::fold(path.replace('\\', "/").trim_end_matches('/'));
    if p.starts_with("<base>") || p.starts_with("<root>") {
        return None;
    }
    for (from, to) in [
        ("<home>/appdata/locallow", "<winlocalappdatalow>"),
        ("<home>/appdata/local", "<winlocalappdata>"),
        ("<home>/appdata/roaming", "<winappdata>"),
        ("<xdgconfig>", "<home>/.config"),
        ("<xdgdata>", "<home>/.local/share"),
        ("<windocuments>", "<home>/documents"),
    ] {
        if let Some(rest) = p.strip_prefix(from)
            && (rest.is_empty() || rest.starts_with('/'))
        {
            return Some(format!("{to}{rest}"));
        }
    }
    Some(p)
}

impl Catalog {
    pub fn new(games: Vec<GameData>, aliases: &BTreeMap<String, String>) -> Catalog {
        let mut c = Catalog::default();
        for (i, g) in games.iter().enumerate() {
            c.exact.entry(names::fold(&g.name)).or_insert(i);
            for id in &g.steam {
                c.steam.entry(*id).or_insert(i);
            }
            for id in &g.gog {
                c.gog.entry(*id).or_insert(i);
            }
            add_name(&mut c.by_name, &g.name, i);
            for d in &g.install_dirs {
                add(&mut c.by_folder, normalize(d), i);
            }
            for l in g.files.iter().chain(&g.registry) {
                if let Some(key) = place_key(&l.path) {
                    let list = c.places.entry(key).or_default();
                    if list.last() != Some(&i) {
                        list.push(i);
                    }
                }
            }
        }
        for (alias, real) in aliases {
            if let Some(i) = c.exact.get(&names::fold(real)) {
                add_name(&mut c.by_name, alias, *i);
            }
        }
        c.games = games;
        c
    }

    pub fn by_exact_name(&self, name: &str) -> Option<&GameData> {
        self.exact.get(&names::fold(name)).map(|i| &self.games[*i])
    }

    /// The entry for an installed game. A title that two games share is never guessed.
    pub fn find(&self, game: &Game) -> Option<(&GameData, MatchKind)> {
        let ids = match game.store {
            Store::Steam => Some(&self.steam),
            Store::Gog => Some(&self.gog),
            _ => None,
        };
        if let Some(i) = ids.and_then(|m| m.get(&game.id.parse().ok()?)) {
            return Some((&self.games[*i], MatchKind::ById));
        }
        let only = |list: &Vec<usize>| (list.len() == 1).then(|| (&self.games[list[0]], MatchKind::ByName));
        if let Some(list) = self.by_name.get(&normalize(&game.name)) {
            return only(list);
        }
        let folder = game.install.as_ref().and_then(|i| i.file_name()).map(|f| f.to_string_lossy()).unwrap_or_default();
        let by_folder = self.by_folder.get(&normalize(folder.strip_suffix(".app").unwrap_or(&folder))).and_then(only);
        by_folder.or_else(|| self.find_without_edition(&game.name))
    }

    /// Takes off one thing at a time and stops at the first title that exists, because "Ultimate Edition for Windows" may
    /// be listed as the Ultimate Edition.
    fn find_without_edition(&self, name: &str) -> Option<(&GameData, MatchKind)> {
        let mut short = without_edition(name)?;
        loop {
            let key = normalize(&short);
            if let Some(list) = self.by_name.get(&key) {
                let [i] = list[..] else { return None };
                // Another name for a game is too loose here: "Minecraft" is one for the Java Edition only.
                let own = &self.games[i].name;
                let same = normalize(own) == key || without_year(own).is_some_and(|n| normalize(n) == key);
                return same.then_some((&self.games[i], MatchKind::ByName));
            }
            short = without_edition(&short)?;
        }
    }

    pub fn search(&self, text: &str, limit: usize) -> Vec<&GameData> {
        let want = normalize(text);
        if want.chars().count() < 2 {
            return vec![];
        }
        let mut hits: Vec<_> = self
            .games
            .iter()
            .filter_map(|g| {
                let key = normalize(&g.name);
                let rank = if key == want { 0 } else if key.starts_with(&want) { 1 } else if key.contains(&want) { 2 } else { return None };
                Some((rank, !g.has_locations(), g.name.chars().count(), &g.name, g))
            })
            .collect();
        hits.sort_by(|a, b| (a.0, a.1, a.2, a.3).cmp(&(b.0, b.1, b.2, b.3)));
        hits.into_iter().take(limit).map(|h| h.4).collect()
    }

    /// Other games whose data sits deeper inside this place, so clearing it would hit them too.
    pub fn others_inside(&self, location: &str, except: &str) -> Vec<&str> {
        let Some(key) = place_key(location) else { return vec![] };
        let prefix = key + "/";
        self.others(self.places.range(prefix.clone()..).take_while(|(k, _)| k.starts_with(&prefix)).flat_map(|(_, v)| v), except)
    }

    /// Other games listed with exactly this place.
    pub fn others_at(&self, location: &str, except: &str) -> Vec<&str> {
        let list = place_key(location).and_then(|k| self.places.get(&k));
        self.others(list.into_iter().flatten(), except)
    }

    fn others<'a>(&'a self, list: impl Iterator<Item = &'a usize>, except: &str) -> Vec<&'a str> {
        let mut out: Vec<&str> = vec![];
        for i in list {
            let name = self.games[*i].name.as_str();
            if name != except && !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }
}
