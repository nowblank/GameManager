//! The part of Game Manager that every system shares.
//!
//! Each system's own folder (`windows`, `linux`, `mac`) finds the games and says where that system keeps
//! things. Everything that decides what may be touched, and every change to a file, happens in here.

pub mod added;
pub mod backup;
pub mod catalog;
pub mod changer;
pub mod file_ops;
pub mod folders;
pub mod guard;
pub mod list_store;
pub mod manifest;
pub mod names;
pub mod pc;
pub mod practice;
pub mod registry;
pub mod running;
pub mod save_pack;
pub mod scan;
pub mod stores;
pub mod template;

/// The systems the app runs on, and that a game can be made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum System {
    Windows,
    Linux,
    Mac,
}

impl System {
    /// The system this program was built for.
    pub const fn here() -> System {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_os = "macos") {
            System::Mac
        } else {
            System::Linux
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            System::Windows => "Windows",
            System::Linux => "Linux",
            System::Mac => "macOS",
        }
    }
}
