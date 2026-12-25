//! Where this Windows keeps the user's folders.

use gm_core::folders::{Anchor, Folders};
use std::path::PathBuf;
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::core::GUID;

const FIXED: u32 = 3;

fn known(id: &GUID) -> Option<PathBuf> {
    let mut text: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: Windows fills in a text that ends with a zero, and it's freed right after it's copied.
    let out = unsafe {
        let result = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut text);
        let out = (result == 0 && !text.is_null()).then(|| {
            let long = (0..).take_while(|i| *text.add(*i) != 0).count();
            String::from_utf16(std::slice::from_raw_parts(text, long)).ok()
        });
        CoTaskMemFree(text as _);
        out.flatten()
    };
    out.filter(|p| !p.is_empty()).map(|p| gm_core::names::tidy(&PathBuf::from(p)))
}

pub fn this_pc() -> Folders {
    let mut out = Folders { windows_user: std::env::var("USERNAME").unwrap_or_default(), ..Folders::default() };
    let home = known(&FOLDERID_Profile);
    let below = |p: &[&str]| home.as_ref().map(|h| p.iter().fold(h.clone(), |at, s| at.join(s)));
    let places = [
        (Anchor::Home, home.clone()),
        (Anchor::Roaming, known(&FOLDERID_RoamingAppData)),
        (Anchor::Local, known(&FOLDERID_LocalAppData)),
        (Anchor::LocalLow, known(&FOLDERID_LocalAppDataLow).or_else(|| below(&["AppData", "LocalLow"]))),
        (Anchor::Documents, known(&FOLDERID_Documents)),
        (Anchor::SavedGames, known(&FOLDERID_SavedGames).or_else(|| below(&["Saved Games"]))),
        (Anchor::ProgramData, known(&FOLDERID_ProgramData)),
        (Anchor::Public, known(&FOLDERID_Public)),
    ];
    out.at = places.into_iter().filter_map(|(a, p)| Some((a, p?))).collect();
    let system = [
        &FOLDERID_Windows, &FOLDERID_System, &FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86, &FOLDERID_ProgramFilesX64,
        &FOLDERID_ProgramFilesCommon, &FOLDERID_ProgramFilesCommonX86, &FOLDERID_Desktop, &FOLDERID_Pictures, &FOLDERID_Music,
        &FOLDERID_Videos, &FOLDERID_Downloads, &FOLDERID_Startup, &FOLDERID_StartMenu, &FOLDERID_Programs, &FOLDERID_SkyDrive,
        &FOLDERID_UserProfiles, &FOLDERID_PublicDocuments,
    ];
    out.protected = system.into_iter().filter_map(known).chain(std::env::var_os("ProgramW6432").map(PathBuf::from)).collect();
    out.protected.sort();
    out.protected.dedup();
    out
}

/// The drives inside the computer, without USB sticks and network places.
pub fn fixed_drives() -> Vec<PathBuf> {
    // SAFETY: both calls only read, and the text ends with a zero.
    let bits = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| bits & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| unsafe { GetDriveTypeW(d.encode_utf16().chain([0]).collect::<Vec<_>>().as_ptr()) } == FIXED)
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_windows_has_all_the_folders() {
        let f = this_pc();
        assert_eq!(f.at.len(), 8, "{f:?}");
        assert!(f.all().all(|p| p.is_absolute()) && !f.windows_user.is_empty(), "{f:?}");
        assert!(f.protected.iter().any(|p| p.to_string_lossy().to_lowercase().ends_with("system32")) && f.protected.len() > 10, "{f:?}");
        assert!(fixed_drives().iter().any(|d| f.get(Anchor::Home).unwrap().starts_with(d)));
    }

    #[test]
    fn looking_for_games_on_this_windows_works() {
        let pc = crate::this_pc();
        let got = (pc.find_games)();
        assert!(got.found.problems.is_empty(), "{:?}", got.found.problems);
        assert!(gm_core::running::all().unwrap().len() > 5);
    }
}
