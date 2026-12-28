//! The window of Game Manager. It's the same on every system; what differs comes in with the [`Pc`].

pub mod app;
mod check;
mod draw;
mod look;
pub mod review;
pub mod settings;
pub mod shell;
mod words;

pub use app::App;

use eframe::egui;
use eframe::egui_wgpu::{WgpuSetup, wgpu};
use gm_core::pc::Pc;
use std::fs::{self, File};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

/// Lets a graphics chip draw, or the processor when `simple` is set or there is no chip.
fn graphics(simple: bool) -> WgpuSetup {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.power_preference = wgpu::PowerPreference::LowPower;
    if simple {
        setup.native_adapter_selector = Some(Arc::new(|all: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
            let fits = |a: &&wgpu::Adapter| surface.is_none_or(|s| a.is_surface_supported(s));
            let all: Vec<&wgpu::Adapter> = all.iter().filter(fits).collect();
            let software = all.iter().find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu);
            software.or(all.first()).map(|a| (*a).clone()).ok_or_else(|| "no way to draw was found".into())
        }));
    }
    WgpuSetup::CreateNew(setup)
}

/// Two copies working on the same files at once would be asking for trouble.
fn only_copy(data_dir: &Path) -> Option<File> {
    fs::create_dir_all(data_dir).ok()?;
    // Windows only lets a file be locked when it was opened for reading or writing, and "append" is neither.
    let lock = File::options().create(true).truncate(false).read(true).write(true).open(data_dir.join("open.lock")).ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

/// Opens the program once more without the graphics chip. True when that worked.
fn try_simple_graphics(args: &[String]) -> bool {
    std::env::current_exe().is_ok_and(|me| std::process::Command::new(me).args(args).arg(SIMPLE).spawn().is_ok())
}

const SIMPLE: &str = "--simple-graphics";

fn tell(text: &str) {
    rfd::MessageDialog::new().set_title("Game Manager").set_description(text).set_level(rfd::MessageLevel::Info).show();
}

/// Opens the window and stays until it's closed.
///
/// `--simple-graphics` draws without the graphics chip, for computers whose driver leaves the window black.
/// `--check FOLDER` opens the window, writes down what it shows and closes it again. GitHub's machines use this.
pub fn run(pc: Pc) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().position(|a| a == "--check").and_then(|i| args.get(i + 1)).map(check::Check::new);
    let Some(lock) = only_copy(&pc.data_dir) else {
        let text = "Game Manager is already open, or its folder can't be used.";
        // Nobody is there to close a message on GitHub's machines.
        if check.is_some() { eprintln!("{text}") } else { tell(text) }
        return ExitCode::FAILURE;
    };
    let mut options = eframe::NativeOptions { centered: true, ..Default::default() };
    let simple = args.iter().any(|a| a == SIMPLE);
    options.wgpu_options.wgpu_setup = graphics(simple);
    const SMALLEST: [f32; 2] = [820.0, 560.0];
    let shape = settings::Settings::load(&pc.data_dir).window.filter(|s| (SMALLEST[0]..20_000.0).contains(&s.width) && (SMALLEST[1]..20_000.0).contains(&s.height));
    options.viewport = egui::ViewportBuilder::default()
        .with_title("Game Manager")
        .with_app_id("GameManager")
        .with_inner_size(shape.map_or([1100.0, 760.0], |s| [s.width, s.height]))
        .with_min_inner_size(SMALLEST)
        .with_maximized(shape.is_some_and(|s| s.maximized));
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        options.viewport = options.viewport.with_icon(icon);
    }
    let checking = check.is_some();
    let open = || eframe::run_native("Game Manager", options, Box::new(|cc| Ok(Box::new(Window { app: App::new(pc, Arc::new(shell::RealShell), &cc.egui_ctx), check }))));
    let Ok(result) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(open)) else {
        // A part that is missing on a Linux system ends up here.
        let text = if cfg!(target_os = "linux") {
            "The window couldn't be opened, probably because a part of the system is missing. Install the package libxkbcommon-x11-0 (called libxkbcommon-x11 on Fedora and Arch) and try again."
        } else {
            "The app had to stop because something unexpected went wrong. Open it again. If it was changing a game, it will offer to put everything back."
        };
        eprintln!("{text}");
        if !checking {
            tell(text);
        }
        return ExitCode::FAILURE;
    };
    match result {
        Ok(()) if !checking || check::Check::passed() => ExitCode::SUCCESS,
        Ok(()) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            // The new copy needs the place of this one.
            drop(lock);
            if !simple && !checking && try_simple_graphics(&args) {
                return ExitCode::SUCCESS;
            }
            if !checking {
                tell(&format!("The window couldn't be opened. Updating the graphics driver usually helps.\n\n{e}"));
            }
            ExitCode::FAILURE
        }
    }
}

struct Window {
    app: App,
    check: Option<check::Check>,
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        logic(&mut self.app, ctx);
        if let Some(c) = &mut self.check {
            c.look(&self.app, ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.app.draw(ui);
    }
}

fn logic(app: &mut App, ctx: &egui::Context) {
    app.catch_up();
    app.note_zoom();
    // Closing halfway through a change would leave it half done.
    if app.busy.is_some() && ctx.input(|i| i.viewport().close_requested()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    } else if ctx.input(|i| i.viewport().close_requested()) {
        let zoom = ctx.zoom_factor();
        app.note_closing(ctx.input(|i| {
            let (v, size) = (i.viewport(), i.viewport().inner_rect?.size() * zoom);
            let maximized = v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false);
            // The size of a window that fills the screen says nothing about the usual one.
            let old = app.settings.window.filter(|_| maximized).map(|s| egui::vec2(s.width, s.height));
            let size = old.unwrap_or(if maximized { egui::vec2(1100.0, 760.0) } else { size });
            Some(settings::Shape { width: size.x, height: size.y, maximized })
        }));
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_copy_at_a_time() {
        let dir = std::env::temp_dir().join(format!("gm-lock-{}", std::process::id()));
        let first = only_copy(&dir).expect("the first copy opens");
        assert!(only_copy(&dir).is_none());
        drop(first);
        assert!(only_copy(&dir).is_some());
        fs::remove_dir_all(dir).unwrap();
    }
}
