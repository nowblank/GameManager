//! The last word on what the app may touch. Anything that isn't clearly one game's own folder is refused, however
//! it got there: a mistake in the location list, a wildcard, a link or an imported file.

use crate::folders::{Anchor, Roots};
use crate::names;
use std::path::{Path, PathBuf};

pub struct Guard {
    pub roots: Roots,
    /// Places that belong to other games or to this app. Nothing inside them may be touched either.
    pub off_limits: Vec<PathBuf>,
    /// Places the user added to this game by hand, also the ones taken off its page since.
    pub added: Vec<PathBuf>,
}

const OTHERS: &str = "it belongs to the system or to other programs";
const SHARED: &str = "many games or programs share this folder";

/// First folder names in Windows' data folders that belong to Windows or to other programs.
const WINDOWS_TREES: &[&str] = &[
    "Microsoft", "Google", "Mozilla", "BraveSoftware", "Programs", "ConnectedDevicesPlatform", "D3DSCache", "VirtualStore",
    "GameManager", "Package Cache", "Application Data", "Local Settings", "Start Menu", "1Password", "Bitwarden", "Discord", "OneDrive",
];

const HOME_FOLDERS: &[&str] = &[
    "AppData", "Application Data", "Local Settings", "My Documents", "Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos",
    "Movies", "Public", "Templates", "Favorites", "Contacts", "Links", "Searches", "3D Objects", "OneDrive", "Saved Games", "Dropbox",
    "Google Drive", "iCloudDrive", "Library", "Applications", "source", "snap",
];

/// Hidden folders in a home folder that aren't one game's own.
const HOME_HIDDEN: &[&str] = &[
    ".ssh", ".gnupg", ".aws", ".azure", ".kube", ".docker", ".vscode", ".nuget", ".cargo", ".rustup", ".gitconfig", ".git", ".config",
    ".local", ".cache", ".steam", ".wine", ".var", ".mozilla", ".thunderbird", ".pki", ".bashrc", ".bash_profile", ".bash_history", ".profile",
    ".zshrc", ".zprofile", ".zsh_history", ".npm", ".java", ".dotnet", ".android", ".password-store", ".Trash", ".fonts", ".themes",
    ".icons", ".mozilla", ".dbus", ".gvfs", ".xinitrc", ".Xauthority", ".CFUserTextEncoding", ".netrc", ".nv",
];

/// First names in `~/.config` that belong to the desktop or to other programs.
const CONFIG_TREES: &[&str] = &[
    "autostart", "systemd", "dconf", "gtk-2.0", "gtk-3.0", "gtk-4.0", "qt5ct", "qt6ct", "kdeglobals", "kwinrc", "plasmarc", "kdedefaults",
    "KDE", "google-chrome", "chromium", "BraveSoftware", "mozilla", "Code", "VSCodium", "discord", "heroic", "legendary", "lutris", "pulse", "pipewire",
    "wireplumber", "fish", "nvim", "git", "gh", "fontconfig", "ibus", "fcitx5", "goa-1.0", "evolution", "nautilus", "libreoffice",
    "user-dirs.dirs", "mimeapps.list", "monitors.xml", "GameManager", "1Password", "Bitwarden", "Signal", "Slack", "obs-studio", "rclone",
    "faugus-launcher", "MangoHud", "environment.d", "hypr", "sway", "i3", "waybar", "kitty", "alacritty", "xfce4", "cinnamon", "menus", "Google",
];

/// First names in `~/.local/share` that belong to the desktop or to other programs.
const DATA_TREES: &[&str] = &[
    "applications", "icons", "fonts", "keyrings", "kwalletd", "Trash", "flatpak", "lutris", "Steam", "gvfs-metadata", "mime", "containers",
    "desktop-directories", "systemd", "xorg", "recently-used.xbel", "nautilus", "evolution", "gnome-shell", "gnome-settings-daemon", "baloo",
    "kactivitymanagerd", "klipper", "konsole", "plasma", "color-schemes", "themes", "wallpapers", "sounds", "umu", "bottles", "com.epicgames.eglv2",
    "GameManager", "nvim", "fish", "vulkan", "waydroid", "pnpm", "uv", "man", "bash-completion", "dbus-1", "sddm", "TelegramDesktop",
];

/// Folders in `~/Library` that hold one folder or file for each program.
const LIBRARY_SHELVES: &[&str] =
    &["Application Support", "Preferences", "Containers", "Caches", "Logs", "Saved Application State", "RenPy"];

/// The rest of `~/Library` that isn't a game's.
const LIBRARY_TREES: &[&str] = &[
    "Accessibility", "Accounts", "Application Scripts", "Assistant", "Audio", "Autosave Information", "Biome", "Calendars", "CallServices",
    "CloudStorage", "ColorPickers", "ColorSync", "Compositions", "Contacts", "ContainerManager", "Cookies", "CoreFollowUp", "Daemon Containers",
    "Developer", "DoNotDisturb", "Family", "Finance", "Favorites", "FileProvider", "Fonts", "FrontBoard", "GameKit", "Group Containers",
    "HTTPStorages", "HomeKit", "IdentityServices", "Input Methods", "IntelligencePlatform", "Internet Plug-Ins", "Keyboard", "Keyboard Layouts",
    "KeyboardServices", "Keychains", "LanguageModeling", "LaunchAgents", "LockdownMode", "Mail", "Messages", "Metadata", "Mobile Documents", "News",
    "Passes", "PersonalizationPortrait", "Photos", "PreferencePanes", "Printers", "PrivateCloudCompute", "Reminders", "ResponseKit", "Safari",
    "SafariSafeBrowsing", "Screen Savers", "Services", "Sharing", "Shortcuts", "Sounds", "Spelling", "StatusKit", "Stickers", "StickersKit",
    "Suggestions", "SyncedPreferences", "Translation", "Trial", "Weather", "WebKit", "homeenergyd", "studentd",
];

/// Names inside a shelf that belong to macOS or to other programs.
const SHELF_TREES: &[&str] = &[
    "AddressBook", "Apple", "CallHistoryDB", "CallHistoryTransactions", "CloudDocs", "CrashReporter", "Dock", "FaceTime", "Google", "Chromium",
    "BraveSoftware", "Firefox", "Mozilla", "Code", "discord", "MobileSync", "Knowledge", "com.apple.TCC", "GameManager", "heroic", "1Password",
    "Bitwarden", "Slack", "ByHost", "loginwindow.plist", "SyncServices", "iCloud", "legendary", "CrossOver", "Whisky", "Homebrew",
];

/// Folders that many games or programs share. Things inside are fine, the folder itself isn't.
const SHARED_FOLDERS: &[&str] = &[
    "My Games", "Saved Games", "SavedGames", "Games", "Packages", "Temp", "Electronic Arts", "EA Games", "Ubisoft", "Ubisoft Game Launcher",
    "Rockstar Games", "WB Games", "Square Enix", "SquareEnix", "Bethesda", "Bethesda Softworks", "Steam", "Epic", "EpicGamesLauncher", "GOG.com",
    "Battle.net", "Blizzard", "Blizzard Entertainment", "Unity", "unity3d", "UnrealEngine", "Unreal Engine", "Godot", "app_userdata", "NVIDIA",
    "NVIDIA Corporation", "AMD", "Intel", "Goldberg SteamEmu Saves", "CD Projekt Red", "2K Games", "Capcom", "SEGA", "Telltale Games",
    "Paradox Interactive", "Macromedia", "Adobe", "My Mods", "Documents", "Public Documents", "aspyr-media", "Aspyr", "feral-interactive",
    "Feral Interactive", "love", "RenPy", ".renpy", ".godot", ".klei", "Klei",
];

/// Folders of the user that hold a bit of everything. A game's own folder deeper inside is fine.
const PERSONAL: &[&str] = &[
    "Desktop", "Documents", "My Documents", "Downloads", "Pictures", "Music", "Videos", "Movies", "Public", "Saved Games", "OneDrive", "Dropbox",
    "Google Drive", "iCloudDrive", "source",
];

/// Folders at the top of a Windows drive that belong to Windows.
const DRIVE_TREES: &[&str] = &[
    "Windows", "Windows.old", "$Recycle.Bin", "System Volume Information", "Recovery", "Boot", "EFI", "$WinREAgent", "$SysReset", "$Windows.~BT",
    "$Windows.~WS", "PerfLogs", "Config.Msi", "MSOCache", "Documents and Settings", "ESD",
];

/// Folders inside Program Files that every program shares, besides those that start with "Windows" or "Microsoft".
const PROGRAM_TREES: &[&str] = &["Common Files", "ModifiableWindowsApps", "dotnet", "Internet Explorer", "MSBuild", "Reference Assemblies", "PackageManagement"];

/// Folders at the top of a Linux or Mac computer that belong to the system.
const UNIX_TREES: &[&str] = &[
    "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "libx32", "proc", "root", "run", "sbin", "sys", "usr", "var", "nix", "snap", "lost+found",
    "System", "Library", "private", "cores", "Network",
];

/// More shelves, as they are called on drives that people keep their games on.
const GAME_SHELVES: &[&str] = &[
    "SteamLibrary", "steamapps", "common", "compatdata", "userdata", "workshop", "Epic Games", "GOG Games", "GOG Galaxy", "XboxGames", "Program Files",
    "Program Files (x86)", "ProgramData", "Users", "home", "mnt", "media", "Volumes", "opt", "tmp", "Backup", "Backups", "Saves", "AppData", "Roaming",
    "Local", "LocalLow", "Heroic", "Lutris",
];

/// Folders with keys or a project's history, wherever they are.
const NEVER: &[&str] = &[".ssh", ".gnupg", ".git", ".password-store", "Keychains"];

const MAIN: &str = "it's a main folder that holds other things too";
const DRIVE: &str = "it's a whole drive";

fn has(list: &[&str], name: &str) -> bool {
    list.iter().any(|l| l.eq_ignore_ascii_case(name))
}

fn check_shared(steps: &[String]) -> Option<&'static str> {
    steps.iter().all(|s| has(SHARED_FOLDERS, s)).then_some(SHARED)
}

fn check_library(steps: &[String]) -> Option<&'static str> {
    let first = steps[0].as_str();
    if !has(LIBRARY_SHELVES, first) {
        // A few old games make a folder of their own right in Library.
        return if has(LIBRARY_TREES, first) || first.starts_with("com.apple.") || first.starts_with('.') { Some(OTHERS) } else { None };
    }
    let Some(name) = steps.get(1) else { return Some(SHARED) };
    let lower = names::fold(name);
    if has(SHELF_TREES, name) || lower.starts_with("com.apple") || lower.starts_with("apple") || lower.starts_with('.') || lower.starts_with("mobilemail") {
        return Some(OTHERS);
    }
    check_shared(&steps[1..])
}

impl Guard {
    /// Returns `None` when the path may be used, or a plain reason why it may not.
    pub fn check(&self, anchor: Anchor, full: &Path) -> Option<String> {
        self.reason(anchor, full).map(str::to_owned)
    }

    fn reason(&self, anchor: Anchor, full: &Path) -> Option<&'static str> {
        if anchor == Anchor::Added {
            if !self.added.iter().any(|p| names::is_same_or_inside(full, p, names::HOST_FOLDS)) {
                return Some("it isn't in a folder that you added to this game");
            }
            return self.added_reason(full, false);
        }
        let Some(root) = self.roots.get(anchor) else { return Some("its starting folder isn't on this computer") };
        if !full.is_absolute() || !root.is_absolute() {
            return Some("the path isn't complete");
        }
        // On Linux two spellings are two places, so staying inside is checked to the letter.
        let Some(steps) = names::steps_below(root, full, names::HOST_FOLDS) else { return Some("it's outside the folders games use") };
        if steps.is_empty() {
            return Some(MAIN);
        }
        if root.parent().is_none() {
            return Some("the game folder is a whole drive");
        }
        let windows = self.roots.windows_names(anchor);
        if steps.iter().any(|s| !names::is_plain_name(s, windows)) {
            return Some("the path has a name with a special meaning");
        }

        let no = self.main_or_others(full).or_else(|| first_name(anchor, &steps));
        if no.is_some() {
            return no;
        }
        names::find_link(root, &steps).map(|_| LINK)
    }

    /// Protects what must never go as a whole, and what belongs to others. This is compared loosely, because being too
    /// careful here does no harm.
    fn main_or_others(&self, full: &Path) -> Option<&'static str> {
        let r = &self.roots;
        let main = r.folders.all().chain(r.computer.all()).chain(&r.install).chain(&r.steam);
        if main.chain(&self.off_limits).any(|p| names::is_same_or_inside(p, full, true)) {
            return Some(MAIN);
        }
        let others = self.off_limits.iter().any(|p| names::is_same_or_inside(full, p, true));
        others.then_some("it belongs to another game or to this app")
    }

    /// The rules for a place that a person picked. It can be anywhere, so nothing is known about it beforehand.
    pub fn check_added(&self, full: &Path) -> Option<String> {
        self.added_reason(full, false).map(str::to_owned)
    }

    /// The same for the folder that a game added by hand is installed in.
    pub fn check_game_folder(&self, full: &Path) -> Option<String> {
        self.added_reason(full, true).map(str::to_owned)
    }

    fn added_reason(&self, full: &Path, whole_game: bool) -> Option<&'static str> {
        let Some(all) = names::drive_steps(full) else { return Some("it isn't on a drive of this computer") };
        let steps = if cfg!(windows) { all.get(1..).unwrap_or_default() } else { &all[..] };
        if steps.is_empty() {
            return Some(DRIVE);
        }
        if steps.iter().any(|s| !names::is_plain_name(s, cfg!(windows))) {
            return Some("the path has a name with a special meaning");
        }
        if let Some(no) = self.main_or_others(full) {
            return Some(no);
        }
        if steps.len() == 1 && full.is_file() {
            return Some("it's right at the top of a drive, where the system keeps files of its own");
        }
        if steps.iter().any(|s| has(NEVER, s)) {
            return Some(OTHERS);
        }

        // The closest of the user's own folders decides which names are taken there.
        let r = &self.roots;
        let mine = r.folders.at.iter().chain(&r.computer.at).filter(|(_, root)| names::is_inside(full, root, true));
        let closest = mine.max_by_key(|(_, root)| root.components().count());
        let own_game = r.install.as_ref().is_some_and(|d| names::is_inside(full, d, true));
        let wine = steps.iter().position(|s| s.eq_ignore_ascii_case("drive_c")).map(|i| &steps[i + 1..]);
        let no = if let Some(inside) = wine {
            check_wine(inside)
        } else if let Some((anchor, root)) = closest {
            let below = names::steps_below(root, full, true).unwrap_or_default();
            match below.first() {
                None => Some(MAIN),
                Some(f) if matches!(anchor, Anchor::Home | Anchor::UserHome) && has(PERSONAL, f) => check_shared(&below[1..]),
                // Games from Flatpak keep everything in here, in a folder of their own.
                Some(f) if f == ".var" && below.len() > 3 && below[1] == "app" => None,
                Some(_) => first_name(*anchor, &below),
            }
        } else {
            self.system_reason(full, steps, whole_game)
        };
        if no.is_some() {
            return no;
        }
        if steps.iter().all(|s| has(SHARED_FOLDERS, s) || has(GAME_SHELVES, s)) {
            return Some(SHARED);
        }
        if let Some(below) = r.steam.as_ref().and_then(|s| names::steps_below(s, full, true))
            && !own_game
            && wine.is_none()
            && !is_steam_game_folder(&below)
            && !(below.len() > if whole_game { 2 } else { 3 } && below[0].eq_ignore_ascii_case("steamapps") && has(&["common", "workshop"], &below[1]))
        {
            return Some("it belongs to Steam itself");
        }
        if !whole_game && !own_game && steps.iter().any(|s| names::fold(s).ends_with(".app")) {
            return Some("it's a program");
        }
        if ["drive_c", "pfx"].iter().any(|d| full.join(d).is_dir()) && !whole_game {
            return Some("it's a whole Proton or Wine folder");
        }
        let (top, below) = if cfg!(windows) { (names::drive_of(full)?, steps) } else { (Path::new("/"), steps) };
        names::find_link(top, below).map(|_| LINK)
    }

    /// Outside the user's own folders: other drives, and what belongs to the system or to other people.
    fn system_reason(&self, full: &Path, steps: &[String], whole_game: bool) -> Option<&'static str> {
        let r = &self.roots;
        for p in r.computer.protected.iter().chain(&r.folders.protected) {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let Some(below) = names::steps_below(p, full, true) else { continue };
            if has(&["Windows", "System32", "SysWOW64"], &name) {
                return Some(OTHERS);
            }
            if names::fold(&name).starts_with("program files") {
                let first = names::fold(below.first()?);
                if has(PROGRAM_TREES, &first) || first.starts_with("windows") || first.starts_with("microsoft") {
                    return Some(OTHERS);
                }
            }
        }
        for home in [Anchor::Home, Anchor::UserHome].iter().filter_map(|a| r.computer.get(*a)) {
            if let Some(people) = home.parent().filter(|p| p.parent().is_some())
                && let Some(below) = names::steps_below(people, full, true)
                && !below.first().is_some_and(|n| has(&["Public", "Shared"], n) && below.len() > 1)
            {
                return Some("it belongs to another user of this computer");
            }
        }
        let first = steps[0].as_str();
        if cfg!(windows) {
            return (has(DRIVE_TREES, first) || first.starts_with('$')).then_some(OTHERS);
        }
        let second = steps.get(1).map(String::as_str);
        // Where other drives appear, and how many names it takes to get to one.
        let drives = match (first, second) {
            ("mnt" | "media" | "Volumes", _) => Some(2),
            ("run", Some("media")) => Some(3),
            _ => None,
        };
        if let Some(names) = drives {
            return (steps.len() <= names || is_drive_top(full)).then_some(DRIVE);
        }
        let fine = match (first, second) {
            // The temporary folder of a Mac.
            ("private", Some("tmp" | "var")) => second == Some("tmp") || steps.get(2).is_some_and(|s| s == "folders"),
            // Games from a Linux system's own store. Only to know the game, never to clear anything in there.
            ("usr", _) => whole_game && steps.len() > 2,
            _ => !UNIX_TREES.contains(&first),
        };
        (!fine).then_some(OTHERS)
    }
}

/// True when another drive begins here. When in doubt, it does.
fn is_drive_top(full: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let dev = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
        full.parent().is_none_or(|p| dev(p).is_none() || dev(p) != dev(full))
    }
    #[cfg(not(unix))]
    {
        let _ = full;
        true
    }
}

const LINK: &str = "it's a link to another place";

/// What the names right below a starting folder say about it.
fn first_name(anchor: Anchor, steps: &[String]) -> Option<&'static str> {
    let first = steps[0].as_str();
    match anchor {
        Anchor::Install => None,
        Anchor::Steam => (!is_steam_game_folder(steps)).then_some("it isn't one game's own Steam folder"),
        Anchor::Home | Anchor::UserHome if has(HOME_FOLDERS, first) || has(HOME_HIDDEN, first) || names::fold(first).starts_with("ntuser") => Some(OTHERS),
        Anchor::UserConfig if has(CONFIG_TREES, first) => Some(OTHERS),
        Anchor::UserData if has(DATA_TREES, first) => Some(OTHERS),
        Anchor::UserLibrary => check_library(steps),
        a if a.is_windows() && has(WINDOWS_TREES, first) => Some(OTHERS),
        _ => check_shared(steps),
    }
}

/// Inside the `drive_c` of any Proton or Wine folder.
fn check_wine(steps: &[String]) -> Option<&'static str> {
    let Some(first) = steps.first() else { return Some(MAIN) };
    if has(DRIVE_TREES, first) {
        return Some(OTHERS);
    }
    if !first.eq_ignore_ascii_case("users") {
        return if has(&["ProgramData", "Program Files", "Program Files (x86)"], first) {
            match steps.get(1) {
                Some(n) if has(WINDOWS_TREES, n) || has(PROGRAM_TREES, n) || names::fold(n).starts_with("windows") => Some(OTHERS),
                _ => check_shared(&steps[1..]),
            }
        } else {
            check_shared(steps)
        };
    }
    // users/(name)/AppData/Roaming/(game), or users/(name)/Documents/(game)
    let shelf = if steps.get(2).is_some_and(|s| s.eq_ignore_ascii_case("AppData")) { 4 } else { 3 };
    let Some(name) = steps.get(shelf) else { return Some(MAIN) };
    if has(WINDOWS_TREES, name) { Some(OTHERS) } else { check_shared(&steps[shelf..]) }
}

/// userdata/(user number)/(game number), or anything inside.
fn is_steam_game_folder(steps: &[String]) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    steps.len() >= 3 && steps[0].eq_ignore_ascii_case("userdata") && digits(&steps[1]) && digits(&steps[2])
}
