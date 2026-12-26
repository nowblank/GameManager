//! Names and paths: comparing them, and telling plain ones from tricky ones.

use std::fs::{self, Metadata};
use std::path::{Component, Path, PathBuf};

/// True where the system itself treats "Save" and "save" as the same name.
pub const HOST_FOLDS: bool = cfg!(any(windows, target_os = "macos"));

pub fn fold(name: &str) -> String {
    name.to_lowercase()
}

pub fn same_name(a: &str, b: &str, ignore_case: bool) -> bool {
    a == b || (ignore_case && fold(a) == fold(b))
}

/// A form of the path that is equal for two spellings of the same place.
pub fn path_key(path: &Path, ignore_case: bool) -> String {
    let mut out = String::new();
    for c in path.components() {
        match c {
            Component::RootDir | Component::CurDir => {}
            other => out.push_str(&other.as_os_str().to_string_lossy()),
        }
        out.push('\u{1}');
    }
    if ignore_case { fold(&out) } else { out }
}

pub fn same_path(a: &Path, b: &Path, ignore_case: bool) -> bool {
    path_key(a, ignore_case) == path_key(b, ignore_case)
}

/// True when `child` is somewhere below `parent`, or is `parent` itself.
pub fn is_same_or_inside(child: &Path, parent: &Path, ignore_case: bool) -> bool {
    !parent.as_os_str().is_empty() && path_key(child, ignore_case).starts_with(&path_key(parent, ignore_case))
}

pub fn is_inside(child: &Path, parent: &Path, ignore_case: bool) -> bool {
    is_same_or_inside(child, parent, ignore_case) && !same_path(child, parent, ignore_case)
}

/// The steps from `root` down to `path`, or `None` when it isn't below it or a name can't be read.
pub fn steps_below(root: &Path, path: &Path, ignore_case: bool) -> Option<Vec<String>> {
    if !is_same_or_inside(path, root, ignore_case) {
        return None;
    }
    path.components()
        .skip(root.components().count())
        .map(|c| match c {
            Component::Normal(n) => n.to_str().map(str::to_owned),
            _ => None,
        })
        .collect()
}

/// A complete path as plain steps. On Windows the first step is the drive letter, so that it can be written down like
/// any other path. `None` for network places, and for anything that isn't an ordinary path on a drive.
pub fn drive_steps(full: &Path) -> Option<Vec<String>> {
    use std::path::Prefix;
    let mut out = vec![];
    let mut rooted = false;
    for c in full.components() {
        match c {
            Component::Prefix(p) => match p.kind() {
                Prefix::Disk(letter) => out.push((letter as char).to_ascii_uppercase().to_string()),
                _ => return None,
            },
            Component::RootDir => rooted = true,
            Component::Normal(n) => out.push(n.to_str()?.to_owned()),
            Component::CurDir | Component::ParentDir => return None,
        }
    }
    (rooted && full.is_absolute()).then_some(out)
}

/// The way back from [`drive_steps`]. Every step must already be known to be plain.
pub fn from_drive_steps(steps: &[&str]) -> Option<PathBuf> {
    if !cfg!(windows) {
        return (!steps.is_empty()).then(|| Path::new("/").join(steps.iter().collect::<PathBuf>()));
    }
    let (letter, rest) = steps.split_first()?;
    if rest.is_empty() || letter.len() != 1 || !letter.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some(Path::new(&format!("{letter}:\\")).join(rest.iter().collect::<PathBuf>()))
}

/// The place a picked path really leads to, when there is a link in it.
pub fn through_links(path: &Path) -> PathBuf {
    let tidied = tidy(path);
    if !cfg!(windows) {
        return fs::canonicalize(path).unwrap_or(tidied);
    }
    let Some(steps) = drive_steps(&tidied) else { return tidied };
    if drive_of(&tidied).is_some_and(|top| find_link(top, &steps[1..]).is_none()) {
        return tidied;
    }
    // Windows writes it with a mark in front that means "exactly this path". Anything that isn't on a drive keeps its old name and is refused later on.
    let real = fs::canonicalize(path).ok().and_then(|p| p.to_str().map(str::to_owned));
    real.and_then(|r| r.strip_prefix(r"\\?\").map(PathBuf::from)).filter(|p| drive_steps(p).is_some()).unwrap_or(tidied)
}

/// The top of the drive that holds this path.
pub fn drive_of(full: &Path) -> Option<&Path> {
    full.ancestors().last().filter(|p| !p.as_os_str().is_empty())
}

/// True for links to another place: symbolic links, and junctions on Windows. OneDrive's placeholders are not links.
pub fn is_link(meta: &Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// The first link between `root` (not itself checked) and the end of `steps` (checked).
pub fn find_link(root: &Path, steps: &[String]) -> Option<PathBuf> {
    let mut at = root.to_path_buf();
    for step in steps {
        at.push(step);
        match fs::symlink_metadata(&at) {
            Ok(m) if is_link(&m) => return Some(at),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            // Not being able to look is no proof that it's safe.
            Err(_) => return Some(at),
        }
    }
    None
}

const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    DEVICES.contains(&stem.as_str())
        || (stem.chars().count() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.chars().last().is_some_and(|c| matches!(c, '1'..='9' | '¹' | '²' | '³')))
}

/// True when a single file or folder name is plain. With `windows`, names that Windows reads in a special way
/// (drive letters, hidden streams, devices, a dot at the end) are turned away too.
pub fn is_plain_name(name: &str, windows: bool) -> bool {
    if name.trim().is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
        return false;
    }
    if !windows {
        return true;
    }
    !name.ends_with(['.', ' ']) && !name.contains(['<', '>', ':', '"', '|', '?', '*']) && !is_device(name)
}

pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    match i {
        0 if bytes == 1 => "1 byte".to_owned(),
        0 => format!("{bytes} bytes"),
        _ if (v * 10.0).round() % 10.0 == 0.0 => format!("{v:.0} {}", UNITS[i]),
        _ => format!("{v:.1} {}", UNITS[i]),
    }
}

/// The folder as the system itself writes it, when it exists. Links in the way are resolved, except on Windows,
/// where resolving changes how a path is written.
pub fn existing_folder(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !path.is_dir() {
        return None;
    }
    if cfg!(windows) { Some(tidy(path)) } else { fs::canonicalize(path).ok() }
}

/// Reads a folder written by another program: with quotes, slashes of either kind or a slash at the end.
pub fn folder_from_text(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"');
    if text.is_empty() {
        return None;
    }
    let text = if cfg!(windows) { text.replace('/', "\\") } else { text.to_owned() };
    existing_folder(Path::new(&text))
}

/// The same path without a slash at the end, doubled slashes or "." steps.
pub fn tidy(path: &Path) -> PathBuf {
    path.components().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_names() {
        for ok in ["Space Farm", "a.ini", ".renpy", "Maker Inc", "セーブ", "COM10", "Console"] {
            assert!(is_plain_name(ok, true), "{ok}");
        }
        for bad in ["", " ", ".", "..", "a/b", "a\\b", "C:", "a:b", "CON", "con.txt", "NUL .x", "lpt1.sav", "a.", "a ", "a*", "a\0b", "COM¹"] {
            assert!(!is_plain_name(bad, true), "{bad}");
        }
        // Linux and Mac have real folders like this one.
        assert!(is_plain_name("Maker Ltd.", false));
        assert!(!is_plain_name("..", false));
        assert!(!is_plain_name("a\\b", false));
    }

    #[test]
    fn inside_means_whole_names() {
        let p = Path::new;
        assert!(is_inside(p("/a/b/c"), p("/a/b"), false));
        assert!(!is_inside(p("/a/bc"), p("/a/b"), false));
        assert!(!is_inside(p("/a/b"), p("/a/b/"), false));
        assert!(is_same_or_inside(p("/a/b"), p("/a/b/"), false));
        assert!(is_inside(p("/A/B/c"), p("/a/b"), true));
        assert!(!is_inside(p("/A/B/c"), p("/a/b"), false));
        assert!(!is_same_or_inside(p("/a"), p(""), false));
        assert_eq!(steps_below(p("/a"), p("/a/b/c"), false).unwrap(), ["b", "c"]);
        assert_eq!(steps_below(p("/a"), p("/b/c"), false), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(size_text(1), "1 byte");
        assert_eq!(size_text(0), "0 bytes");
        assert_eq!(size_text(2048), "2 KB");
        assert_eq!(size_text(1_600_000), "1.5 MB");
    }
}
