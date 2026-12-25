//! Starts Game Manager on Linux.

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match gm_linux::this_pc() {
        Some(pc) => gm_window::run(pc),
        None => {
            eprintln!("Game Manager couldn't find your home folder.");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This is the Linux version. Use the one for your own system.");
}
