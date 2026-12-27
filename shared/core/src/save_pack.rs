//! Packs a game's saves into one .zip file, and reads such a file back with care.

use crate::backup::{SavedFile, SavedKey};
use crate::catalog::{GameData, Location};
use crate::changer::{FileToWrite, Trouble};
use crate::file_ops::{self, FileOps, Marks, patiently};
use crate::folders::{Anchor, DataPath, Roots};
use crate::guard::Guard;
use crate::names;
use crate::registry::{self, RegKey, Registry};
use crate::scan::{Group, Scan, Scanner, Skipped};
use crate::stores::Game;
use crate::template::Template;
use crate::System;
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const INFO: &str = "game-manager-saves.json";
const MAX_FILES: usize = 100_000;
const MAX_INFO: u64 = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 50 * 1024 * 1024 * 1024;

/// What an exported file says about itself. It holds no full path from the computer it came from.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PackInfo {
    pub version: u32,
    pub game: String,
    pub store: String,
    pub created: DateTime<Utc>,
    pub files: Vec<SavedFile>,
    pub registry: Vec<SavedKey>,
}

/// Programs and scripts never belong in a save, so they are never taken from someone's file.
const PROGRAMS: &[&str] = &[
    "exe", "dll", "com", "scr", "pif", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msp", "lnk", "url",
    "reg", "cpl", "sys", "ocx", "drv", "jar", "asi", "chm", "inf", "scf", "sh", "bash", "zsh", "command", "desktop", "so", "dylib", "py", "pl",
    "rb", "app", "appimage", "workflow", "scpt", "kext", "pkg", "dmg", "deb", "rpm", "webloc",
];

fn is_program(name: &str) -> bool {
    // "libgame.so.1" is a program part too.
    name.split('.').skip(1).any(|e| PROGRAMS.iter().any(|p| p.eq_ignore_ascii_case(e.trim())))
}

fn entry_name(path: &DataPath) -> String {
    format!("files/{:?}/{}", path.anchor, path.relative)
}

/// A save file that was opened and checked, but not yet put in place. Dropping it removes the unpacked copies.
#[derive(Debug)]
pub struct Preview {
    pub info: PackInfo,
    pub files: Vec<FileToWrite>,
    pub registry: Vec<SavedKey>,
    pub left_out: Vec<Skipped>,
    /// Files on this computer that would be replaced.
    pub replaces: HashSet<PathBuf>,
    /// True when the saves were moved to this computer's account folder.
    pub moved_account: bool,
    staging: Staging,
}

#[derive(Debug)]
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// This keeps the parts of a preview together. Without it, a thread that only uses `files` would take just those along,
/// and the unpacked copies would be gone before they're used.
impl Drop for Preview {
    fn drop(&mut self) {}
}

impl Preview {
    pub fn staging(&self) -> &Path {
        &self.staging.0
    }
}

pub struct SavePack<'a> {
    pub registry: &'a dyn Registry,
    pub ops: &'a dyn FileOps,
    /// Where files wait while they are checked.
    pub staging: PathBuf,
}

impl SavePack<'_> {
    pub fn export(&self, game: &Game, scan: &Scan, chosen: &[Group], guard: &Guard, target: &Path) -> Result<usize, Trouble> {
        let mut temp = target.as_os_str().to_owned();
        temp.push(".part");
        let temp = PathBuf::from(temp);
        let outcome = self.export_to(&temp, game, scan, chosen, guard).and_then(|n| {
            // People delete the originals once they have this file, so make sure that it can be read back.
            check_pack(&temp).map_err(|e| io::Error::other(format!("the file couldn't be read back: {e}")))?;
            patiently(|| fs::rename(&temp, target)).map(|()| n)
        });
        outcome.map_err(|e| {
            let _ = fs::remove_file(&temp);
            Trouble::unchanged(format!("The saves couldn't be exported. If the game is open, close it and try again. ({e})"))
        })
    }

    fn export_to(&self, temp: &Path, game: &Game, scan: &Scan, chosen: &[Group], guard: &Guard) -> io::Result<usize> {
        let mut info = PackInfo {
            version: 1,
            game: scan.data_name.clone(),
            store: game.store.code(),
            created: Utc::now(),
            files: vec![],
            registry: vec![],
        };
        let mut zip = ZipWriter::new(BufWriter::new(File::create(temp)?));
        let options = SimpleFileOptions::default();
        let mut seen = HashSet::new();
        for f in chosen.iter().flat_map(|g| &g.files).filter(|f| seen.insert(&f.path)) {
            if let Some(why) = guard.check(f.path.anchor, &f.full) {
                return Err(io::Error::other(format!("the app won't read {}, because {why}", f.full.display())));
            }
            let mut from = match File::open(&f.full) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                other => other?,
            };
            zip.start_file(entry_name(&f.path), options.large_file(f.size > u32::MAX as u64 / 2))?;
            let before = from.metadata()?;
            let modified = before.modified()?;
            let (sha256, size) = file_ops::copy_hashed(&mut from, &mut zip, u64::MAX)?;
            // A save that was being written would be half old and half new in the file.
            let after = fs::metadata(&f.full)?;
            if (size, modified) != (before.len(), after.modified()?) || after.len() != size {
                return Err(io::Error::other(format!("\"{}\" changed while it was being copied", f.path.name())));
            }
            info.files.push(SavedFile { path: f.path.clone(), size, sha256, modified_utc: modified.into(), attributes: Marks::default() });
        }
        for path in chosen.iter().filter_map(|g| g.registry.as_ref()) {
            if let Some(key) = self.registry.read(path)? {
                info.registry.push(SavedKey { path: path.clone(), key });
            }
        }
        let count = info.files.len() + info.registry.len();
        if count == 0 {
            return Err(io::Error::other("there are no saves to export"));
        }
        zip.start_file(INFO, options)?;
        zip.write_all(&serde_json::to_vec_pretty(&info)?)?;
        zip.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        Ok(count)
    }

    /// Removes unpacked files that a crash left behind.
    pub fn clean_up(&self) {
        for e in fs::read_dir(&self.staging).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("import-") && e.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }

    /// Opens and checks a save file. Changes nothing in the game's folders.
    pub fn open(&self, file: &Path, game: &Game, data: &GameData, scanner: &Scanner) -> Result<Preview, Trouble> {
        self.open_inner(file, game, data, scanner).map_err(|e| match e.downcast::<Trouble>() {
            Ok(t) => *t,
            Err(e) => Trouble::unchanged(format!("This file can't be used. Pick a .zip that was made with Export saves. ({e})")),
        })
    }

    fn open_inner(&self, file: &Path, game: &Game, data: &GameData, scanner: &Scanner) -> Result<Preview, Box<dyn std::error::Error>> {
        let mut zip = ZipArchive::new(BufReader::new(File::open(file)?))?;
        if zip.len() > MAX_FILES {
            return Err("it holds far too many files".into());
        }
        let info = read_info(&mut zip)?;
        // A game that isn't in the list goes by the name the user gave it, and that can change. Its saves still only go
        // to places that the user added.
        if info.game != data.name && data.has_locations() {
            return Err(Trouble::unchanged(format!(
                "This file holds saves for \"{}\", not for \"{}\". Open that game's page to import it.",
                info.game, data.name
            ))
            .into());
        }
        // Two entries that differ only in capitals can't both be right.
        let mut entries: HashMap<String, Option<usize>> = HashMap::new();
        for i in 0..zip.len() {
            let name = names::fold(&zip.by_index_raw(i)?.name()?);
            entries.entry(name).and_modify(|e| *e = None).or_insert(Some(i));
        }
        let total: u128 = info.files.iter().map(|f| f.size as u128).sum();
        if total > MAX_TOTAL as u128 {
            return Err("its sizes don't add up".into());
        }
        let staging = Staging(self.staging.join(format!("import-{}", uuid::Uuid::new_v4().simple())));
        fs::create_dir_all(&staging.0)?;
        if self.ops.free_space(&staging.0) < total as u64 + 100 * 1024 * 1024 {
            return Err(Trouble::unchanged("There isn't enough free space to unpack these saves.").into());
        }

        let guard = scanner.guard(game);
        let roots = &guard.roots;
        let added = scanner.added_templates(game, &guard);
        let listed: Vec<_> = scanner.templates(game, data, roots).into_iter().filter_map(|(l, t)| Some((l, t.ok()?))).collect();
        let templates: Vec<(&Location, &Template)> = listed.iter().map(|(l, t)| (*l, t)).chain(added.iter().map(|(l, t)| (l, t))).collect();
        let mut out = Preview { files: vec![], registry: vec![], left_out: vec![], replaces: HashSet::new(), moved_account: false, staging, info };
        let mut targets = HashSet::new();
        for f in &out.info.files {
            let mut skip = |why: &str| out.left_out.push(Skipped::new(&f.path.relative, why));
            if !roots.is_plain(&f.path) {
                skip("its path isn't a plain one");
                continue;
            }
            if f.path.steps().iter().any(|s| is_program(s)) {
                skip("it's a program or script, not a save");
                continue;
            }
            // Settings inside the install folder came with the game, so nobody's file may replace them.
            let settings_only = |l: &Location| l.settings && !l.save;
            let cover: Vec<&Template> =
                templates.iter().filter(|(l, t)| t.covers(&f.path, roots) && !(settings_only(l) && f.path.anchor == Anchor::Install)).map(|(_, t)| *t).collect();
            if cover.is_empty() {
                skip("this game doesn't keep saves there");
                continue;
            }
            let mine = cover.iter().find_map(|t| to_this_account(t, &f.path, roots));
            let moved = mine.is_some();
            let path = mine.unwrap_or_else(|| f.path.clone());
            let Some(full) = roots.resolve(&path) else {
                skip("the folder it belongs in isn't on this computer");
                continue;
            };
            if let Some(why) = guard.check(path.anchor, &full) {
                skip(&why);
                continue;
            }
            if !targets.insert(names::path_key(&full, true)) {
                skip("it's in there twice");
                continue;
            }
            let damaged = "a save inside is missing or damaged";
            let at = entries.get(&names::fold(&entry_name(&f.path))).copied().flatten().ok_or(damaged)?;
            let source = out.staging.0.join(out.files.len().to_string());
            let mut to = File::create_new(&source)?;
            let (sha, size) = file_ops::copy_hashed(&mut zip.by_index(at)?, &mut to, f.size)?;
            if sha != f.sha256 || size != f.size {
                return Err(damaged.into());
            }
            if full.exists() {
                out.replaces.insert(full);
            }
            out.moved_account |= moved;
            out.files.push(FileToWrite { path, source, sha256: sha, modified: sensible(f.modified_utc), marks: Marks::default() });
        }

        let own_registry = game.folders.is_none() && roots.folders.systems().contains(&System::Windows);
        for k in &out.info.registry {
            let allowed = data.registry.iter().any(|l| !(l.settings && !l.save) && l.applies(System::Windows, game.store) && registry::same(&l.path, &k.path));
            let why = if !own_registry {
                Some("it belongs in the Windows registry, which this version can only change on Windows itself")
            } else if !allowed {
                Some("this game doesn't keep saves there")
            } else {
                registry::refusal(&k.path).or_else(|| (!is_plain_key(&k.key, 0)).then_some("it's written in a way this app doesn't use"))
            };
            match why {
                Some(why) => out.left_out.push(Skipped::new(&k.path, why)),
                None => out.registry.push(k.clone()),
            }
        }
        if out.files.is_empty() && out.registry.is_empty() {
            let why = out.left_out.first().map(|s| format!(" The first one was left out because {}.", s.reason)).unwrap_or_default();
            return Err(Trouble::unchanged(format!("Nothing in this file can be used for this game.{why}")).into());
        }
        Ok(out)
    }
}

/// Reads a finished file from start to end, the way an import would.
fn check_pack(file: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(file)?))?;
    for f in read_info(&mut zip)?.files {
        let (sha, size) = file_ops::copy_hashed(&mut zip.by_name(&entry_name(&f.path))?, &mut io::sink(), f.size)?;
        if sha != f.sha256 || size != f.size {
            return Err(format!("\"{}\" didn't come out the same", f.path.name()).into());
        }
    }
    Ok(())
}

fn read_info(zip: &mut ZipArchive<BufReader<File>>) -> Result<PackInfo, Box<dyn std::error::Error>> {
    let Ok(mut entry) = zip.by_name(INFO) else { return Err("it wasn't made by Game Manager".into()) };
    let mut text = vec![];
    file_ops::copy_hashed(&mut entry, &mut text, MAX_INFO)?;
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Version {
        version: u32,
    }
    if serde_json::from_slice::<Version>(&text).is_ok_and(|v| v.version != 1) {
        return Err(Trouble::unchanged("This file was made by a newer version of Game Manager. Update the app first.").into());
    }
    serde_json::from_slice(&text).map_err(|_| "its description is damaged".into())
}

/// Dates that make no sense are replaced by today.
fn sensible(t: DateTime<Utc>) -> SystemTime {
    if (1990..2200).contains(&t.year()) { t.into() } else { SystemTime::now() }
}

fn is_plain_key(key: &RegKey, depth: usize) -> bool {
    depth < 32 && key.keys.iter().all(|k| !k.name.is_empty() && !k.name.contains(['/', '\\', '\0']) && is_plain_key(k, depth + 1))
}

/// Many games keep saves in a folder named after the account number. If the number in the file isn't on this computer
/// and exactly one other is, the save goes there. With several, it isn't guessed.
fn to_this_account(template: &Template, path: &DataPath, roots: &Roots) -> Option<DataPath> {
    let at = template.user_id_step(path, roots)?;
    let steps = path.steps();
    if at + 1 >= steps.len() {
        return None;
    }
    let with = |id: &str| {
        let mut s = steps.clone();
        s[at] = id;
        DataPath::new(path.anchor, s.join("/"))
    };
    let mut parent = roots.get(path.anchor)?.to_path_buf();
    if at > 0 {
        parent = roots.resolve(&DataPath::new(path.anchor, steps[..at].join("/")))?;
    }
    if parent.join(steps[at]).exists() {
        return None;
    }
    let mut mine: Vec<DataPath> = fs::read_dir(parent)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.bytes().filter(u8::is_ascii_digit).count() >= 5)
        .map(|n| with(&n))
        .filter(|p| template.user_id_step(p, roots) == Some(at))
        .collect();
    if mine.len() == 1 { mine.pop() } else { None }
}

/// Where an exported file goes for the name that was picked. The system's dialog asks before it replaces a file, but only
/// about the name it saw, so one that gets its ending here never lands on another file.
pub fn export_target(picked: &Path) -> PathBuf {
    if picked.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return picked.to_path_buf();
    }
    let name = picked.file_name().unwrap_or_default().to_string_lossy();
    let free = |p: &PathBuf| fs::symlink_metadata(p).is_err();
    let first = picked.with_file_name(format!("{name}.zip"));
    if free(&first) {
        return first;
    }
    (2..).map(|i| picked.with_file_name(format!("{name} ({i}).zip"))).find(free).unwrap_or(first)
}

/// A sensible name for the exported file.
pub fn suggested_name(game: &str) -> String {
    let clean: String = game.chars().filter(|c| !c.is_control() && !"/\\:*?\"<>|".contains(*c)).collect();
    format!("{} saves {}.zip", clean.trim().trim_start_matches('.'), chrono::Local::now().format("%Y-%m-%d"))
}

