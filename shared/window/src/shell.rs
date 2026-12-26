//! The system's own dialogs and file manager. Tests put in their own.

use std::path::{Path, PathBuf};
use std::process::Command;

pub enum Pick {
    GameFolder,
    /// A folder or a file where a game keeps something.
    DataFolder,
    DataFile,
    /// Where to save the exported file, with a suggested name.
    ExportTo(String),
    ImportFrom,
}

/// A dialog that is open. Waiting for its answer happens on another thread.
pub type Waiting = Box<dyn FnOnce() -> Option<PathBuf> + Send>;

pub trait Shell: Send + Sync {
    /// Called on the window's own thread, which a Mac insists on.
    fn pick(&self, what: Pick) -> Waiting;
    fn show_folder(&self, folder: &Path);
}

pub struct RealShell;

impl Shell for RealShell {
    fn pick(&self, what: Pick) -> Waiting {
        let dialog = rfd::AsyncFileDialog::new();
        fn wait(answer: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static) -> Waiting {
            Box::new(|| pollster::block_on(answer).map(|f| f.path().to_path_buf()))
        }
        match what {
            // On a Mac most games are one ".app", which counts as a file there.
            #[cfg(target_os = "macos")]
            Pick::GameFolder => wait(dialog.set_title("Pick the game, or the folder it's installed in").pick_file_or_folder()),
            #[cfg(not(target_os = "macos"))]
            Pick::GameFolder => wait(dialog.set_title("Pick the folder the game is installed in").pick_folder()),
            Pick::DataFolder => wait(dialog.set_title("Pick a folder where the game keeps its settings, saves or cache").pick_folder()),
            Pick::DataFile => wait(dialog.set_title("Pick a file with the game's settings or saves").pick_file()),
            Pick::ExportTo(name) => wait(dialog.set_title("Export saves").set_file_name(name).add_filter("Exported saves", &["zip"]).save_file()),
            Pick::ImportFrom => wait(dialog.set_title("Import saves").add_filter("Exported saves", &["zip"]).pick_file()),
        }
    }

    fn show_folder(&self, folder: &Path) {
        if !folder.is_dir() {
            return;
        }
        let program = if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Ok(mut child) = Command::new(program).arg(folder).spawn() {
            std::thread::spawn(move || child.wait());
        }
    }
}
