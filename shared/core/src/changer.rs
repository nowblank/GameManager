//! Makes every change the app offers, always in the same order: check, copy to a backup, verify the copy, and only
//! then change anything. If a step fails, everything already done is put back.

use crate::backup::{Backup, BackupStore, Reason, SavedFile, SavedKey, State};
use crate::file_ops::{self, FileOps, Marks, patiently};
use crate::folders::{Anchor, DataPath, Roots};
use crate::guard::Guard;
use crate::names;
use crate::registry::{self, Registry};
use crate::running::RunningPrograms;
use crate::scan::{Group, Scan};
use crate::stores::Game;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const SPARE_SPACE: u64 = 100 * 1024 * 1024;

/// A step that couldn't be done, in words for the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble {
    pub text: String,
    /// True when everything is as it was before the user pressed the button.
    pub nothing_changed: bool,
}

impl Trouble {
    pub fn unchanged(text: impl Into<String>) -> Trouble {
        Trouble { text: text.into(), nothing_changed: true }
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Trouble {}

type Outcome<T> = Result<T, Trouble>;

/// A file to put in place, from a checked source outside the game's folders.
#[derive(Clone, Debug)]
pub struct FileToWrite {
    pub path: DataPath,
    pub source: PathBuf,
    pub sha256: String,
    pub modified: SystemTime,
    pub marks: Marks,
}

pub struct Changer<'a> {
    pub backups: &'a BackupStore,
    pub registry: &'a dyn Registry,
    pub ops: &'a dyn FileOps,
    pub running: &'a dyn RunningPrograms,
    /// Told which files changed, for systems that remember settings elsewhere too.
    pub after: fn(&[PathBuf]),
}

/// Size and time of a file, to notice when it changes under our hands.
type Stamp = (u64, SystemTime);

fn stamp(path: &Path) -> io::Result<Stamp> {
    let m = fs::symlink_metadata(path)?;
    Ok((m.len(), m.modified()?))
}

fn short_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn check_place(guard: &Guard, anchor: Anchor, full: &Path) -> Outcome<()> {
    match guard.check(anchor, full) {
        Some(why) => Err(Trouble::unchanged(format!("The app won't touch {}, because {why}. Nothing was changed.", full.display()))),
        None => Ok(()),
    }
}

fn check_key(path: &str) -> Outcome<()> {
    match registry::refusal(path) {
        Some(why) => Err(Trouble::unchanged(format!("The app won't touch {path}, because {why}. Nothing was changed."))),
        None => Ok(()),
    }
}

fn moved_on(full: &Path) -> io::Error {
    io::Error::other(format!("\"{}\" changed while the app was working. Close the game and its launcher, then try again", short_name(full)))
}

/// A full sentence out of an error's own words.
fn sentence(e: &dyn fmt::Display) -> String {
    let mut text = e.to_string();
    if let Some(first) = text.get(..1) {
        text = first.to_uppercase() + &text[1..];
    }
    if !text.ends_with('.') {
        text.push('.');
    }
    text
}

/// What has been done so far, so it can be taken back.
#[derive(Default)]
struct Progress {
    files: Vec<SavedFile>,
    keys: Vec<SavedKey>,
    added: Vec<PathBuf>,
    added_keys: Vec<String>,
}

impl Changer<'_> {
    // ---- The buttons that clear something ----

    pub fn clear(&self, game: &Game, scan: &Scan, chosen: &[Group], guard: &Guard, reason: Reason) -> Outcome<Backup> {
        if chosen.iter().any(|g| !reason.takes(g.kind)) {
            return Err(Trouble::unchanged("This button only ever takes its own kind of data. Nothing was changed."));
        }
        let _mine = self.backups.one_at_a_time();
        self.stop_if_running(game)?;

        let mut seen = HashSet::new();
        let mut files: Vec<_> = chosen.iter().flat_map(|g| &g.files).filter(|f| seen.insert(names::path_key(&f.full, names::HOST_FOLDS))).collect();
        let mut keys: Vec<&String> = chosen.iter().filter_map(|g| g.registry.as_ref()).collect();
        // A key inside another chosen key goes with it.
        let all_keys = keys.clone();
        let mut seen = HashSet::new();
        keys.retain(|k| !all_keys.iter().any(|o| registry::is_inside(k, o)) && seen.insert(names::fold(k)));
        for f in &files {
            check_place(guard, f.path.anchor, &f.full)?;
        }
        for k in &keys {
            check_key(k)?;
        }
        files.retain(|f| exists(&f.full));
        self.stop_if_in_use(files.iter().map(|f| f.full.clone()).collect())?;

        let work: Vec<_> = files.iter().map(|f| (f.path.clone(), f.full.clone())).collect();
        let keys: Vec<String> = keys.into_iter().cloned().collect();
        let includes_saves = chosen.iter().any(|g| g.kind.may_be_save());
        let (mut backup, stamps) = self.make_backup(game, &scan.data_name, &work, &keys, guard, reason, includes_saves)?;
        if backup.is_empty() {
            let _ = self.backups.delete(&backup.id);
            return Err(Trouble::unchanged("There was nothing left to clear."));
        }
        backup.state = State::Changing;
        self.save_before_change(&backup)?;

        let mut done = Progress::default();
        let mut removed = vec![];
        let outcome = (|| -> io::Result<()> {
            self.stop_if_running(game).map_err(io::Error::other)?;
            for (saved, (_, full)) in backup.files.iter().zip(&work) {
                check_place(guard, saved.path.anchor, full).map_err(io::Error::other)?;
                if !exists(full) {
                    continue;
                }
                patiently(|| {
                    // The game or a cloud sync wrote to it after it was copied, so the backup is already out of date.
                    if stamps.get(&saved.path) != Some(&stamp(full)?) {
                        return Err(moved_on(full));
                    }
                    self.ops.delete(full)
                })?;
                done.files.push(saved.clone());
                removed.push(full.clone());
            }
            for k in &backup.registry {
                done.keys.push(k.clone()); // Noted first: a half-deleted key has to be put back too.
                self.registry.delete_tree(&k.path)?;
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            let trouble = self.after_failure(&e, &backup, &scan.roots, done);
            (self.after)(&removed);
            return Err(trouble);
        }
        (self.after)(&removed);
        self.finish(&mut backup);
        remove_empty_folders(chosen, &removed, guard);
        Ok(backup)
    }

    // ---- Restore backup and Import saves ----

    pub fn restore(&self, game: &Game, backup: &Backup, guard: &Guard) -> Outcome<Backup> {
        // The rules for added places still hold for these: a system folder is refused, whatever a backup says.
        let guard = &guard.with_picked(&backup.picked);
        let mut files = vec![];
        self.backups.progress.start(backup.size());
        for f in &backup.files {
            if !guard.roots.is_plain(&f.path) {
                return Err(Trouble::unchanged("This backup's list of files is damaged, so nothing was restored."));
            }
            let source = self.backups.stored_file(&backup.id, &f.path);
            let good = stamp(&source).is_ok_and(|(size, _)| size == f.size) && file_ops::hash(&source).is_ok_and(|h| h == f.sha256);
            if !good {
                return Err(Trouble::unchanged(format!("The backup copy of \"{}\" is missing or damaged, so nothing was restored.", f.path.name())));
            }
            self.backups.progress.add(f.size);
            files.push(FileToWrite { path: f.path.clone(), source, sha256: f.sha256.clone(), modified: f.modified_utc.into(), marks: f.attributes });
        }
        let result = self.write(game, &backup.data_name, &files, &backup.registry, guard, Reason::BeforeRestore)?;
        if backup.state == State::Changing {
            // The files are back. If only this note fails, the app asks again at the next start.
            let _ = self.backups.save(&Backup { state: State::Done, ..backup.clone() });
        }
        Ok(result)
    }

    /// Puts files and registry values in place. Files that aren't mentioned are left alone.
    pub fn write(&self, game: &Game, data_name: &str, files: &[FileToWrite], keys: &[SavedKey], guard: &Guard, reason: Reason) -> Outcome<Backup> {
        let _mine = self.backups.one_at_a_time();
        self.stop_if_running(game)?;
        let roots = &guard.roots;
        let mut targets: Vec<(PathBuf, &FileToWrite)> = vec![];
        let mut seen = HashSet::new();
        for f in files {
            let full = roots.resolve(&f.path).ok_or_else(|| {
                Trouble::unchanged(match f.path.anchor {
                    Anchor::Install => "The game's install folder can't be found. Install the game first, then try again.",
                    a if a.is_windows() && !cfg!(windows) => "The game's Proton or Wine folder can't be found. Install the game and start it once, then try again.",
                    _ => "One of the files belongs in a folder that isn't on this computer, so nothing was changed.",
                })
            })?;
            check_place(guard, f.path.anchor, &full)?;
            if full.is_dir() {
                return Err(Trouble::unchanged(format!("There's a folder where the file \"{}\" should go, so nothing was changed.", short_name(&full))));
            }
            if !seen.insert(names::path_key(&full, roots.ignores_case(f.path.anchor))) {
                return Err(Trouble::unchanged("The same file is listed twice, so nothing was changed."));
            }
            targets.push((full, f));
        }
        for k in keys {
            check_key(&k.path)?;
        }
        if !keys.is_empty() && game.folders.is_some() {
            return Err(Trouble::unchanged("This version can't put registry values into a game's Proton or Wine folder, so nothing was changed."));
        }
        self.stop_if_in_use(targets.iter().map(|t| t.0.clone()).filter(|t| exists(t)).collect())?;
        self.check_space(roots, &targets)?;

        let existing: Vec<_> = targets.iter().filter(|(full, _)| exists(full)).map(|(full, f)| (f.path.clone(), full.clone())).collect();
        let key_paths: Vec<String> = keys.iter().map(|k| k.path.clone()).collect();
        let (mut backup, stamps) = self.make_backup(game, data_name, &existing, &key_paths, guard, reason, true)?;
        backup.state = State::Changing;
        backup.added = targets.iter().filter(|(full, _)| !exists(full)).map(|(_, f)| f.path.clone()).collect();
        self.save_before_change(&backup)?;

        let mut done = Progress::default();
        let size = |f: &FileToWrite| fs::metadata(&f.source).map_or(0, |m| m.len());
        self.backups.progress.start(files.iter().map(size).sum());
        let outcome = (|| -> io::Result<()> {
            for (full, f) in &targets {
                check_place(guard, f.path.anchor, full).map_err(io::Error::other)?;
                if let Some(parent) = full.parent() {
                    fs::create_dir_all(parent)?;
                }
                check_place(guard, f.path.anchor, full).map_err(io::Error::other)?;
                let old = backup.files.iter().find(|b| b.path == f.path);
                self.put_file(&f.source, full, &f.sha256, f.modified, f.marks, || {
                    // A file that is new or different since the backup isn't in the backup, so it must not be replaced.
                    let untouched = if exists(full) { old.is_some() && stamps.get(&f.path) == Some(&stamp(full)?) } else { true };
                    if untouched { Ok(()) } else { Err(moved_on(full)) }
                })?;
                match old {
                    Some(o) => done.files.push(o.clone()),
                    None => done.added.push(full.clone()),
                }
                self.backups.progress.add(size(f));
            }
            for k in keys {
                match backup.registry.iter().find(|b| registry::same(&b.path, &k.path)) {
                    Some(old) => done.keys.push(old.clone()),
                    None => done.added_keys.push(k.path.clone()),
                }
                self.registry.write(&k.path, &k.key)?;
            }
            Ok(())
        })();
        let trouble = outcome.err().map(|e| self.after_failure(&e, &backup, roots, done));
        (self.after)(&targets.iter().map(|t| t.0.clone()).collect::<Vec<_>>());
        if let Some(t) = trouble {
            return Err(t);
        }
        self.finish(&mut backup);
        // Nothing was there before, so there is nothing this backup could bring back.
        if backup.is_empty() {
            let _ = self.backups.delete(&backup.id);
        }
        Ok(backup)
    }

    // ---- After a crash or a power cut ----

    /// Backups whose work never finished. Half-made copies are thrown away: nothing was changed for those.
    pub fn find_interrupted(&self) -> Vec<Backup> {
        // A change that is still going on isn't an interrupted one, so wait for it.
        let _mine = self.backups.one_at_a_time();
        self.backups.sweep();
        let mut out = vec![];
        for b in self.backups.list() {
            match b.state {
                State::Changing => out.push(b),
                State::Copying => drop(self.backups.delete(&b.id)),
                State::Done => {}
            }
        }
        out
    }

    // ---- Parts ----

    fn stop_if_running(&self, game: &Game) -> Outcome<()> {
        match self.running.find(game) {
            // Not knowing counts as running, because changing files under a running game can ruin a save.
            Err(e) => Err(Trouble::unchanged(format!(
                "The app couldn't check whether {} is running, so it stopped. Try again, or restart the computer first. ({e})",
                game.name
            ))),
            Ok(Some(name)) => Err(Trouble::unchanged(format!("{} is still running ({name}). Close it, then try again.", game.name))),
            Ok(None) => Ok(()),
        }
    }

    fn stop_if_in_use(&self, files: Vec<PathBuf>) -> Outcome<()> {
        match self.ops.in_use(&files) {
            Some(f) => Err(Trouble::unchanged(format!(
                "Another program is using \"{}\". Close the game and its launcher, then try again. Nothing was changed.",
                short_name(&f)
            ))),
            None => Ok(()),
        }
    }

    fn check_space(&self, roots: &Roots, targets: &[(PathBuf, &FileToWrite)]) -> Outcome<()> {
        let mut need: HashMap<&Path, u64> = HashMap::new();
        for (full, f) in targets {
            // An added place can be on any drive. Its closest folder that exists says which one.
            let Some(on) = roots.get(f.path.anchor).or_else(|| full.ancestors().skip(1).find(|p| p.is_dir())) else { continue };
            *need.entry(on).or_default() += fs::metadata(&f.source).map_or(0, |m| m.len());
        }
        for (on, bytes) in need {
            if self.ops.free_space(on) < bytes + SPARE_SPACE {
                return Err(Trouble::unchanged(format!("There isn't enough free space. {} is needed. Nothing was changed.", names::size_text(bytes))));
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn make_backup(
        &self, game: &Game, data_name: &str, files: &[(DataPath, PathBuf)], keys: &[String], guard: &Guard, reason: Reason, includes_saves: bool,
    ) -> Outcome<(Backup, HashMap<DataPath, Stamp>)> {
        let mut backup = Backup {
            version: 1,
            id: BackupStore::new_id(&game.name, reason),
            game_key: game.key(),
            game_name: game.name.clone(),
            data_name: data_name.to_owned(),
            install_dir: game.install.clone(),
            places: game.folders.as_ref().map(|f| f.at.clone()).unwrap_or_default(),
            reason,
            created: chrono::Local::now().fixed_offset(),
            state: State::Copying,
            includes_saves,
            files: vec![],
            registry: vec![],
            added: vec![],
            picked: guard.added.iter().filter(|p| files.iter().any(|(d, full)| d.anchor == Anchor::Added && names::is_same_or_inside(full, p, names::HOST_FOLDS))).cloned().collect(),
        };
        let mut stamps = HashMap::new();
        let outcome = (|| -> io::Result<()> {
            let mut need = 0;
            for (_, full) in files {
                need += stamp(full)?.0;
            }
            fs::create_dir_all(&self.backups.folder)?;
            if self.ops.free_space(&self.backups.folder) < need + SPARE_SPACE {
                return Err(io::Error::other(format!("there isn't enough free space for it, and it needs {}", names::size_text(need))));
            }
            self.backups.save(&backup)?;
            self.backups.progress.start(need);
            for (path, full) in files {
                let before = stamp(full)?;
                let attributes = Marks::of(full)?;
                let sha256 = self.ops.copy_checked(full, &self.backups.stored_file(&backup.id, path))?;
                if stamp(full)? != before {
                    return Err(moved_on(full));
                }
                stamps.insert(path.clone(), before);
                self.backups.progress.add(before.0);
                backup.files.push(SavedFile { path: path.clone(), size: before.0, sha256, modified_utc: before.1.into(), attributes });
            }
            for k in keys {
                if let Some(key) = self.registry.read(k)? {
                    backup.registry.push(SavedKey { path: k.clone(), key });
                }
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => Ok((backup, stamps)),
            Err(e) => {
                let _ = self.backups.delete(&backup.id);
                Err(Trouble::unchanged(format!("The backup couldn't be made, so nothing was changed. {}", sentence(&e))))
            }
        }
    }

    fn save_before_change(&self, backup: &Backup) -> Outcome<()> {
        self.backups.save(backup).map_err(|e| {
            let _ = self.backups.delete(&backup.id);
            Trouble::unchanged(format!("The backup couldn't be finished, so nothing was changed. {}", sentence(&e)))
        })
    }

    fn finish(&self, backup: &mut Backup) {
        backup.state = State::Done;
        // The work itself is complete. If only this note fails, the app will ask about it at the next start.
        let _ = self.backups.save(backup);
    }

    /// Copies a file next to its place, checks it, and swaps it in with one step.
    fn put_file(
        &self, source: &Path, full: &Path, sha256: &str, modified: SystemTime, marks: Marks, last_check: impl Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        let mut temp = full.as_os_str().to_owned();
        temp.push(format!(".gm-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        let temp = PathBuf::from(temp);
        let outcome = (|| {
            if self.ops.copy_checked(source, &temp)? != sha256 {
                return Err(io::Error::other("a file changed while it was being copied"));
            }
            file_ops::set_modified(&temp, modified)?;
            patiently(|| {
                last_check()?;
                self.ops.move_into(&temp, full)
            })
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(&temp);
        } else {
            marks.put_on(full);
        }
        outcome
    }

    /// Undoes a half-done change. Returns the names of anything that couldn't be put back.
    fn put_back(&self, backup: &Backup, roots: &Roots, done: Progress) -> Vec<String> {
        let mut failed = vec![];
        for a in &done.added {
            if exists(a) && patiently(|| self.ops.delete(a)).is_err() {
                failed.push(short_name(a));
            }
        }
        for f in &done.files {
            let back = roots.resolve(&f.path).ok_or_else(|| io::Error::other("gone")).and_then(|full| {
                if let Some(parent) = full.parent() {
                    fs::create_dir_all(parent)?;
                }
                self.put_file(&self.backups.stored_file(&backup.id, &f.path), &full, &f.sha256, f.modified_utc.into(), f.attributes, || Ok(()))
            });
            if back.is_err() {
                failed.push(f.path.name().to_owned());
            }
        }
        for k in done.added_keys.iter().chain(done.keys.iter().map(|k| &k.path)) {
            // What is left of it goes first, so that values the failed step had added don't stay.
            let _ = self.registry.delete_tree(k);
        }
        for k in &done.keys {
            if self.registry.write(&k.path, &k.key).is_err() {
                failed.push(k.path.clone());
            }
        }
        failed
    }

    fn after_failure(&self, cause: &io::Error, backup: &Backup, roots: &Roots, done: Progress) -> Trouble {
        let why = if cause.kind() == io::ErrorKind::PermissionDenied {
            "The system didn't allow it. The files may belong to an administrator.".to_owned()
        } else {
            sentence(cause)
        };
        let failed = self.put_back(backup, roots, done);
        if !failed.is_empty() {
            let names = failed.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            return Trouble {
                text: format!("It stopped partway. {why} These couldn't be put back: {names}. They are safe in the backup, so press Restore on it to try again."),
                nothing_changed: false,
            };
        }
        if self.backups.delete(&backup.id).is_err() {
            let _ = self.backups.save(&Backup { state: State::Done, ..backup.clone() });
        }
        Trouble::unchanged(format!("It didn't work, and everything was put back as it was. {why}"))
    }
}

fn remove_empty_folders(groups: &[Group], removed: &[PathBuf], guard: &Guard) {
    // Folders inside the game's own install stay, even empty: the game may count on them being there.
    let tops: Vec<(&PathBuf, &Group)> = groups.iter().filter(|g| !g.anchor.is_game_folder()).filter_map(|g| Some((g.folder.as_ref()?, g))).collect();
    for file in removed {
        let mine = tops.iter().filter(|(t, _)| names::is_inside(file, t, names::HOST_FOLDS)).min_by_key(|(t, _)| t.components().count());
        let Some((top, group)) = mine else { continue };
        let mut at = file.parent();
        while let Some(dir) = at {
            // This refuses a folder that still holds anything.
            // The folder that the user picked stays, so that it's still there for the game and on the game's page.
            let picked = guard.added.iter().any(|p| names::is_same_or_inside(p, dir, names::HOST_FOLDS));
            if picked || !names::is_same_or_inside(dir, top, names::HOST_FOLDS) || guard.check(group.anchor, dir).is_some() || fs::remove_dir(dir).is_err() && dir.exists() {
                break;
            }
            at = dir.parent();
        }
    }
}
