//! The Windows registry, seen from a safe distance. The real one lives in the `windows` folder.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegKind {
    String,
    ExpandString,
    Binary,
    DWord,
    MultiString,
    QWord,
    None,
}

/// A registry value. `data` is text, a number, Base64 for bytes, or lines joined with a zero character.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RegValue {
    pub name: String,
    pub kind: RegKind,
    pub data: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RegKey {
    pub name: String,
    pub values: Vec<RegValue>,
    pub keys: Vec<RegKey>,
}

impl RegKey {
    pub fn count(&self) -> usize {
        self.values.len() + self.keys.iter().map(RegKey::count).sum::<usize>()
    }
}

/// What sits directly in a key: its values as text, and the names of the keys inside.
#[derive(Clone, Debug, Default)]
pub struct Peek {
    /// Value names are in small letters, because Windows ignores capitals here.
    pub values: BTreeMap<String, String>,
    pub keys: Vec<String>,
}

/// Paths look like `HKEY_CURRENT_USER/Software/Maker/Game`.
pub trait Registry: Send + Sync {
    /// Reads a key with everything in it, or `None` when it doesn't exist. Fails when it can't be read in full,
    /// since such a key can't be backed up either.
    fn read(&self, path: &str) -> io::Result<Option<RegKey>>;
    fn peek(&self, path: &str) -> Option<Peek>;
    /// Creates the key if needed and writes these values. Leaves other values alone.
    fn write(&self, path: &str, key: &RegKey) -> io::Result<()>;
    fn delete_tree(&self, path: &str) -> io::Result<()>;

    /// Every key right inside this one, with its name. A name can hold a "/", which a path can't express.
    fn children(&self, path: &str) -> Vec<(String, Peek)>;

    fn value(&self, key: &str, name: &str) -> Option<String> {
        self.peek(key)?.values.remove(&name.to_lowercase()).filter(|v| !v.trim().is_empty())
    }
}

/// A registry that exists only in memory: always empty on Linux and Mac, and filled in by tests.
#[derive(Default)]
pub struct MemoryRegistry {
    root: Mutex<RegKey>,
    /// Lets a test refuse a deletion.
    pub refuse_delete: std::sync::atomic::AtomicBool,
}

fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split(['/', '\\'])
}

fn child<'a>(key: &'a RegKey, name: &str) -> Option<&'a RegKey> {
    key.keys.iter().find(|k| k.name.eq_ignore_ascii_case(name))
}

fn walk<'a>(root: &'a RegKey, path: &str) -> Option<&'a RegKey> {
    parts(path).try_fold(root, child)
}

fn child_or_make<'a>(key: &'a mut RegKey, name: &str) -> &'a mut RegKey {
    let at = key.keys.iter().position(|k| k.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| {
        key.keys.push(RegKey { name: name.to_owned(), ..RegKey::default() });
        key.keys.len() - 1
    });
    &mut key.keys[at]
}

fn walk_or_make<'a>(root: &'a mut RegKey, path: &str) -> &'a mut RegKey {
    parts(path).fold(root, child_or_make)
}

fn peek_at(key: &RegKey) -> Peek {
    Peek {
        values: key.values.iter().map(|v| (v.name.to_lowercase(), v.data.clone())).collect(),
        keys: key.keys.iter().map(|k| k.name.clone()).collect(),
    }
}

fn put(into: &mut RegKey, from: &RegKey) {
    for v in &from.values {
        into.values.retain(|o| !o.name.eq_ignore_ascii_case(&v.name));
        into.values.push(v.clone());
    }
    for k in &from.keys {
        put(child_or_make(into, &k.name), k);
    }
}

impl MemoryRegistry {
    pub fn set(&self, path: &str, name: &str, value: &str) {
        let value = RegValue { name: name.to_owned(), kind: RegKind::String, data: value.to_owned() };
        put(walk_or_make(&mut self.root.lock().unwrap(), path), &RegKey { values: vec![value], ..RegKey::default() });
    }
}

impl Registry for MemoryRegistry {
    fn read(&self, path: &str) -> io::Result<Option<RegKey>> {
        Ok(walk(&self.root.lock().unwrap(), path).cloned())
    }

    fn peek(&self, path: &str) -> Option<Peek> {
        walk(&self.root.lock().unwrap(), path).map(peek_at)
    }

    fn children(&self, path: &str) -> Vec<(String, Peek)> {
        walk(&self.root.lock().unwrap(), path).into_iter().flat_map(|k| &k.keys).map(|k| (k.name.clone(), peek_at(k))).collect()
    }

    fn write(&self, path: &str, key: &RegKey) -> io::Result<()> {
        put(walk_or_make(&mut self.root.lock().unwrap(), path), key);
        Ok(())
    }

    fn delete_tree(&self, path: &str) -> io::Result<()> {
        if self.refuse_delete.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "no"));
        }
        if let Some((parent, name)) = path.rsplit_once(['/', '\\']) {
            walk_or_make(&mut self.root.lock().unwrap(), parent).keys.retain(|k| !k.name.eq_ignore_ascii_case(name));
        }
        Ok(())
    }
}

// ---- What may be touched ----

const NOT_GAMES: &[&str] = &[
    "Microsoft", "Classes", "Policies", "Clients", "RegisteredApplications", "ODBC", "Google", "Mozilla", "BraveSoftware", "NVIDIA Corporation",
    "AMD", "ATI Technologies", "Intel", "Khronos", "Adobe", "Macromedia", "GameManager", "AppDataLow", "Discord", "7-Zip", "WinRAR", "Python",
    "Oracle", "JavaSoft", "Apple Inc.", "Apple Computer, Inc.", "Wine",
];

/// Makers and engines whose key holds many games. A key inside is fine, the key itself isn't.
const SHARED: &[&str] = &[
    "Wow6432Node", "Valve", "Steam", "Unity", "Unity Technologies", "Epic Games", "EpicGames", "GOG.com", "Ubisoft", "Electronic Arts",
    "EA Games", "EA Sports", "Rockstar Games", "Blizzard Entertainment", "Bethesda Softworks", "Square Enix", "SquareEnix", "SEGA", "CAPCOM",
    "KONAMI", "KoeiTecmo", "Koei Tecmo", "Activision", "THQ", "2K Games", "Telltale Games", "Bandai Namco", "Warner Bros. Interactive Entertainment",
];

/// Returns `None` when this key may be used, or a plain reason why it may not.
pub fn refusal(path: &str) -> Option<&'static str> {
    let has = |list: &[&str], name: &str| list.iter().any(|l| l.eq_ignore_ascii_case(name));
    let parts: Vec<&str> = parts(path).collect();
    if parts.iter().any(|p| p.is_empty() || *p == ".." || p.contains(['*', '<']) || p.chars().any(char::is_control)) {
        return Some("it's written in a way this app doesn't use");
    }
    if !parts[0].eq_ignore_ascii_case("HKEY_CURRENT_USER") {
        return Some("it's shared by everyone on this computer");
    }
    if parts.len() < 3 || !parts[1].eq_ignore_ascii_case("Software") {
        return Some("it isn't one game's own registry key");
    }
    let Some(own) = parts[2..].iter().find(|p| !has(SHARED, p)) else { return Some("many games or programs share this registry key") };
    (has(NOT_GAMES, parts[2]) || has(NOT_GAMES, own)).then_some("it belongs to Windows or to other programs")
}

fn tidy(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

pub fn is_inside(child: &str, parent: &str) -> bool {
    tidy(child).starts_with(&(tidy(parent) + "/"))
}

pub fn same(a: &str, b: &str) -> bool {
    tidy(a) == tidy(b)
}
