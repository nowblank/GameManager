//! Opens the finished program for real, notes what it shows, and closes it. This runs on GitHub's machines.

use crate::app::App;
use eframe::egui::{self, ViewportCommand};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

static PASSED: AtomicBool = AtomicBool::new(false);

pub struct Check {
    folder: PathBuf,
    start: Instant,
    picture: Option<Receiver<Arc<egui::ColorImage>>>,
}

impl Check {
    pub fn new(folder: impl Into<PathBuf>) -> Check {
        Check { folder: folder.into(), start: Instant::now(), picture: None }
    }

    pub fn passed() -> bool {
        PASSED.load(Ordering::Relaxed)
    }

    pub fn look(&mut self, app: &App, ctx: &egui::Context) {
        ctx.request_repaint_after(Duration::from_millis(100));
        if self.start.elapsed() > Duration::from_secs(240) {
            eprintln!("The window never settled.");
            return ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if let Some(p) = self.picture.as_ref().and_then(|p| p.try_recv().ok()) {
            let mut out = format!("P6 {} {} 255\n", p.width(), p.height()).into_bytes();
            out.extend(p.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]));
            let mixed = p.pixels().iter().any(|c| *c != p.pixels()[0]);
            let games: Vec<String> = app.entries.iter().map(|e| format!("{} ({}, {} places)", e.game.name, e.game.key(), e.scan.as_ref().map_or(0, |s| s.groups.len()))).collect();
            let text = format!("list: {}\nproblem: {}\ngames: {}\n", app.list_status, app.problem.as_deref().unwrap_or("none"), games.join("; "));
            let written = fs::create_dir_all(&self.folder)
                .and_then(|()| fs::File::create(self.folder.join("window.ppm"))?.write_all(&out))
                .and_then(|()| fs::write(self.folder.join("window.txt"), &text));
            println!("{text}");
            PASSED.store(written.is_ok() && mixed && app.has_list() && app.problem.is_none(), Ordering::Relaxed);
            return ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if app.waiting == 0 && !app.looking && self.picture.is_none() && self.start.elapsed() > Duration::from_secs(2) {
            let (send, wait) = channel();
            self.picture = Some(wait);
            ctx.request_screenshot(move |p| drop(send.send(p)));
        }
    }
}
