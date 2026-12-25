//! Finds out whether a game is running.

use crate::names;
use crate::stores::Game;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub trait RunningPrograms: Send + Sync {
    /// The name of a running program that belongs to this game.
    fn find(&self, game: &Game) -> Option<String>;
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub name: String,
    pub path: Option<PathBuf>,
    /// The command it was started with.
    pub command: Vec<String>,
}

pub struct Programs<F>(pub F);

impl<F: Fn() -> Vec<Program> + Send + Sync> RunningPrograms for Programs<F> {
    fn find(&self, game: &Game) -> Option<String> {
        find_in(&(self.0)(), game)
    }
}

/// Every program that runs on this computer now.
pub fn all() -> Vec<Program> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(mut s) = System::new() else { return vec![] };
    let what = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always).with_cmd(UpdateKind::Always).without_tasks();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    let me = std::process::id();
    s.processes()
        .iter()
        .filter(|(id, _)| id.as_u32() != me)
        .map(|(_, p)| Program {
            name: p.name().to_string_lossy().into_owned(),
            path: p.exe().filter(|e| !e.as_os_str().is_empty()).map(Path::to_path_buf),
            command: p.cmd().iter().map(|c| c.to_string_lossy().into_owned()).collect(),
        })
        .collect()
}

fn is_exe(name: &str) -> bool {
    names::fold(name).ends_with(".exe")
}

fn last_step(text: &str) -> &str {
    text.rsplit(['/', '\\']).next().unwrap_or(text)
}

fn find_in(programs: &[Program], game: &Game) -> Option<String> {
    let dir = game.install.as_deref()?;
    // What Windows programs the game has, looked up only when needed.
    let mut own: Option<HashSet<String>> = None;
    let mut is_own = |name: &str| own.get_or_insert_with(|| exes_in(dir)).contains(&names::fold(name));
    for p in programs {
        if let Some(path) = &p.path
            && names::is_inside(path, dir, true)
        {
            return Some(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        }
        // In Proton and Wine the program is Wine itself, and the game is in the command.
        if let Some(exe) = p.command.iter().take(8).map(|c| last_step(c)).find(|c| is_exe(c))
            && (cfg!(not(windows)) || p.path.is_none())
            && is_own(exe)
        {
            return Some(exe.to_owned());
        }
        // Protected games hide their path, so compare the program's name with what is in the game's folder.
        if p.path.is_none() {
            let name = if is_exe(&p.name) { p.name.clone() } else { format!("{}.exe", p.name) };
            if is_own(&name) {
                return Some(p.name.clone());
            }
        }
    }
    None
}

fn exes_in(dir: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut waiting = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = waiting.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 100_000 {
                return out;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && depth < 6 {
                waiting.push((e.path(), depth + 1));
            } else if let Some(n) = e.file_name().to_str().filter(|n| t.is_file() && is_exe(n)) {
                out.insert(names::fold(n));
            }
        }
    }
    out
}
