//! The few ways this app changes files. Kept in one place so tests can make any of them fail.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a file is marked with, besides its contents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    pub read_only: bool,
    /// Only on Windows.
    pub hidden: bool,
    /// Who may read, write and run it. Only on Linux and Mac.
    pub mode: Option<u32>,
}

/// Written as "ReadOnly, Hidden", with "Mode 755" added on Linux and Mac.
impl Serialize for Marks {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut parts = vec![];
        if self.read_only {
            parts.push("ReadOnly".to_owned());
        }
        if self.hidden {
            parts.push("Hidden".to_owned());
        }
        if let Some(m) = self.mode {
            parts.push(format!("Mode {m:o}"));
        }
        if parts.is_empty() { s.serialize_u32(0) } else { s.serialize_str(&parts.join(", ")) }
    }
}

impl<'de> Deserialize<'de> for Marks {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Number(u32),
            Text(String),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Number(n) => Marks { read_only: n & 1 != 0, hidden: n & 2 != 0, mode: None },
            Raw::Text(t) => {
                let mut m = Marks::default();
                for part in t.split(',').map(str::trim) {
                    match part {
                        "ReadOnly" => m.read_only = true,
                        "Hidden" => m.hidden = true,
                        _ => m.mode = m.mode.or_else(|| u32::from_str_radix(part.strip_prefix("Mode ")?, 8).ok()),
                    }
                }
                m
            }
        })
    }
}

impl Marks {
    pub fn of(path: &Path) -> io::Result<Marks> {
        let meta = fs::symlink_metadata(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            Ok(Marks { read_only: false, hidden: false, mode: Some(meta.permissions().mode() & 0o777) })
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let a = meta.file_attributes();
            Ok(Marks { read_only: a & 1 != 0, hidden: a & 2 != 0, mode: None })
        }
    }

    /// Puts the marks on a file. Not being able to is no reason to give up a restore.
    pub fn put_on(&self, path: &Path) {
        #[cfg(unix)]
        if let Some(m) = self.mode {
            use std::os::unix::fs::PermissionsExt;
            // The owner can always read and write it again, and nothing beyond the plain bits is ever set.
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(m & 0o777 | 0o400));
        }
        #[cfg(windows)]
        if self.read_only || self.hidden {
            use std::os::windows::fs::MetadataExt;
            if let Ok(meta) = fs::symlink_metadata(path) {
                set_attributes(path, meta.file_attributes() | self.read_only as u32 | (self.hidden as u32) << 1);
            }
        }
        #[cfg(not(any(unix, windows)))]
        let _ = path;
    }
}

#[cfg(windows)]
fn set_attributes(path: &Path, attributes: u32) {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a text that ends in zero and lives until the call is over.
    unsafe { windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(wide.as_ptr(), attributes) };
}

/// Windows refuses to delete or replace a file that is marked read-only, so the mark goes first. It comes back when the
/// step fails after all.
fn without_mark(path: &Path, step: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = fs::symlink_metadata(path)
            && meta.file_attributes() & 1 != 0
        {
            set_attributes(path, meta.file_attributes() & !1);
            return step().inspect_err(|_| set_attributes(path, meta.file_attributes()));
        }
    }
    let _ = path;
    step()
}

/// Virus scanners and search programs open every new file for a moment, and Windows then refuses to move or delete it.
/// That is over quickly, so this tries again for about a second. Whatever has to be true before the step belongs inside
/// it, because a game or a cloud sync can write to a file between two tries.
pub fn patiently<T>(mut step: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for pause in [10, 30, 60, 120, 250, 500] {
        match step() {
            // Access denied, in use by another program, and partly locked.
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(std::time::Duration::from_millis(pause)),
            done => return done,
        }
    }
    step()
}

pub fn hash(path: &Path) -> io::Result<String> {
    let mut f = File::open(path)?;
    copy_hashed(&mut f, &mut io::sink(), u64::MAX).map(|(h, _)| h)
}

/// Copies everything and returns its fingerprint and size. Stops when there is more than `most`.
pub fn copy_hashed(from: &mut dyn Read, to: &mut dyn Write, most: u64) -> io::Result<(String, u64)> {
    let mut sha = Sha256::new();
    let mut buffer = vec![0u8; 128 * 1024];
    let mut total = 0u64;
    loop {
        let n = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        total += n as u64;
        if total > most {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a file inside is larger than it says it is"));
        }
        sha.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
    }
    Ok((sha.finalize().iter().map(|b| format!("{b:02X}")).collect(), total))
}

pub fn set_modified(path: &Path, when: SystemTime) -> io::Result<()> {
    OpenOptions::new().write(true).open(path)?.set_times(FileTimes::new().set_modified(when))
}

pub trait FileOps: Send + Sync {
    /// Copies a file to a new place, checks the copy by reading it back, and returns its fingerprint.
    fn copy_checked(&self, from: &Path, to: &Path) -> io::Result<String> {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut source = File::open(from)?;
        let modified = source.metadata()?.modified()?;
        let written = {
            let mut target = OpenOptions::new().write(true).create_new(true).open(to)?;
            let (h, _) = copy_hashed(&mut source, &mut target, u64::MAX)?;
            target.sync_all()?;
            target.set_times(FileTimes::new().set_modified(modified))?;
            h
        };
        if hash(to)? != written {
            return Err(io::Error::other("a copy didn't match its original. Check the drive for errors"));
        }
        Ok(written)
    }

    fn delete(&self, path: &Path) -> io::Result<()> {
        without_mark(path, || fs::remove_file(path))
    }

    /// Puts a finished file in place in one step, so a power cut never leaves half a file there.
    fn move_into(&self, temp: &Path, target: &Path) -> io::Result<()> {
        without_mark(target, || fs::rename(temp, target))
    }

    fn free_space(&self, folder: &Path) -> u64 {
        // The folder may not exist yet, so ask about the closest one that does.
        folder.ancestors().find(|p| p.exists()).and_then(|p| fs4::available_space(p).ok()).unwrap_or(u64::MAX)
    }

    /// The first of these files that another program has open.
    fn in_use(&self, files: &[PathBuf]) -> Option<PathBuf>;
}

/// Real file work. `open_files` tells which files are open, on systems where trying to open one doesn't show it.
#[derive(Default)]
pub struct RealOps;

impl FileOps for RealOps {
    fn in_use(&self, files: &[PathBuf]) -> Option<PathBuf> {
        in_use(files)
    }
}

#[cfg(windows)]
pub fn in_use(files: &[PathBuf]) -> Option<PathBuf> {
    use std::os::windows::fs::OpenOptionsExt;
    // Asking for the file all to ourselves fails when anyone else has it open.
    files.iter().find(|f| OpenOptions::new().read(true).share_mode(0).open(f).is_err_and(|e| e.raw_os_error() == Some(32))).cloned()
}

/// Linux lists every program's open files under /proc. Programs of other users can't be seen.
#[cfg(target_os = "linux")]
pub fn in_use(files: &[PathBuf]) -> Option<PathBuf> {
    use std::collections::HashSet;
    let mut open = HashSet::new();
    let me = std::process::id().to_string();
    for p in fs::read_dir("/proc").ok()?.flatten() {
        let name = p.file_name();
        if name.to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()) && n != me) {
            open.extend(fs::read_dir(p.path().join("fd")).into_iter().flatten().flatten().filter_map(|f| fs::read_link(f.path()).ok()));
        }
    }
    files.iter().find(|f| fs::canonicalize(f).is_ok_and(|f| open.contains(&f))).cloned()
}

/// macOS comes with "lsof", which lists open files.
#[cfg(target_os = "macos")]
pub fn in_use(files: &[PathBuf]) -> Option<PathBuf> {
    let me = format!("p{}", std::process::id());
    for part in files.chunks(200) {
        let Ok(out) = std::process::Command::new("/usr/sbin/lsof").args(["-w", "-Fpn", "--"]).args(part).output() else { continue };
        let mut mine = false;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if line.starts_with('p') {
                mine = line == me;
            } else if let (false, Some(name)) = (mine, line.strip_prefix('n')) {
                return Some(PathBuf::from(name));
            }
        }
    }
    None
}
