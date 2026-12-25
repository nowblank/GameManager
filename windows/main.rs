//! Starts Game Manager on Windows.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    gm_window::run(gm_windows::this_pc())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This is the Windows version. Use the one for your own system.");
}
