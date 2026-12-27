//! The last word on what the app may touch. Anything that isn't clearly one game's own folder is refused, however
//! it got there: a mistake in the location list, a wildcard, a link or an imported file.

use crate::folders::{Anchor, Roots};
use crate::names;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Guard {
    pub roots: Roots,
    /// Places that belong to other games or to this app. Nothing inside them may be touched either.
    pub off_limits: Vec<PathBuf>,
    /// Places the user added to this game by hand, also the ones taken off its page since.
    pub added: Vec<PathBuf>,
    /// Where the main folders and the off-limits places really are, when that is written differently. Someone can pick
    /// "D:\\Docs" while Windows only knows it as a Documents folder with a link in it.
    pub real: Real,
}

#[derive(Clone, Default)]
pub struct Real {
    main: Vec<PathBuf>,
    off_limits: Vec<PathBuf>,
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

/// Well-known programs that keep mail, keys, money or work in a data folder of their own. A person can pick these by
/// mistake, while the location list never names them.
const OTHER_PROGRAMS: &[&str] = &[
    "Thunderbird", "Firefox", "LibreWolf", "Waterfox", "Opera Software", "Vivaldi", "Chromium", "Code", "Code - Insiders", "VSCodium", "Cursor", "JetBrains",
    "Sublime Text", "Notepad++", "GitHub Desktop", "GitHubDesktop", "GitHub CLI", "Docker", "Docker Desktop", "npm", "npm-cache", "nvm", "Python", "pip", "uv",
    "gnupg", "Bitcoin", "Ethereum", "Electrum", "Exodus", "atomic", "Ledger Live", "Monero", "KeePass", "KeePassXC", "LastPass", "Dashlane", "NordPass",
    "Proton", "Proton Drive", "Proton Pass", "Slack", "Teams", "Zoom", "WhatsApp", "Telegram Desktop", "Signal", "Skype", "Spotify", "Dropbox", "Google",
    "obs-studio", "Adobe", "Apple", "Apple Computer", "Claude", "Notion", "Obsidian", "Evernote", "FileZilla", "VMware", "VirtualBox", ".VirtualBox",
];

/// How the names of other makers' programs begin in the Mac's containers, in Flatpak and among Windows' own apps.
const OTHER_MAKERS: &[&str] = &[
    "com.apple", "com.microsoft.", "com.google.", "com.brave.", "com.adobe.", "com.tinyspeck.", "com.agilebits.", "com.1password.", "com.bitwarden.",
    "com.slack.", "com.discordapp.", "com.spotify.", "com.visualstudio.", "com.vscodium.", "com.jetbrains.", "org.mozilla.", "org.chromium.", "org.gnome.",
    "org.kde.", "org.libreoffice.", "org.signal.", "org.telegram.", "org.keepassxc.", "us.zoom.", "io.gitlab.librewolf", "net.lutris.",
    "microsoft.windows", "microsoftwindows.", "windows.", "microsoft.microsoft", "microsoft.office", "microsoft.outlook", "microsoft.todos",
    "microsoft.desktopappinstaller", "microsoft.xbox", "microsoft.gamingapp", "microsoft.gamingservices", "microsoft.paint", "microsoft.screensketch",
    "microsoft.onedrive", "microsoft.bing", "microsoft.power", "microsoft.storepurchaseapp", "microsoft.yourphone", "microsoft.copilot", "microsoft.zune", "msteams",
];

/// Folders inside Program Files that every program shares, besides those that start with "Windows" or "Microsoft".
const PROGRAM_TREES: &[&str] = &["Common Files", "ModifiableWindowsApps", "dotnet", "Internet Explorer", "MSBuild", "Reference Assemblies", "PackageManagement"];

/// Folders at the top of a Linux or Mac computer that belong to the system.
const UNIX_TREES: &[&str] = &[
    "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "libx32", "proc", "root", "run", "sbin", "sys", "usr", "var", "nix", "snap", "lost+found",
    "System", "Library", "private", "cores", "Network", "srv", "efi",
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

/// Everything that must never go as a whole.
fn main_folders(r: &Roots) -> impl Iterator<Item = &PathBuf> {
    r.folders.all().chain(r.computer.all()).chain(&r.install).chain(&r.steam)
}

fn real_ones<'a>(places: impl Iterator<Item = &'a PathBuf>) -> Vec<PathBuf> {
    places.filter_map(|p| names::real_path(p).filter(|r| !names::same_path(r, p, true))).collect()
}

impl Guard {
    pub fn new(roots: Roots, off_limits: Vec<PathBuf>, added: Vec<PathBuf>) -> Guard {
        let real = Real { main: real_ones(main_folders(&roots)), off_limits: real_ones(off_limits.iter()) };
        Guard { roots, off_limits, added, real }
    }

    /// The same guard for a backup, which knows by itself which added places it is from.
    pub fn with_picked(&self, picked: &[PathBuf]) -> Guard {
        let mut out = self.clone();
        out.added.extend(picked.iter().cloned());
        out
    }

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
        let main = main_folders(&self.roots).chain(&self.real.main).chain(&self.real.off_limits);
        if main.chain(&self.off_limits).any(|p| names::is_same_or_inside(p, full, true)) {
            return Some(MAIN);
        }
        let others = self.off_limits.iter().chain(&self.real.off_limits).any(|p| names::is_same_or_inside(full, p, true));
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
        let mut steps = if cfg!(windows) { all.get(1..).unwrap_or_default() } else { &all[..] };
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

        if is_xbox_save_store(full) {
            return Some("Xbox app saves use their own format, which this version leaves alone");
        }
        let top = if cfg!(windows) { names::drive_of(full)? } else { Path::new("/") };
        if names::find_link(top, steps).is_some() {
            return Some(LINK);
        }
        // Some Linux systems keep the folder for other drives in here.
        if !cfg!(windows) && steps[0] == "var" && steps.get(1).is_some_and(|s| s == "mnt") {
            steps = &steps[1..];
        }

        // The closest of the user's own folders decides which names are taken there.
        let r = &self.roots;
        let mine = r.folders.at.iter().chain(&r.computer.at).filter(|(_, root)| names::is_inside(full, root, true));
        let closest = mine.max_by_key(|(_, root)| root.components().count());
        let own_game = r.install.as_ref().is_some_and(|d| names::is_inside(full, d, true));
        let wine = steps.iter().position(|s| s.eq_ignore_ascii_case("drive_c")).map(|i| &steps[i + 1..]);
        let in_steam = r.steam.as_ref().is_some_and(|d| names::is_inside(full, d, true));
        let no = if let Some(inside) = wine {
            check_drive(inside, whole_game)
        } else if let Some((anchor, root)) = closest {
            let below = names::steps_below(root, full, true).unwrap_or_default();
            match below.first() {
                None => Some(MAIN),
                // On Linux, Steam and its games live inside the user's folders. Their own rules follow below.
                Some(_) if own_game || in_steam => None,
                Some(_) => picked_name(*anchor, &below, whole_game),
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
        if !own_game && wine.is_none() {
            // Steam can have a library on every drive, each with the same folders in it.
            let library = steps.iter().rposition(|s| s.eq_ignore_ascii_case("steamapps")).map(|i| &steps[i + 1..]);
            let fine = match (library, r.steam.as_ref().and_then(|s| names::steps_below(s, full, true))) {
                (Some([shelf, inside @ ..]), _) if shelf.eq_ignore_ascii_case("common") => inside.len() > usize::from(!whole_game),
                (Some([shelf, inside @ ..]), _) if shelf.eq_ignore_ascii_case("workshop") => inside.len() > 2 && inside[0].eq_ignore_ascii_case("content"),
                (Some(_), _) => false,
                (None, Some(below)) => is_steam_game_folder(&below),
                (None, None) => true,
            };
            if !fine {
                return Some("it belongs to Steam itself");
            }
        }
        if !whole_game && !own_game && steps.iter().any(|s| names::fold(s).ends_with(".app")) {
            return Some("it's a program");
        }
        if ["drive_c", "pfx"].iter().any(|d| full.join(d).is_dir()) && !whole_game {
            return Some("it's a whole Proton or Wine folder");
        }
        None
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
            if names::fold(&name).starts_with("program files")
                && let Some(no) = check_program_files(&below)
            {
                return Some(no);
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
            // The temporary folder is inside the user's own folders, unless it was moved.
            return if names::is_inside(full, &std::env::temp_dir(), true) { None } else { check_drive(steps, whole_game) };
        }
        let second = steps.get(1).map(String::as_str);
        // Where other drives appear, and how many names it takes to get to one.
        let drives = match (first, second) {
            ("mnt" | "media" | "Volumes", _) => Some(2),
            ("run", Some("media")) => Some(3),
            _ => None,
        };
        if let Some(names) = drives {
            if steps.len() <= names || is_drive_top(full) {
                return Some(DRIVE);
            }
            // It may well be the drive of a Windows computer. "/media/me/Disk/Windows" and "/mnt/disk/Windows" both occur.
            return (names..=names + 1).filter_map(|n| steps.get(n..).filter(|s| !s.is_empty())).find_map(|s| check_drive(s, whole_game));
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

/// The same for a place that a person picked, which can be anything at all.
fn picked_name(anchor: Anchor, steps: &[String], whole_game: bool) -> Option<&'static str> {
    let first = steps[0].as_str();
    let maker = |name: &str| OTHER_MAKERS.iter().any(|m| names::fold(name).starts_with(m));
    let is = |name: &str| first.eq_ignore_ascii_case(name);
    match anchor {
        Anchor::Home | Anchor::UserHome if is_personal(first) => check_personal(&steps[1..]),
        // Games from Flatpak keep everything in here, in a folder of their own.
        Anchor::UserHome if is(".var") => (steps.len() < 4 || !steps[1].eq_ignore_ascii_case("app") || maker(&steps[2])).then_some(OTHERS),
        Anchor::UserHome if is("Applications") && whole_game && steps.len() > 1 => None,
        Anchor::Public => check_personal(steps),
        Anchor::Local if is("Packages") => match &steps[1..] {
            [name, _, ..] if !maker(name) => None,
            _ => Some(OTHERS),
        },
        // Programs that install themselves for one user, and what Windows keeps for old ones that write where they may not.
        Anchor::Local if is("Programs") => match &steps[1..] {
            [name, ..] if has(OTHER_PROGRAMS, name) || names::fold(name).starts_with("microsoft") || names::fold(name).starts_with("python") => Some(OTHERS),
            [_] if whole_game => None,
            [_, _, ..] => None,
            _ => Some(OTHERS),
        },
        Anchor::Local if is("VirtualStore") => check_drive(&steps[1..], whole_game),
        Anchor::UserLibrary if steps.get(1).is_some_and(|n| maker(n) || has(OTHER_PROGRAMS, n)) => Some(OTHERS),
        _ if has(OTHER_PROGRAMS, first) => Some(OTHERS),
        _ => first_name(anchor, steps),
    }
}

fn is_personal(name: &str) -> bool {
    // A company's OneDrive is called "OneDrive - Company".
    has(PERSONAL, name) || names::fold(name).starts_with("onedrive - ")
}

/// Inside Documents, Desktop and the like, where another of them is still not one game's own.
fn check_personal(steps: &[String]) -> Option<&'static str> {
    steps.iter().all(|s| is_personal(s) || has(SHARED_FOLDERS, s)).then_some(SHARED)
}

fn check_program_files(steps: &[String]) -> Option<&'static str> {
    let Some(name) = steps.first() else { return Some(MAIN) };
    if name.eq_ignore_ascii_case("Microsoft Games") {
        return (steps.len() < 2).then_some(SHARED);
    }
    let lower = names::fold(name);
    let taken = has(PROGRAM_TREES, name) || has(WINDOWS_TREES, name) || has(OTHER_PROGRAMS, name) || lower.starts_with("windows") || lower.starts_with("microsoft");
    if taken { Some(OTHERS) } else { check_shared(steps) }
}

/// Below the top of a drive that has, or may have, a Windows on it: this one, an older one, or Proton's and Wine's.
fn check_drive(steps: &[String], whole_game: bool) -> Option<&'static str> {
    let Some(first) = steps.first() else { return Some(MAIN) };
    if has(DRIVE_TREES, first) || first.starts_with('$') {
        return Some(OTHERS);
    }
    match names::fold(first).as_str() {
        "program files" | "program files (x86)" => check_program_files(&steps[1..]),
        "programdata" => match steps.get(1) {
            None => Some(MAIN),
            Some(_) => picked_name(Anchor::ProgramData, &steps[1..], whole_game),
        },
        "users" => {
            // users/(name)/AppData/Roaming/(game), or users/(name)/Documents/(game)
            let (shelf, anchor) = match steps.get(2).map(|s| names::fold(s)).as_deref() {
                Some("appdata") if steps.get(3).is_some_and(|s| s.eq_ignore_ascii_case("Local")) => (4, Anchor::Local),
                Some("appdata") => (4, Anchor::Roaming),
                _ => (2, Anchor::Home),
            };
            if steps.len() <= shelf.max(3) { Some(MAIN) } else { picked_name(anchor, &steps[shelf..], whole_game) }
        }
        _ => check_shared(steps),
    }
}

/// Where the Xbox app keeps saves, in a format of its own.
pub(crate) fn is_xbox_save_store(path: &Path) -> bool {
    let has_step = |name: &str| path.components().any(|c| c.as_os_str().eq_ignore_ascii_case(name));
    has_step("wgs") && has_step("SystemAppData")
}

/// userdata/(user number)/(game number), or anything inside.
fn is_steam_game_folder(steps: &[String]) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    steps.len() >= 3 && steps[0].eq_ignore_ascii_case("userdata") && digits(&steps[1]) && digits(&steps[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a second Windows on another drive looks like, which a test can't put at the top of a real drive.
    #[test]
    fn a_drive_with_another_windows_on_it() {
        let check = |p: &str| check_drive(&p.split('/').map(str::to_owned).collect::<Vec<_>>(), false);
        for bad in [
            "Windows", "Windows/System32", "$Recycle.Bin/x", "ProgramData", "ProgramData/Microsoft", "Program Files", "Program Files/Common Files", "Program Files/WindowsApps",
            "Program Files (x86)/Microsoft Office", "Program Files (x86)/Microsoft Games", "Users", "Users/Old", "Users/Old/Documents", "Users/Old/Documents/My Games", "Users/Old/AppData",
            "Users/Old/AppData/Roaming", "Users/Old/AppData/Roaming/Microsoft", "Users/Old/AppData/Roaming/Thunderbird", "Users/Old/OneDrive/Pictures",
            "Users/Old/AppData/Local/Packages/Microsoft.MicrosoftStickyNotes_8/LocalState", "Users/Old/ntuser.dat", "Users/Old/.ssh", "Games", "Epic",
        ] {
            assert!(check(bad).is_some(), "{bad} was accepted");
        }
        for good in [
            "Games/Farm", "Farm", "Program Files/Farm/saves", "Program Files (x86)/Microsoft Games/Age of Farms", "ProgramData/Farm", "Users/Old/Documents/My Games/Farm",
            "Users/Old/AppData/Roaming/Farm", "Users/Old/AppData/Local/VirtualStore/Program Files (x86)/Farm", "Users/Old/AppData/Local/Packages/Maker.Farm_1/LocalState", "Users/Old/OneDrive/Documents/Farm",
        ] {
            assert_eq!(check(good), None, "{good}");
        }
    }
}
