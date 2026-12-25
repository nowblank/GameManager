//! The last word on what the app may touch. Anything that isn't clearly one game's own folder is refused, however
//! it got there: a mistake in the location list, a wildcard, a link or an imported file.

use crate::folders::{Anchor, Roots};
use crate::names;
use std::path::{Path, PathBuf};

pub struct Guard {
    pub roots: Roots,
    /// Places that belong to other games or to this app. Nothing inside them may be touched either.
    pub off_limits: Vec<PathBuf>,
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
        let Some(root) = self.roots.get(anchor) else { return Some("its starting folder isn't on this computer") };
        if !full.is_absolute() || !root.is_absolute() {
            return Some("the path isn't complete");
        }
        // On Linux two spellings are two places, so staying inside is checked to the letter.
        let Some(steps) = names::steps_below(root, full, names::HOST_FOLDS) else { return Some("it's outside the folders games use") };
        if steps.is_empty() {
            return Some("it's a main folder that holds other things too");
        }
        if root.parent().is_none() {
            return Some("the game folder is a whole drive");
        }
        let windows = self.roots.windows_names(anchor);
        if steps.iter().any(|s| !names::is_plain_name(s, windows)) {
            return Some("the path has a name with a special meaning");
        }

        // What must be protected is compared loosely, because being too careful here does no harm.
        let r = &self.roots;
        let main = r.folders.all().chain(r.computer.all()).chain(&r.install).chain(&r.steam);
        if main.chain(&self.off_limits).any(|p| names::is_same_or_inside(p, full, true)) {
            return Some("it's a main folder that holds other things too");
        }
        if self.off_limits.iter().any(|p| names::is_same_or_inside(full, p, true)) {
            return Some("it belongs to another game or to this app");
        }

        let first = steps[0].as_str();
        let no = match anchor {
            Anchor::Install => None,
            Anchor::Steam => (!is_steam_game_folder(&steps)).then_some("it isn't one game's own Steam folder"),
            Anchor::Home | Anchor::UserHome if has(HOME_FOLDERS, first) || has(HOME_HIDDEN, first) || names::fold(first).starts_with("ntuser") => Some(OTHERS),
            Anchor::UserConfig if has(CONFIG_TREES, first) => Some(OTHERS),
            Anchor::UserData if has(DATA_TREES, first) => Some(OTHERS),
            Anchor::UserLibrary => check_library(&steps),
            a if a.is_windows() && has(WINDOWS_TREES, first) => Some(OTHERS),
            _ => check_shared(&steps),
        };
        if no.is_some() {
            return no;
        }
        names::find_link(root, &steps).map(|_| "it's a link to another place")
    }
}

/// userdata/(user number)/(game number), or anything inside.
fn is_steam_game_folder(steps: &[String]) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    steps.len() >= 3 && steps[0].eq_ignore_ascii_case("userdata") && digits(&steps[1]) && digits(&steps[2])
}
