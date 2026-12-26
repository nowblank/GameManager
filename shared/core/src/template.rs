//! One location from the list, such as `<winAppData>/Some Game/*.ini`, turned into a starting folder and steps.
//! The app only ever looks inside that starting folder.

use crate::folders::{Anchor, DataPath, Roots};
use crate::{System, names};
use regex::{Regex, RegexBuilder};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// What a template needs to know about the game it is used for.
pub struct Context<'a> {
    pub store_game_id: Option<String>,
    pub is_steam: bool,
    pub roots: &'a Roots,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Debug)]
pub struct TooManyFiles;

#[derive(Debug)]
enum Step {
    Literal(String),
    Wild(Wild),
    AnyDepth,
}

#[derive(Debug)]
struct Wild {
    regex: Regex,
    has_user_id: bool,
    only_user_id: bool,
    /// Real letters or digits in the name before its extension ("*.sav" has none).
    fixed: usize,
    has_any_fixed: bool,
}

#[derive(Debug)]
pub struct Template {
    pub anchor: Anchor,
    steps: Vec<Step>,
    ignore_case: bool,
    /// The names as they were written, to show to the user.
    names: Vec<String>,
}

const MAX_DEPTH: usize = 24;
const MAX_VISITED: usize = 200_000;
const USER_ID: &str = "<storeuserid>";

const WINDOWS: &[(&str, Anchor)] = &[
    ("<winAppData>", Anchor::Roaming),
    ("<winLocalAppDataLow>", Anchor::LocalLow),
    ("<winLocalAppData>", Anchor::Local),
    ("<winDocuments>", Anchor::Documents),
    ("<winProgramData>", Anchor::ProgramData),
    ("<winPublic>", Anchor::Public),
    ("<home>/AppData/LocalLow", Anchor::LocalLow),
    ("<home>/AppData/Local", Anchor::Local),
    ("<home>/AppData/Roaming", Anchor::Roaming),
    ("<home>/Documents", Anchor::Documents),
    ("<home>/Saved Games", Anchor::SavedGames),
    ("<home>", Anchor::Home),
];

const LINUX: &[(&str, Anchor)] = &[
    ("<xdgConfig>", Anchor::UserConfig),
    ("<xdgData>", Anchor::UserData),
    ("<home>/.config", Anchor::UserConfig),
    ("<home>/.local/share", Anchor::UserData),
    ("<home>/Documents", Anchor::UserDocuments),
    ("<home>", Anchor::UserHome),
];

/// Games made with tools from Linux use its two folders on a Mac too.
const MAC: &[(&str, Anchor)] = &[
    ("<home>/Library", Anchor::UserLibrary),
    ("<home>/.config", Anchor::UserConfig),
    ("<home>/.local/share", Anchor::UserData),
    ("<home>/Documents", Anchor::UserDocuments),
    ("<home>", Anchor::UserHome),
];

const ANYWHERE: &[(&str, Anchor)] = &[("<base>", Anchor::Install), ("<root>/<game>", Anchor::Install), ("<root>/userdata", Anchor::Steam)];

/// The way the list would write this place, to look it up there.
pub fn list_text(anchor: Anchor, relative: &str) -> Option<String> {
    let (prefix, _) = WINDOWS.iter().chain(LINUX).chain(MAC).find(|(_, a)| *a == anchor)?;
    Some(format!("{prefix}/{relative}"))
}

fn strip_prefix_no_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// Replaces `<name>` whatever its capitals.
fn replace_tag(text: &str, tag: &str, with: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.to_ascii_lowercase().find(tag) {
        out.push_str(&rest[..at]);
        out.push_str(with);
        rest = &rest[at + tag.len()..];
    }
    out + rest
}

impl Template {
    /// Reads a location. The error is a plain reason why the app won't use it.
    pub fn parse(raw: &str, system: System, cx: &Context) -> Result<Template, &'static str> {
        const WHOLE: &str = "it points at a whole main folder";
        let path = raw.replace('\\', "/");
        let path = path.trim_end_matches('/');
        let own = match system {
            System::Windows => WINDOWS,
            System::Linux => LINUX,
            System::Mac => MAC,
        };
        for (prefix, anchor) in own.iter().chain(ANYWHERE).copied() {
            let Some(rest) = strip_prefix_no_case(path, prefix) else { continue };
            if rest.is_empty() {
                return Err(WHOLE);
            }
            let Some(rest) = rest.strip_prefix('/') else { continue };
            if anchor == Anchor::Steam && !cx.is_steam {
                return Err("it's for the Steam version");
            }
            let rest = if anchor == Anchor::Steam { format!("userdata/{rest}") } else { rest.to_owned() };
            let ignore_case = cx.roots.ignores_case(anchor);
            let mut steps = vec![];
            let mut names = vec![];
            for name in rest.split('/').filter(|n| !n.is_empty()) {
                let step = make_step(name, anchor, ignore_case, cx).ok_or("it's written in a way this app doesn't use")?;
                if matches!(step, Step::AnyDepth) && matches!(steps.last(), Some(Step::AnyDepth)) {
                    continue;
                }
                steps.push(step);
                names.push(if name.eq_ignore_ascii_case(USER_ID) { "(account number)".to_owned() } else { name.to_owned() });
            }
            if steps.is_empty() {
                return Err(WHOLE);
            }
            if too_broad(anchor, &steps, cx) {
                return Err("it's too broad and could match other things");
            }
            return Ok(Template { anchor, steps, ignore_case, names });
        }
        Err("it's outside the folders this app works in")
    }

    /// Exactly this place and what is inside it. For places the user picked, where "*" is only a character in a name.
    pub fn exact(path: &DataPath, roots: &Roots) -> Template {
        let names: Vec<String> = path.steps().into_iter().map(str::to_owned).collect();
        Template { anchor: path.anchor, steps: names.iter().cloned().map(Step::Literal).collect(), ignore_case: roots.ignores_case(path.anchor), names }
    }

    /// The place as a full path, with the wildcards still in it.
    pub fn shown(&self, root: &Path) -> PathBuf {
        let end = self.names.iter().rposition(|n| n != "**").map_or(0, |i| i + 1);
        root.join(self.names[..end].iter().collect::<PathBuf>())
    }

    /// Everything on disk that this location points at. Links are never followed.
    pub fn find(&self, root: &Path) -> Result<Vec<Match>, TooManyFiles> {
        let mut walk = Walk { template: self, found: BTreeMap::new(), visited: 0 };
        walk.go(&names::tidy(root), 0, 0)?;
        Ok(walk.found.into_values().collect())
    }

    /// True when the path is this location or something inside it. Doesn't look at the disk.
    pub fn covers(&self, path: &DataPath, roots: &Roots) -> bool {
        path.anchor == self.anchor && roots.is_plain(path) && self.matches(&path.steps(), 0, 0, &mut None)
    }

    /// Which step holds the player's account number, so an imported save can go to this computer's account.
    pub fn user_id_step(&self, path: &DataPath, roots: &Roots) -> Option<usize> {
        let mut at = None;
        (path.anchor == self.anchor && roots.is_plain(path) && self.matches(&path.steps(), 0, 0, &mut at)).then_some(at).flatten()
    }

    fn matches(&self, path: &[&str], step: usize, name: usize, user_id: &mut Option<usize>) -> bool {
        let Some(s) = self.steps.get(step) else { return true };
        if matches!(s, Step::AnyDepth) {
            if step == self.steps.len() - 1 {
                return name > 0;
            }
            return (name..=path.len()).any(|skip| self.matches(path, step + 1, skip, user_id));
        }
        let Some(have) = path.get(name) else { return false };
        let ok = match s {
            Step::Literal(l) => names::same_name(l, have, self.ignore_case),
            Step::Wild(w) => w.regex.is_match(have),
            Step::AnyDepth => unreachable!(),
        };
        if !ok || !self.matches(path, step + 1, name + 1, user_id) {
            return false;
        }
        if matches!(s, Step::Wild(Wild { only_user_id: true, .. })) {
            *user_id = Some(name);
        }
        true
    }
}

fn make_step(name: &str, anchor: Anchor, ignore_case: bool, cx: &Context) -> Option<Step> {
    if name == "**" {
        return Some(Step::AnyDepth);
    }
    let mut name = name.to_owned();
    let lower = name.to_ascii_lowercase();
    if lower.contains("<osusername>") {
        let user = if anchor.is_windows() { &cx.roots.folders.windows_user } else { &cx.roots.folders.user };
        if user.is_empty() {
            return None;
        }
        name = replace_tag(&name, "<osusername>", user);
    }
    if lower.contains("<storegameid>") {
        name = replace_tag(&name, "<storegameid>", cx.store_game_id.as_deref().filter(|i| !i.is_empty())?);
    }

    let has_user_id = name.to_ascii_lowercase().contains(USER_ID);
    let plain = replace_tag(&name, USER_ID, "");
    if plain.contains(['<', '>']) {
        return None;
    }
    if !has_user_id && !name.contains(['*', '?']) {
        return names::is_plain_name(&name, cx.roots.windows_names(anchor)).then_some(Step::Literal(name));
    }
    if plain.contains([':', '"', '|']) {
        return None;
    }

    let mut pattern = String::from("^");
    let mut rest = name.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some(after) = strip_prefix_no_case(rest, USER_ID) {
            pattern.push_str("[A-Za-z0-9_-]*[0-9][A-Za-z0-9_-]*");
            rest = after;
            continue;
        }
        match c {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            _ => pattern.push_str(&regex::escape(&c.to_string())),
        }
        rest = &rest[c.len_utf8()..];
    }
    pattern.push('$');
    let stem = plain.rsplit_once('.').map_or(plain.as_str(), |(s, _)| s);
    Some(Step::Wild(Wild {
        regex: RegexBuilder::new(&pattern).case_insensitive(ignore_case).dot_matches_new_line(true).build().ok()?,
        has_user_id,
        only_user_id: has_user_id && plain.is_empty(),
        fixed: stem.chars().filter(|c| c.is_alphanumeric()).count(),
        has_any_fixed: plain.chars().any(char::is_alphanumeric),
    }))
}

/// True unless the step says something about one particular game.
fn names_nothing(step: Option<&Step>) -> bool {
    match step {
        Some(Step::Literal(_)) => false,
        Some(Step::Wild(w)) => w.fixed < 3,
        _ => true,
    }
}

fn too_broad(anchor: Anchor, steps: &[Step], cx: &Context) -> bool {
    match anchor {
        Anchor::Steam => {
            let user = matches!(steps.get(1), Some(Step::Wild(Wild { has_user_id: true, .. })));
            let game = matches!(steps.get(2), Some(Step::Literal(id)) if Some(id) == cx.store_game_id.as_ref());
            !(user && game)
        }
        Anchor::Install => {
            !steps.iter().any(|s| matches!(s, Step::Literal(_))) && !matches!(steps.last(), Some(Step::Wild(Wild { has_any_fixed: true, .. })))
        }
        // Library holds shelves ("Preferences") with something from every program, so the second name counts too.
        Anchor::UserLibrary => !matches!(steps[0], Step::Literal(_)) || (steps.len() > 1 && names_nothing(steps.get(1))),
        // In a folder shared by every program, the first step has to name the game.
        _ => names_nothing(steps.first()),
    }
}

struct Walk<'a> {
    template: &'a Template,
    found: BTreeMap<String, Match>,
    visited: usize,
}

impl Walk<'_> {
    fn take(&mut self, path: PathBuf, is_dir: bool) {
        self.found.entry(names::path_key(&path, names::HOST_FOLDS)).or_insert(Match { path, is_dir });
    }

    fn go(&mut self, folder: &Path, index: usize, depth: usize) -> Result<(), TooManyFiles> {
        if depth > MAX_DEPTH {
            return Ok(());
        }
        let steps = &self.template.steps;
        let last = index == steps.len() - 1;
        match &steps[index] {
            Step::Literal(name) => {
                for (path, is_dir) in self.literal(folder, name)? {
                    if last {
                        self.take(path, is_dir);
                    } else if is_dir {
                        self.go(&path, index + 1, depth + 1)?;
                    }
                }
            }
            Step::Wild(w) => {
                for (path, name, is_dir) in self.entries(folder)? {
                    if !w.regex.is_match(&name) {
                        continue;
                    }
                    // "*.ini" right inside a shared folder may pick up files, never whole folders.
                    if is_dir && index == 0 && last && !self.template.anchor.is_game_folder() && !w.has_user_id {
                        continue;
                    }
                    if last {
                        self.take(path, is_dir);
                    } else if is_dir {
                        self.go(&path, index + 1, depth + 1)?;
                    }
                }
            }
            Step::AnyDepth => {
                if last {
                    self.take(folder.to_path_buf(), true);
                    return Ok(());
                }
                self.go(folder, index + 1, depth)?;
                for (path, _, is_dir) in self.entries(folder)? {
                    if is_dir {
                        self.go(&path, index, depth + 1)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The entries with this name. Inside Proton there can be several that differ only in capitals.
    fn literal(&mut self, folder: &Path, name: &str) -> Result<Vec<(PathBuf, bool)>, TooManyFiles> {
        if self.template.ignore_case && !names::HOST_FOLDS {
            let want = names::fold(name);
            return Ok(self.entries(folder)?.into_iter().filter(|(_, n, _)| names::fold(n) == want).map(|(p, _, d)| (p, d)).collect());
        }
        let mut path = folder.join(name);
        let found = fs::symlink_metadata(&path);
        if found.is_ok() && names::HOST_FOLDS {
            // Use the capitals on the disk, not those in the list, so that a restored file keeps its name.
            let want = names::fold(name);
            let real = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.file_name()).find(|n| n.to_str().is_some_and(|n| names::fold(n) == want));
            path = real.map_or(path, |n| folder.join(n));
        }
        Ok(match found {
            // A link is still reported, so that the guard can turn it away and say why.
            Ok(m) if names::is_link(&m) => vec![(path, false)],
            Ok(m) => vec![(path, m.is_dir())],
            Err(_) => vec![],
        })
    }

    fn entries(&mut self, folder: &Path) -> Result<Vec<(PathBuf, String, bool)>, TooManyFiles> {
        let mut out = vec![];
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            self.visited += 1;
            if self.visited > MAX_VISITED {
                return Err(TooManyFiles);
            }
            let (Ok(t), Ok(name)) = (e.file_type(), e.file_name().into_string()) else { continue };
            if !t.is_symlink() {
                out.push((e.path(), name, t.is_dir()));
            }
        }
        out.sort();
        Ok(out)
    }
}
