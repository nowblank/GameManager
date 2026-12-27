//! Finds out whether a game is running.

use crate::names;
use crate::stores::Game;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

pub trait RunningPrograms: Send + Sync {
    /// The name of a running program that belongs to this game. An error means that nobody can tell.
    fn find(&self, game: &Game) -> io::Result<Option<String>>;
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub name: String,
    pub path: Option<PathBuf>,
    /// The command it was started with.
    pub command: Vec<String>,
}

pub struct Programs<F>(pub F);

impl<F: Fn() -> io::Result<Vec<Program>> + Send + Sync> RunningPrograms for Programs<F> {
    fn find(&self, game: &Game) -> io::Result<Option<String>> {
        find_in(&(self.0)()?, game)
    }
}

/// Every program that runs on this computer now.
pub fn all() -> io::Result<Vec<Program>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut s = System::new().map_err(|e| io::Error::other(format!("{e:?}")))?;
    let what = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always).with_cmd(UpdateKind::Always).without_tasks();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    let me = std::process::id();
    // This app itself is always running, and never alone. A list that says otherwise wasn't really read.
    if s.processes().len() < 2 || !s.processes().keys().any(|id| id.as_u32() == me) {
        return Err(io::Error::other("the list of running programs is empty"));
    }
    Ok(s.processes()
        .iter()
        .filter(|(id, _)| id.as_u32() != me)
        .map(|(_, p)| Program {
            name: p.name().to_string_lossy().into_owned(),
            path: p.exe().filter(|e| !e.as_os_str().is_empty()).map(Path::to_path_buf),
            command: p.cmd().iter().map(|c| c.to_string_lossy().into_owned()).collect(),
        })
        .collect())
}

fn is_exe(name: &str) -> bool {
    names::fold(name).ends_with(".exe")
}

fn last_step(text: &str) -> &str {
    text.rsplit(['/', '\\']).next().unwrap_or(text)
}

fn find_in(programs: &[Program], game: &Game) -> io::Result<Option<String>> {
    let Some(dir) = game.install.as_deref() else { return Ok(None) };
    // A game folder can be a link to another drive, while the system names the real place of a running program.
    let real = names::real_path(dir).filter(|r| !names::same_path(r, dir, true));
    // What Windows programs the game has, looked up only when needed.
    let mut own: Option<HashSet<String>> = None;
    let mut is_own = |name: &str| {
        if own.is_none() {
            own = Some(exes_in(dir)?);
        }
        io::Result::Ok(own.as_ref().is_some_and(|o| o.contains(&names::fold(name))))
    };
    for p in programs {
        if let Some(path) = &p.path
            && [Some(dir), real.as_deref()].into_iter().flatten().any(|d| names::is_inside(path, d, true))
        {
            return Ok(Some(path.file_name().unwrap_or_default().to_string_lossy().into_owned()));
        }
        // In Proton and Wine the program is Wine itself, and the game is in the command.
        if let Some(exe) = p.command.iter().take(8).map(|c| last_step(c)).find(|c| is_exe(c))
            && (cfg!(not(windows)) || p.path.is_none())
            && is_own(exe)?
        {
            return Ok(Some(exe.to_owned()));
        }
        // Protected games hide their path, so compare the program's name with what is in the game's folder.
        if p.path.is_none() {
            let name = if is_exe(&p.name) { p.name.clone() } else { format!("{}.exe", p.name) };
            if is_own(&name)? {
                return Ok(Some(p.name.clone()));
            }
        }
    }
    Ok(None)
}

fn exes_in(dir: &Path) -> io::Result<HashSet<String>> {
    // A game that is gone has no programs. One that can't be read may well have some.
    match std::fs::read_dir(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut out = HashSet::new();
    let mut waiting = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = waiting.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 100_000 {
                return Ok(out);
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && depth < 6 {
                waiting.push((e.path(), depth + 1));
            } else if let Some(n) = e.file_name().to_str().filter(|n| t.is_file() && is_exe(n)) {
                out.insert(names::fold(n));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_real_list_can_be_read() {
        assert!(!super::all().unwrap().is_empty());
    }
}
