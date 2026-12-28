//! Draws the window. Nothing in here changes a game: a press is only noted, and `App::press` does the rest.

use crate::app::{App, Dialog, Entry, NameForm, PlaceForm, Press, Show, Which, ZOOM};
use crate::look::{self, Look, beside, button, button_wide, card, colors, head, link, link_flush, note, path, small, soft, strong, title};
use crate::review::{Line, Review};
use crate::settings::Colours;
use crate::words;
use eframe::egui::{self, Align, CentralPanel, CollapsingHeader, ComboBox, Frame, Id, Key, Layout, Margin, Modal, Modifiers, Panel, ProgressBar, Rect, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};
use gm_core::added::Label;
use gm_core::catalog::normalize;
use gm_core::stores::Store;
use gm_core::backup::{Backup, Reason};
use gm_core::catalog::MatchKind;
use gm_core::names;
use gm_core::scan::{Group, Place, Scan};
use std::path::PathBuf;
use std::time::Duration;

const LIST_ROW: f32 = 50.0;
const ROW_GAP: f32 = 2.0;
/// Copying less than this is over before anyone could read how far it is.
const SLOW: u64 = 30 * 1024 * 1024;

impl App {
    pub fn draw(&mut self, ui: &mut Ui) {
        let mut presses = vec![];
        let blocked = self.busy.is_some() || self.dialog.is_some() || self.picking;
        if !blocked && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) && !self.looking {
            presses.push(Press::LookAgain);
        }
        ui.add_enabled_ui(!blocked, |ui| {
            let c = colors(ui);
            Panel::left("games")
                // With large text in a small window, the page needs the room more than the list does.
                .exact_size((ui.available_width() * 0.36).clamp(236.0, 300.0))
                .resizable(false)
                .frame(Frame::new().fill(c.side).inner_margin(Margin { left: 14, right: 14, top: 16, bottom: 12 }))
                .show(ui, |ui| self.draw_side(ui, &mut presses));
            CentralPanel::no_frame().frame(Frame::new().fill(c.back)).show(ui, |ui| self.draw_main(ui, &mut presses));
        });
        self.draw_dialog(ui, &mut presses);
        for p in presses {
            self.press(p);
        }
    }

    // ---- The games on the left ----

    fn draw_side(&mut self, ui: &mut Ui, presses: &mut Vec<Press>) {
        let count = match self.entries.len() {
            _ if self.looking => "Looking for games".to_owned(),
            1 => "1 game".into(),
            n => format!("{} games", words::number(n)),
        };
        ui.horizontal(|ui| {
            head(ui, "Your games");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| small(ui, count));
        });
        ui.add_space(4.0);
        let search = ui.add(TextEdit::singleline(&mut self.filter).hint_text("Search your games").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
        if ui.is_enabled() && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            search.request_focus();
        }
        // Escape takes the keyboard out of the box, and that is the moment to empty it.
        if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.filter.clear();
        }
        self.draw_show(ui);
        ui.add_space(6.0);

        Panel::bottom("side-buttons").show_separator_line(false).frame(Frame::new().inner_margin(Margin { top: 10, ..Margin::ZERO })).show(ui, |ui| {
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 8.0) / 2.0;
                if button_wide(ui, "Add game", Look::Plain, true, half).clicked() {
                    presses.push(Press::AddGame);
                }
                if button_wide(ui, "Look again", Look::Plain, !self.looking, half).clicked() {
                    presses.push(Press::LookAgain);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if link(ui, if self.has_practice { "Remove practice game" } else { "Try a practice game" }).clicked() {
                    presses.push(Press::TogglePractice);
                }
                if link(ui, "Backups folder").clicked() {
                    presses.push(Press::BackupsFolder);
                }
            });
            ui.add_space(2.0);
            if ui.ctx().content_rect().height() > 420.0 {
                small(ui, &self.list_status);
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui.add_enabled_ui(!self.loading_list, |ui| link(ui, "Update list")).inner.clicked() {
                    presses.push(Press::UpdateList);
                }
                if link(ui, "Options").on_hover_text("Text size, colours and keyboard shortcuts").clicked() {
                    presses.push(Press::Options);
                }
                if link(ui, "Credits").on_hover_text("Who made the list and the parts of this app, and their licenses").clicked() {
                    presses.push(Press::Credits);
                }
                ui.add_space(6.0);
                small(ui, concat!("v", env!("CARGO_PKG_VERSION")));
            });
        });

        if self.entries.is_empty() && !self.looking {
            soft(ui, "No games found yet. Press Add game to pick one yourself, or try the practice game.");
            return;
        }
        // Written the way titles are compared, so that "spiderman" finds "Spider-Man".
        let (typed, want) = (self.filter.trim().to_lowercase(), normalize(&self.filter));
        let fits = |e: &Entry| typed.is_empty() || e.game.name.to_lowercase().contains(&typed) || (!want.is_empty() && normalize(&e.game.name).contains(&want));
        let shown: Vec<&Entry> = self.entries.iter().filter(|e| self.show.takes(e) && fits(e)).collect();
        if shown.is_empty() && !self.entries.is_empty() {
            soft(ui, if typed.is_empty() { "No games here right now." } else { "No game by that name here." });
        }
        let at = shown.iter().position(|e| self.selected.as_deref() == Some(&e.game.key()));
        let mut go = None;
        // The arrows walk through the list, also while typing in the search box.
        if ui.is_enabled() && !shown.is_empty() && (search.has_focus() || self.in_rows || ui.memory(|m| m.focused().is_none())) {
            let last = shown.len() - 1;
            for (key, to) in [
                (Key::ArrowDown, at.map_or(0, |i| (i + 1).min(last))),
                (Key::ArrowUp, at.map_or(0, |i| i.saturating_sub(1))),
                (Key::PageDown, at.map_or(0, |i| (i + 8).min(last))),
                (Key::PageUp, at.map_or(0, |i| i.saturating_sub(8))),
            ] {
                if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    go = Some(to);
                }
            }
        }
        if let Some(to) = go.filter(|to| Some(*to) != at) {
            presses.push(Press::Select(shown[to].game.key()));
        }
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if let Some(to) = go.or(at.filter(|_| self.find_row && !self.looking)) {
            let room = ui.available_height();
            area = area.vertical_scroll_offset((to as f32 * (LIST_ROW + ROW_GAP) - (room - LIST_ROW) / 2.0).max(0.0));
        }
        let mut in_rows = false;
        area.show_rows(ui, LIST_ROW, shown.len(), |ui, rows| {
            for i in rows {
                let key = shown[i].game.key();
                let r = self.draw_row(ui, shown[i], self.selected.as_ref() == Some(&key));
                if self.in_rows && go == Some(i) {
                    r.request_focus();
                }
                if r.has_focus() {
                    in_rows = true;
                    // The arrows are handled above. Without this, the window would move on by one more by itself.
                    ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { vertical_arrows: true, ..Default::default() }));
                }
                if r.clicked() {
                    presses.push(Press::Select(key));
                }
            }
        });
        self.in_rows = in_rows;
        if !self.looking {
            self.find_row = false;
        }
    }

    /// Which games to show. Only there when it would make a difference.
    fn draw_show(&mut self, ui: &mut Ui) {
        let mut stores: Vec<Store> = self.entries.iter().filter(|e| e.installed).map(|e| e.game.store).collect();
        stores.sort();
        stores.dedup();
        let some = |s: Show| self.entries.iter().filter(|e| s.takes(e)).count();
        let mut choices = vec![(Show::All, "All games".to_owned())];
        if stores.len() > 1 {
            choices.extend(stores.iter().map(|s| (Show::From(*s), s.name().to_owned())));
        }
        for (show, name) in [(Show::WithBackups, "With backups"), (Show::NoFolders, "No folders known"), (Show::NotInstalled, "Not installed")] {
            if (1..self.entries.len()).contains(&some(show)) && (show != Show::NoFolders || self.has_list()) {
                choices.push((show, name.to_owned()));
            }
        }
        if !choices.iter().any(|c| c.0 == self.show) {
            self.show = Show::All;
        }
        if choices.len() < 3 {
            return;
        }
        let texts: Vec<(Show, String)> = choices.into_iter().map(|(s, name)| (s, format!("{name} ({})", words::number(some(s))))).collect();
        let now = texts.iter().find(|t| t.0 == self.show).map(|t| t.1.clone()).unwrap_or_default();
        let box_ = ComboBox::from_id_salt("show").width(ui.available_width()).selected_text(&now).height(400.0).show_ui(ui, |ui| {
            for (show, text) in texts {
                ui.selectable_value(&mut self.show, show, text);
            }
        });
        // Screen readers say what this box is for.
        box_.response.widget_info(|| egui::WidgetInfo { current_text_value: Some(now.clone()), ..egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Which games to show") });
    }

    fn draw_row(&self, ui: &mut Ui, e: &Entry, selected: bool) -> egui::Response {
        let c = colors(ui);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW), Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &e.game.name));
        if selected || r.hovered() || r.has_focus() {
            ui.painter().rect_filled(rect, 8.0, if selected { c.picked } else { c.picked.gamma_multiply(0.5) });
        }
        if r.has_focus() {
            ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(1.5, c.pine), egui::StrokeKind::Inside);
        }
        let tile = Rect::from_min_size(rect.min + vec2(10.0, 8.0), vec2(34.0, 34.0));
        let (fill, ink) = look::tile(&e.game.name, ui.visuals().dark_mode);
        ui.painter().rect_filled(tile, 7.0, fill);
        let initial = e.game.name.chars().find(|c| c.is_alphanumeric()).map_or("?".into(), |c| c.to_uppercase().to_string());
        ui.painter().text(tile.center(), egui::Align2::CENTER_CENTER, initial, egui::TextStyle::Heading.resolve(ui.style()), ink);
        let words = Rect::from_min_max(egui::pos2(tile.right() + 10.0, rect.top() + 6.0), rect.max - vec2(8.0, 4.0));
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min)));
        inside.spacing_mut().item_spacing.y = 1.0;
        inside.add(egui::Label::new(&e.game.name).truncate());
        inside.add(egui::Label::new(RichText::new(row_text(e, self.has_list())).small().color(c.soft)).truncate());
        r
    }

    // ---- One game on the right ----

    fn draw_main(&mut self, ui: &mut Ui, presses: &mut Vec<Press>) {
        if let Some(p) = &self.problem {
            let (fill, ink) = colors(ui).note;
            Frame::new().inner_margin(Margin { left: 28, right: 28, top: 14, bottom: 0 }).show(ui, |ui| {
                if note(ui, p, (fill, ink), true) {
                    presses.push(Press::CloseProblem);
                }
            });
        }
        let salt = self.selected.clone().unwrap_or_default();
        let mut area = ScrollArea::vertical().id_salt(("page", salt)).auto_shrink(false);
        // What came of a button is at the top, and the button may be far below it.
        if std::mem::take(&mut self.to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(28, 24)).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(780.0));
                ui.spacing_mut().item_spacing.y = 4.0;
                match self.current() {
                    Some(e) => {
                        if !self.settings.welcomed {
                            card(ui, |ui| self.draw_welcome(ui, presses));
                            ui.add_space(18.0);
                        }
                        self.draw_page(ui, e, presses);
                    }
                    None if self.looking => {}
                    None => {
                        title(ui, "Fix a game that broke after an update", 26.0);
                        ui.add_space(6.0);
                        soft(ui, "Pick a game on the left. Reset settings clears its old settings so it makes fresh ones, and keeps your saves. Everything goes to a backup first, so you can undo it.");
                        ui.add_space(10.0);
                        if !self.has_practice && button(ui, "Start with the practice game", Look::Plain, true).clicked() {
                            presses.push(Press::TogglePractice);
                        }
                    }
                }
            });
        });
    }

    /// For someone who opens the app for the first time.
    fn draw_welcome(&self, ui: &mut Ui, presses: &mut Vec<Press>) {
        head(ui, "New here? Three things to know");
        ui.add_space(2.0);
        for line in [
            "1.  Pick the game that broke, and press Reset settings. Your saves stay.",
            "2.  You see the exact files first. Nothing happens until you press the button a second time.",
            "3.  Everything goes to a backup. Restore puts it all back.",
        ] {
            soft(ui, line);
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Got it", Look::Plain, true).clicked() {
                presses.push(Press::Welcomed);
            }
            if !self.has_practice && button(ui, "Practice on a made-up game", Look::Plain, true).clicked() {
                presses.push(Press::TogglePractice);
            }
        });
    }

    fn draw_page(&self, ui: &mut Ui, e: &Entry, presses: &mut Vec<Press>) {
        let c = colors(ui);
        let mut add = |r: bool, p: Press| {
            if r {
                presses.push(p);
            }
        };
        const GAP: f32 = 10.0;

        title(ui, &e.game.name, 26.0);
        let place = match &e.game.install {
            _ if e.is_practice() => "Made-up files, safe to try every button on".to_owned(),
            Some(d) => d.display().to_string(),
            None => "Not installed right now".into(),
        };
        soft(ui, format!("{} · {place}", store_text(e)));
        let can_change = !e.is_practice() && self.has_list();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(t) = self.match_text(e) {
                ui.label(RichText::new(t).color(c.soft));
            }
            if let Some(d) = e.data.as_ref().filter(|_| !e.is_practice())
                && link(ui, "Open its page").clicked()
            {
                web(ui, &d.wiki_url());
            }
            if can_change {
                add(link(ui, "Change game").clicked(), Press::ChangeMatch);
            }
            if self.is_added_game(&e.game.key()) {
                add(link(ui, "Rename").clicked(), Press::Rename);
                add(link(ui, "Remove from list").clicked(), Press::RemoveGame);
            }
        });
        ui.add_space(GAP);

        if let Some(r) = &e.result {
            look::note_with(ui, &r.text, if r.problem { c.bad } else { c.good }, |ui| {
                add(link(ui, "Close").clicked(), Press::CloseResult);
                if let Some(id) = &r.undo {
                    add(button(ui, "Restore", Look::Plain, true).clicked(), Press::Restore(id.clone()));
                }
            });
            ui.add_space(GAP);
        }
        if !e.has_places() && !(self.loading_list && !self.has_list()) {
            card(ui, |ui| {
                ui.label(if !self.has_list() {
                    "The app needs the location list to know this game's folders. Connect to the internet and press Update list, or add a folder yourself below."
                } else if e.data.is_none() {
                    "The app doesn't know this game's folders yet. Pick the game from the list, or add its folders yourself below."
                } else {
                    "PCGamingWiki's list has no folders for this game yet. You can add them yourself below."
                });
                if can_change {
                    ui.add_space(8.0);
                    add(button(ui, "Pick the game", Look::Plain, true).clicked(), Press::ChangeMatch);
                }
            });
            ui.add_space(GAP);
        }
        if e.scanning && e.scan.is_none() && e.has_places() {
            soft(ui, "Looking at this game's files");
        }

        if let Some(scan) = &e.scan {
            for n in e.notices() {
                note(ui, &n, c.note, false);
                ui.add_space(4.0);
            }
            if e.has_places() {
                card(ui, |ui| draw_clear(ui, e, scan, &mut add));
                ui.add_space(GAP);
            }
            if !e.backups.is_empty() {
                card(ui, |ui| draw_backups(ui, e, &mut add));
                ui.add_space(GAP);
            }
            card(ui, |ui| draw_places(ui, e, scan, &mut add));
            ui.add_space(GAP);
        }
        if e.scan.is_some() && e.has_places() {
            card(ui, |ui| {
                head(ui, "Save files");
                soft(ui, saves_text(e));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    add(button(ui, "Export saves", Look::Plain, e.has_saves()).clicked(), Press::Export);
                    add(button(ui, "Import saves", Look::Plain, true).clicked(), Press::Import);
                    let folder = e.scan.as_ref().is_some_and(|s| s.saves().any(|g| g.folder.is_some()));
                    add(button(ui, "Open save folder", Look::Plain, folder).clicked(), Press::OpenSaves);
                });
            });
            ui.add_space(GAP);
        }
        let Some(scan) = &e.scan else { return };
        if !scan.skipped.is_empty() {
            CollapsingHeader::new("Places the app leaves alone").show(ui, |ui| {
                for s in &scan.skipped {
                    path(ui, &s.place, false);
                    small(ui, format!("Left alone because {}.", s.reason));
                    ui.add_space(6.0);
                }
            });
        }
    }

    fn match_text(&self, e: &Entry) -> Option<String> {
        Some(match (e.matched, &e.data) {
            (MatchKind::BuiltIn, _) => return None,
            (_, None) if self.has_list() => "Not matched to a game on PCGamingWiki yet".into(),
            (_, None) => "Waiting for the location list".into(),
            (MatchKind::ByName, Some(d)) => format!("Matched by name to \"{}\" on PCGamingWiki", d.name),
            (_, Some(d)) => format!("Locations for \"{}\" from PCGamingWiki", d.name),
        })
    }

    // ---- What lies on top ----

    fn draw_dialog(&mut self, ui: &mut Ui, presses: &mut Vec<Press>) {
        let ctx = ui.ctx().clone();
        let dark = ui.visuals().dark_mode;
        let window = ctx.content_rect().size();
        let modal = |name: &str| Modal::new(Id::unique(name)).frame(look::dialog(dark)).backdrop_color(look::of(dark).shade);
        // Escape means no. A click beside the dialog does nothing, so that a slip can't close it.
        if self.dialog.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            presses.push(Press::No);
        }
        match &mut self.dialog {
            Some(Dialog::Review(r)) => drop(modal("review").show(&ctx, |ui| draw_review(ui, r, window, presses))),
            Some(Dialog::Which(w)) => drop(modal("which").show(&ctx, |ui| draw_which(ui, w, window, presses))),
            Some(Dialog::Place(f)) => drop(modal("place").show(&ctx, |ui| draw_place_form(ui, f, window, presses))),
            Some(Dialog::Name(f)) => drop(modal("name").show(&ctx, |ui| draw_name_form(ui, f, window, presses))),
            Some(Dialog::Options) => drop(modal("options").show(&ctx, |ui| draw_options(ui, self.settings.colours, window, presses))),
            Some(Dialog::Credits) => drop(modal("credits").show(&ctx, |ui| draw_credits(ui, window, presses))),
            None => {}
        }
        if let Some((what, since)) = &self.busy {
            let soon = Duration::from_millis(250);
            if since.elapsed() < soon {
                ctx.request_repaint_after(soon);
                return;
            }
            modal("busy").show(&ctx, |ui| {
                ui.set_width(280.0);
                head(ui, what);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(18.0).color(colors(ui).pine));
                    small(ui, "Please don't start the game yet.");
                });
                let (done, total) = self.pc.backups.progress.now();
                if total > SLOW {
                    ui.add_space(6.0);
                    ui.add(ProgressBar::new((done as f64 / total as f64) as f32).desired_height(8.0).fill(colors(ui).pine));
                    small(ui, format!("{} of {}", names::size_text(done), names::size_text(total)));
                }
            });
        }
    }
}

fn draw_review(ui: &mut Ui, r: &mut Review, window: egui::Vec2, presses: &mut Vec<Press>) {
    ui.set_width((window.x - 110.0).min(630.0));
    ui.spacing_mut().item_spacing.y = 4.0;
    title(ui, &r.title, 20.0);
    ui.add_space(2.0);
    soft(ui, &r.intro);
    ui.add_space(10.0);
    let below = if r.consent.is_some() { 330.0 } else { 290.0 };
    ScrollArea::vertical().max_height((window.y - below).clamp(120.0, 420.0)).auto_shrink([false, true]).show(ui, |ui| {
        let (fill, ink) = colors(ui).note;
        for w in &r.warnings {
            note(ui, w, (fill, ink), false);
            ui.add_space(6.0);
        }
        for (name, lines) in [(r.lines_title, &mut r.lines), (r.kept_title, &mut r.kept)] {
            if !lines.is_empty() {
                strong(ui, name);
                for l in lines.iter_mut() {
                    draw_line(ui, l);
                }
                ui.add_space(12.0);
            }
        }
    });
    ui.add_space(8.0);
    if let Some(text) = r.consent {
        ui.checkbox(&mut r.has_consent, text);
        ui.add_space(8.0);
    }
    ui.horizontal(|ui| {
        soft_short(ui, &r.total());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let look = if r.danger { Look::Danger } else { Look::Main };
            if button(ui, r.yes, look, r.can_yes()).clicked() {
                presses.push(Press::Yes);
            }
            if button(ui, r.no, Look::Plain, true).clicked() {
                presses.push(Press::No);
            }
        });
    });
}

fn draw_line(ui: &mut Ui, l: &mut Line) {
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        if l.can_tick {
            ui.vertical(|ui| {
                ui.set_width(24.0);
                let tick = ui.add(egui::Checkbox::without_text(&mut l.ticked));
                tick.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, l.ticked, &l.title));
            });
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(if l.can_tick { 6.0 } else { 0.0 });
            path(ui, &l.title, false);
            small(ui, &l.detail);
            if let Some(n) = &l.note {
                let ink = colors(ui).note.1;
                ui.add(egui::Label::new(RichText::new(n).small().color(ink)).wrap());
            }
            if !l.items.is_empty() {
                if link_flush(ui, if l.open { "Hide files" } else { "Show files" }).clicked() {
                    l.open = !l.open;
                }
                if l.open {
                    for i in &l.items {
                        path(ui, i, true);
                    }
                }
            }
        });
    });
    ui.add_space(6.0);
    look::rule(ui);
}

/// Puts the keyboard in a box the moment its dialog opens.
fn start_in(ui: &Ui, box_: &egui::Response) {
    if ui.memory(|m| m.focused().is_none()) {
        box_.request_focus();
    }
}

fn draw_which(ui: &mut Ui, w: &mut Which, window: egui::Vec2, presses: &mut Vec<Press>) {
    ui.set_width((window.x - 110.0).min(510.0));
    title(ui, &format!("Which game is {}?", w.name), 20.0);
    let edit = ui.add(TextEdit::singleline(&mut w.search).hint_text("Type the game's name").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
    start_in(ui, &edit);
    if edit.changed() {
        presses.push(Press::Search);
    }
    ui.add_space(4.0);
    let height = (window.y - 250.0).clamp(120.0, 380.0);
    ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink(false).show(ui, |ui| {
        if w.results.is_empty() && w.search.trim().chars().count() > 1 {
            soft(ui, "No game by that name in the list. Try fewer words.");
        }
        for (name, known) in &w.results {
            let c = colors(ui);
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width() - 4.0, 46.0), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            let edge = egui::Stroke::new(1.0, if r.hovered() || r.has_focus() { c.pine } else { c.line });
            ui.painter().rect(rect, 7.0, if r.hovered() { c.picked } else { c.card }, edge, egui::StrokeKind::Inside);
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 5.0))).layout(Layout::top_down(Align::Min)));
            inside.spacing_mut().item_spacing.y = 1.0;
            inside.add(egui::Label::new(name).truncate());
            inside.add(egui::Label::new(RichText::new(if *known { "Locations known" } else { "No locations listed yet" }).small().color(c.soft)));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                presses.push(Press::PickMatch(name.clone()));
            }
        }
    });
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        if button(ui, "Cancel", Look::Plain, true).clicked() {
            presses.push(Press::No);
        }
        if button(ui, "It isn't in this list", Look::Plain, true).clicked() {
            presses.push(Press::NotListed);
        }
    });
}

/// One row for each kind of data, with its own button.
fn draw_clear(ui: &mut Ui, e: &Entry, scan: &Scan, add: &mut dyn FnMut(bool, Press)) {
    head(ui, "Clear app data");
    soft(ui, "Everything goes to a backup first, so you can undo it. You see the exact files before anything happens.");
    let row = |ui: &mut Ui, name: &str, text: String, label: &str, look: Look, reason: Reason| {
        ui.add_space(8.0);
        look::rule(ui);
        ui.add_space(8.0);
        let words = |ui: &mut Ui| {
            strong(ui, name);
            soft(ui, text);
        };
        beside(ui, words, |ui| button(ui, label, look, e.can(reason)).clicked()).1
    };
    let found = |reason: Reason, about: &str| match scan.taken_by(reason).next() {
        Some(_) => format!("{}. {about}", words::sentence_amount(scan.taken_by(reason))),
        None => "Nothing found on this computer.".into(),
    };
    let everything = found(Reason::ClearEverything, "Settings, saves and the rest all go, as if the game was never played.");
    add(row(ui, "Everything", everything, "Clear everything", Look::DangerLine, Reason::ClearEverything), Press::Clear(Reason::ClearEverything));
    let settings = settings_text(e);
    add(row(ui, "Settings only", settings, "Reset settings", Look::Main, Reason::ResetSettings), Press::Clear(Reason::ResetSettings));
    let cache = found(Reason::ClearCache, "The game makes these again. Settings and saves stay.");
    add(row(ui, "Cache and logs only", cache, "Clear cache and logs", Look::Plain, Reason::ClearCache), Press::Clear(Reason::ClearCache));
    let saves = found(Reason::ClearSaves, "Your progress goes, and the settings stay.");
    add(row(ui, "Saves only", saves, "Clear saves", Look::DangerLine, Reason::ClearSaves), Press::Clear(Reason::ClearSaves));
    if e.can(Reason::ClearUnsorted) {
        let rest = found(Reason::ClearUnsorted, "This is either settings and saves in one place, or nothing says what it is.");
        add(row(ui, "Unsorted data only", rest, "Clear unsorted data", Look::DangerLine, Reason::ClearUnsorted), Press::Clear(Reason::ClearUnsorted));
    }
}

/// The newest backups, right below the buttons that make them. Older ones wait behind a line of text.
fn draw_backups(ui: &mut Ui, e: &Entry, add: &mut dyn FnMut(bool, Press)) {
    const SHOWN: usize = 3;
    ui.horizontal(|ui| {
        head(ui, "Backups");
        let size = names::size_text(e.backups.iter().map(Backup::size).sum());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| small(ui, format!("{}, {size}", words::backups(e.backups.len()))));
    });
    let mut row = |ui: &mut Ui, b: &Backup| {
        ui.add_space(6.0);
        look::rule(ui);
        ui.add_space(6.0);
        let text = |ui: &mut Ui| {
            ui.label(words::date(&b.created));
            small(ui, words::backup_line(b));
        };
        beside(ui, text, |ui| {
            add(button(ui, "Restore", Look::Plain, true).clicked(), Press::Restore(b.id.clone()));
            add(link(ui, "Open").clicked(), Press::OpenBackup(b.id.clone()));
            add(link(ui, "Delete").clicked(), Press::DeleteBackup(b.id.clone()));
        });
    };
    let (new, old) = e.backups.split_at(e.backups.len().min(SHOWN));
    new.iter().for_each(|b| row(ui, b));
    if !old.is_empty() {
        ui.add_space(6.0);
        CollapsingHeader::new(format!("{} older", words::number(old.len()))).id_salt("older backups").show(ui, |ui| old.iter().for_each(|b| row(ui, b)));
    }
}

/// Every place where the game keeps things, first the user's own.
fn draw_places(ui: &mut Ui, e: &Entry, scan: &Scan, add: &mut dyn FnMut(bool, Press)) {
    head(ui, "Where this game keeps its data");
    if scan.places.is_empty() {
        soft(ui, "No folders are known yet. Add the ones where this game keeps its settings, saves or cache.");
    }
    let in_place = |p: &Place| -> Vec<&Group> { scan.groups.iter().filter(|g| g.location == p.location && g.added == p.added.is_some()).collect() };
    let (mine, listed): (Vec<_>, Vec<_>) = scan.places.iter().partition(|p| p.added.is_some());
    for (name, places) in [("Added by you", mine), ("From PCGamingWiki", listed)] {
        if places.is_empty() {
            continue;
        }
        ui.add_space(8.0);
        // The practice game brings its own places.
        strong(ui, if e.is_practice() { "Made up for practice" } else { name });
        let mut done: Vec<&str> = vec![];
        for p in places {
            // The list can name one place twice, for two systems.
            if done.contains(&p.location.as_str()) && !in_place(p).is_empty() {
                continue;
            }
            done.push(&p.location);
            draw_place(ui, p, &in_place(p), add);
        }
    }
    if !e.is_practice() {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            add(button(ui, "Add folder", Look::Plain, true).clicked(), Press::AddFolder);
            add(button(ui, "Add file", Look::Plain, true).clicked(), Press::AddFile);
        });
    }
}

fn draw_place(ui: &mut Ui, p: &Place, groups: &[&Group], add: &mut dyn FnMut(bool, Press)) {
    let line = |ui: &mut Ui, shown: String, detail: String, open: Option<PathBuf>, add: &mut dyn FnMut(bool, Press)| {
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        path(ui, shown, false);
        small(ui, detail);
        if open.is_none() && p.added.is_none() {
            return;
        }
        ui.spacing_mut().interact_size.y = 22.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if let Some(o) = open {
                add(link_flush(ui, "Open folder").clicked(), Press::OpenPlace(o));
            }
            if let Some(a) = &p.added {
                add(link_flush(ui, "Change").on_hover_text("Say what this place holds").clicked(), Press::ChangeLabel(a.path.clone()));
                add(link_flush(ui, "Remove").on_hover_text("Take it off this page. The files stay.").clicked(), Press::RemovePlace(a.path.clone()));
            }
        });
    };
    if let Some(a) = &p.added {
        let found = if let Some(why) = &p.refused {
            format!("left alone, because {why}")
        } else if !p.exists {
            "not there now".into()
        } else if groups.is_empty() {
            "nothing in it that isn't listed in another place here".into()
        } else {
            groups.iter().map(|g| format!("{} {}", words::kind(g.kind).to_lowercase(), words::amount([*g]))).collect::<Vec<_>>().join(", ")
        };
        let detail = format!("You said: {}. Found: {found}.", words::label_short(a.label));
        return line(ui, p.shown.clone(), detail, p.exists.then(|| a.path.clone()), add);
    }
    if groups.is_empty() {
        return line(ui, p.shown.clone(), format!("{} · nothing there now", words::kind(p.kind)), None, add);
    }
    for g in groups {
        line(ui, words::place(g), format!("{} · {}", words::kind(g.kind), words::amount([*g])), g.folder.clone(), add);
    }
}

fn draw_place_form(ui: &mut Ui, f: &mut PlaceForm, window: egui::Vec2, presses: &mut Vec<Press>) {
    ui.set_width((window.x - 110.0).min(560.0));
    ui.spacing_mut().item_spacing.y = 4.0;
    let (l, what) = (&f.look, if f.look.is_dir { "folder" } else { "file" });
    title(ui, &if f.is_new { format!("Add this {what}?") } else { format!("What does this {what} hold?") }, 20.0);
    let height = (window.y - 330.0).clamp(90.0, 300.0);
    ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        path(ui, l.path.display().to_string(), false);
        small(ui, format!("{}, {}", words::files(l.files), names::size_text(l.size)));
        if l.is_dir {
            for s in &l.sample {
                path(ui, s, true);
            }
            if l.files > l.sample.len() {
                small(ui, format!("and {} more", words::number(l.files - l.sample.len())));
            }
        }
        let mut warnings = vec![];
        if l.programs > 0 {
            warnings.push("There are programs in here, so a game may be installed in it. Pick only the part with settings or saves if you can.".to_owned());
        }
        if l.personal > 0 {
            warnings.push(format!("{} in here could be photos, documents or other files of your own. Clearing this place takes them too.", words::files(l.personal)));
        }
        for w in warnings {
            ui.add_space(6.0);
            note(ui, &w, colors(ui).note, false);
        }
    });
    ui.add_space(8.0);
    strong(ui, "What's in it?");
    for label in Label::ALL {
        if ui.radio(f.label == label, words::label(label)).clicked() {
            f.label = label;
        }
    }
    ui.add_space(2.0);
    small(ui, words::label_means(f.label));
    ui.add_space(8.0);
    yes_or_no(ui, if f.is_new { "Add" } else { "Save" }, true, presses);
}

fn draw_name_form(ui: &mut Ui, f: &mut NameForm, window: egui::Vec2, presses: &mut Vec<Press>) {
    ui.set_width((window.x - 110.0).min(420.0));
    title(ui, "What is this game called?", 20.0);
    let edit = ui.add(TextEdit::singleline(&mut f.name).hint_text("Name").char_limit(120).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !f.name.trim().is_empty() {
        presses.push(Press::Yes);
    }
    start_in(ui, &edit);
    ui.add_space(8.0);
    yes_or_no(ui, "Save", !f.name.trim().is_empty(), presses);
}

fn yes_or_no(ui: &mut Ui, yes: &str, can: bool, presses: &mut Vec<Press>) {
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        if button(ui, yes, Look::Main, can).clicked() {
            presses.push(Press::Yes);
        }
        if button(ui, "Cancel", Look::Plain, true).clicked() {
            presses.push(Press::No);
        }
    });
}

fn draw_options(ui: &mut Ui, now: Option<Colours>, window: egui::Vec2, presses: &mut Vec<Press>) {
    ui.set_width((window.x - 110.0).min(460.0));
    title(ui, "Options", 20.0);
    ScrollArea::vertical().max_height((window.y - 170.0).max(80.0)).auto_shrink([false, true]).show(ui, |ui| {
        ui.add_space(4.0);
        strong(ui, "Colours");
        ui.horizontal_wrapped(|ui| {
            for (text, c) in [("Same as the system", None), ("Light", Some(Colours::Light)), ("Dark", Some(Colours::Dark))] {
                if ui.radio(now == c, text).clicked() {
                    presses.push(Press::Colours(c));
                }
            }
        });
        ui.add_space(8.0);
        strong(ui, "Text size");
        ui.horizontal(|ui| {
            let zoom = ui.ctx().zoom_factor();
            let near = |to: f32| (zoom - to).abs() < 0.001;
            if button(ui, "Smaller", Look::Plain, !near(*ZOOM.start())).clicked() {
                presses.push(Press::Zoom(((zoom * 10.0).round() / 10.0 - 0.1).max(*ZOOM.start())));
            }
            ui.label(format!("{:.0}%", zoom * 100.0));
            if button(ui, "Larger", Look::Plain, !near(*ZOOM.end())).clicked() {
                presses.push(Press::Zoom(((zoom * 10.0).round() / 10.0 + 0.1).min(*ZOOM.end())));
            }
            if !near(1.0) && link(ui, "Back to 100%").clicked() {
                presses.push(Press::Zoom(1.0));
            }
        });
        ui.add_space(8.0);
        strong(ui, "On the keyboard");
        let command = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
        for (keys, what) in [
            ("Up, Down".to_owned(), "the game above or below in the list"),
            (format!("{command} F"), "search your games"),
            ("F5".into(), "look for games again"),
            (format!("{command} +, {command} -"), "larger or smaller text"),
            ("Tab, Space".into(), "go to the next button, and press it"),
            ("Esc".into(), "cancel"),
        ] {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(120.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(120.0);
                    ui.label(keys);
                });
                soft_short(ui, what);
            });
        }
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        small(ui, concat!("Game Manager ", env!("CARGO_PKG_VERSION")));
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if button(ui, "Close", Look::Plain, true).clicked() {
                presses.push(Press::No);
            }
        });
    });
}

/// The same text that lies next to the code, so that every copy of the program brings it along.
static NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.md");

fn draw_credits(ui: &mut Ui, window: egui::Vec2, presses: &mut Vec<Press>) {
    // Without the marks that only mean something on GitHub.
    static LINES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        NOTICES.lines().skip(2).filter(|l| !l.starts_with("```")).map(|l| l.trim_start_matches('#').trim_start().replace("**", "")).collect()
    });
    ui.set_width((window.x - 110.0).min(720.0));
    title(ui, "Credits", 20.0);
    let source = |ui: &mut Ui, name: &str, page: &str, text: &str, license: &str, terms: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if link(ui, name).clicked() {
                web(ui, page);
            }
            soft_short(ui, text);
            if link(ui, license).clicked() {
                web(ui, terms);
            }
        });
    };
    source(
        ui,
        "PCGamingWiki",
        "https://www.pcgamingwiki.com/",
        "knows where games keep their files. Its text is shared under",
        "CC BY-NC-SA 3.0",
        "https://creativecommons.org/licenses/by-nc-sa/3.0/",
    );
    source(
        ui,
        "Ludusavi Manifest",
        "https://github.com/mtkennerly/ludusavi-manifest",
        "turns that into the list this app downloads. Its license is",
        "MIT",
        "https://github.com/mtkennerly/ludusavi-manifest/blob/master/LICENSE",
    );
    ui.add_space(4.0);
    head(ui, "Parts written by others");
    let height = (window.y - 290.0).clamp(120.0, 380.0);
    let row = ui.text_style_height(&egui::TextStyle::Small);
    ScrollArea::both().max_height(height).min_scrolled_height(height).auto_shrink(false).show_rows(ui, row, LINES.len(), |ui, rows| {
        for line in &LINES[rows] {
            ui.add(egui::Label::new(RichText::new(line).small()).extend());
        }
    });
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        if button(ui, "Close", Look::Plain, true).clicked() {
            presses.push(Press::No);
        }
    });
}

fn soft_short(ui: &mut Ui, text: &str) {
    let c = colors(ui).soft;
    ui.label(RichText::new(text).color(c));
}

/// The small line below a name in the list.
fn row_text(e: &Entry, has_list: bool) -> String {
    let more = match e.backups.len() {
        0 if has_list && !e.has_places() => " · no folders known".to_owned(),
        0 => String::new(),
        n => format!(" · {}", words::backups(n)),
    };
    store_text(e) + &more
}

fn store_text(e: &Entry) -> String {
    if e.installed { e.game.store_text() } else { "Not installed".into() }
}

fn settings_text(e: &Entry) -> String {
    let Some(scan) = &e.scan else { return String::new() };
    let (inside, outside): (Vec<_>, Vec<_>) = scan.settings().partition(|g| g.in_install_folder());
    if !outside.is_empty() {
        format!("Found {} of settings. The game makes fresh ones the next time it starts, and your saves stay.", words::amount(outside))
    } else if !inside.is_empty() {
        format!("The only settings found are in the game's install folder ({}). Check them in the review before you tick any.", words::amount(inside))
    } else {
        "No settings found on this computer, so there's nothing to reset.".into()
    }
}

fn saves_text(e: &Entry) -> String {
    let Some(scan) = &e.scan else { return String::new() };
    if !e.has_saves() {
        return if scan.save_places_known { "No saves found on this computer yet." } else { "Nothing says where this game keeps its saves." }.into();
    }
    let last = scan.saves().flat_map(|g| &g.files).map(|f| f.modified).max();
    let when = last.map(|t| format!(" Last changed {}.", words::date(&chrono::DateTime::<chrono::Utc>::from(t)))).unwrap_or_default();
    format!("Found {}.{when}", words::amount(scan.saves()))
}

fn web(ui: &Ui, url: &str) {
    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
}
