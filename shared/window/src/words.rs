//! How things are called on screen.

use chrono::{DateTime, Local, TimeZone};
use gm_core::backup::{Backup, Reason};
use gm_core::names::size_text;
use gm_core::scan::{Group, Kind};

pub fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn files(n: usize) -> String {
    if n == 1 { "1 file".into() } else { format!("{} files", number(n)) }
}

fn total(count: usize, values: usize, size: u64) -> String {
    let mut parts = vec![];
    if count > 0 {
        parts.push(format!("{}, {}", files(count), size_text(size)));
    }
    if values > 0 {
        parts.push(if values == 1 { "1 registry value".into() } else { format!("{} registry values", number(values)) });
    }
    if parts.is_empty() { "nothing".into() } else { parts.join(" and ") }
}

pub fn amount<'a>(groups: impl IntoIterator<Item = &'a Group>) -> String {
    let (mut count, mut values, mut size) = (0, 0, 0);
    for g in groups {
        count += g.files.len();
        values += g.registry_values;
        size += g.size();
    }
    total(count, values, size)
}

pub fn backup_amount(b: &Backup) -> String {
    total(b.files.len(), b.registry.iter().map(|k| k.key.count()).sum(), b.size())
}

pub fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Settings => "Settings",
        Kind::Save => "Saves",
        Kind::Mixed => "Settings and saves together",
        Kind::Unknown => "Not labelled",
        Kind::LooksLikeSave => "Looks like a save",
    }
}

pub fn date<Z: TimeZone>(d: &DateTime<Z>) -> String {
    d.with_timezone(&Local).format("%-d %b %Y, %H:%M").to_string()
}

pub fn reason(b: &Backup) -> &'static str {
    match b.reason {
        Reason::ResetSettings => "Before Reset settings",
        Reason::ClearEverything => "Before Clear everything",
        Reason::BeforeImport => "Before importing saves",
        Reason::BeforeRestore => "Before restoring a backup",
    }
}

pub fn backup_line(b: &Backup) -> String {
    let saves = if b.includes_saves { " · with saves" } else { "" };
    format!("{} · {}{saves}", reason(b), backup_amount(b))
}

/// A registry key the way Windows writes it.
pub fn key(path: &str) -> String {
    path.replace('/', "\\")
}

/// The place as people know it from their file manager.
pub fn place(g: &Group) -> String {
    match (&g.registry, &g.files[..], &g.folder) {
        (Some(k), _, _) => key(k),
        (_, [one], _) => one.full.display().to_string(),
        (_, _, Some(folder)) => folder.display().to_string(),
        _ => g.location.clone(),
    }
}
