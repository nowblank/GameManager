//! Starts Game Manager on a Mac.

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match gm_mac::this_pc() {
        Some(pc) => gm_window::run(pc),
        None => {
            eprintln!("Game Manager couldn't find your home folder.");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This is the Mac version. Use the one for your own system.");
}
