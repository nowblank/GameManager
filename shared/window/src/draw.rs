//! Draws the window. Nothing in here changes a game: a press is only noted, and `App::press` does the rest.

use crate::app::{App, Dialog, Entry, Press, Which};
use crate::look::{self, Look, beside, button, button_wide, card, colors, head, link, link_flush, note, path, small, soft, strong, title};
use crate::review::{Line, Review};
use crate::words;
use eframe::egui::{self, Align, CentralPanel, CollapsingHeader, Frame, Id, Key, Layout, Margin, Modal, Panel, Rect, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};
use gm_core::catalog::MatchKind;
use std::time::Duration;

const LIST_ROW: f32 = 50.0;

impl App {
    pub fn draw(&mut self, ui: &mut Ui) {
        let mut presses = vec![];
        let blocked = self.busy.is_some() || self.dialog.is_some() || self.picking;
        ui.add_enabled_ui(!blocked, |ui| {
            let c = colors(ui);
            Panel::left("games")
                .exact_size(300.0)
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
        ui.add(TextEdit::singleline(&mut self.filter).hint_text("Search your games").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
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
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if link(ui, if self.has_practice { "Remove practice game" } else { "Try a practice game" }).clicked() {
                    presses.push(Press::TogglePractice);
                }
                if link(ui, "Backups folder").clicked() {
                    presses.push(Press::BackupsFolder);
                }
            });
            ui.add_space(2.0);
            small(ui, &self.list_status);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui.add_enabled_ui(!self.loading_list, |ui| link(ui, "Update list")).inner.clicked() {
                    presses.push(Press::UpdateList);
                }
                if link(ui, "PCGamingWiki").on_hover_text("Where the locations come from").clicked() {
                    web(ui, "https://www.pcgamingwiki.com/");
                }
                if link(ui, "Credits").on_hover_text("Who made the list and the parts of this app, and their licenses").clicked() {
                    presses.push(Press::Credits);
                }
            });
        });

        if self.entries.is_empty() && !self.looking {
            soft(ui, "No games found yet. Press Add game to pick one yourself, or try the practice game.");
            return;
        }
        let want = self.filter.trim().to_lowercase();
        let shown: Vec<&Entry> = self.entries.iter().filter(|e| want.is_empty() || e.game.name.to_lowercase().contains(&want)).collect();
        if shown.is_empty() && !want.is_empty() {
            soft(ui, "No game by that name here.");
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, LIST_ROW, shown.len(), |ui, rows| {
            for e in &shown[rows] {
                let key = e.game.key();
                if self.draw_row(ui, e, self.selected.as_ref() == Some(&key)) {
                    presses.push(Press::Select(key));
                }
            }
        });
    }

    fn draw_row(&self, ui: &mut Ui, e: &Entry, selected: bool) -> bool {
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
        ui.painter().rect_filled(tile, 7.0, c.pine);
        let initial = e.game.name.chars().find(|c| c.is_alphanumeric()).map_or("?".into(), |c| c.to_uppercase().to_string());
        ui.painter().text(tile.center(), egui::Align2::CENTER_CENTER, initial, egui::TextStyle::Heading.resolve(ui.style()), c.on_pine);
        let words = Rect::from_min_max(egui::pos2(tile.right() + 10.0, rect.top() + 6.0), rect.max - vec2(8.0, 4.0));
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min)));
        inside.spacing_mut().item_spacing.y = 1.0;
        inside.add(egui::Label::new(&e.game.name).truncate());
        inside.add(egui::Label::new(RichText::new(store_text(e)).small().color(c.soft)).truncate());
        r.clicked()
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
        ScrollArea::vertical().id_salt(("page", salt)).auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(28, 24)).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(780.0));
                ui.spacing_mut().item_spacing.y = 4.0;
                match self.current() {
                    Some(e) => self.draw_page(ui, e, presses),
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
        });
        ui.add_space(GAP);

        if let Some(r) = &e.result {
            add(note(ui, &r.text, if r.problem { c.bad } else { c.good }, true), Press::CloseResult);
            ui.add_space(GAP);
        }
        if !e.has_places() && !(self.loading_list && !self.has_list()) {
            card(ui, |ui| {
                ui.label(if !self.has_list() {
                    "The app needs the location list before it can help with this game. Connect to the internet and press Update list."
                } else if e.data.is_none() {
                    "The app couldn't tell which game this is. Pick it from the list to continue."
                } else {
                    "PCGamingWiki's list has no folders for this game yet, so the app leaves it alone."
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

        if e.scan.is_some() {
            for n in e.notices() {
                note(ui, &n, c.note, false);
                ui.add_space(4.0);
            }
            card(ui, |ui| {
                let text = |ui: &mut Ui| {
                    head(ui, "Broken after an update?");
                    soft(ui, settings_text(e));
                    soft(ui, "Your saves stay.");
                };
                add(beside(ui, text, |ui| button(ui, "Reset settings", Look::Main, e.can_reset()).clicked()).1, Press::Reset);
            });
            ui.add_space(GAP);
            card(ui, |ui| {
                head(ui, "Saves");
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
        if !e.backups.is_empty() {
            card(ui, |ui| {
                head(ui, "Backups");
                for b in &e.backups {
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
                }
            });
            ui.add_space(GAP);
        }
        let Some(scan) = &e.scan else { return };
        card(ui, |ui| {
            let text = |ui: &mut Ui| {
                head(ui, "Clear everything");
                soft(ui, "Settings and saves both go, as if the game was never played. A backup is made first.");
            };
            add(beside(ui, text, |ui| button(ui, "Clear everything", Look::DangerLine, e.can_clear()).clicked()).1, Press::Clear);
        });
        ui.add_space(GAP);
        if !scan.groups.is_empty() {
            CollapsingHeader::new("What the app found").show(ui, |ui| {
                for g in &scan.groups {
                    path(ui, words::place(g), false);
                    small(ui, format!("{} · {}", words::kind(g.kind), words::amount([g])));
                    ui.add_space(6.0);
                }
            });
        }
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
    ScrollArea::vertical().max_height((window.y - below).clamp(80.0, 420.0)).auto_shrink([false, true]).show(ui, |ui| {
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

fn draw_which(ui: &mut Ui, w: &mut Which, window: egui::Vec2, presses: &mut Vec<Press>) {
    ui.set_width((window.x - 110.0).min(510.0));
    title(ui, &format!("Which game is {}?", w.name), 20.0);
    let edit = ui.add(TextEdit::singleline(&mut w.search).hint_text("Type the game's name").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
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

fn store_text(e: &Entry) -> String {
    if e.installed { e.game.store_text() } else { "Not installed".into() }
}

fn settings_text(e: &Entry) -> String {
    let Some(scan) = &e.scan else { return String::new() };
    let (inside, outside): (Vec<_>, Vec<_>) = scan.settings().partition(|g| g.in_install_folder());
    if !outside.is_empty() {
        format!("Found {} of settings. The game makes fresh ones the next time it starts.", words::amount(outside))
    } else if !inside.is_empty() {
        format!("The only settings found are in the game's install folder ({}). Check them in the review before you tick any.", words::amount(inside))
    } else {
        "No settings found on this computer, so there's nothing to reset.".into()
    }
}

fn saves_text(e: &Entry) -> String {
    let Some(scan) = &e.scan else { return String::new() };
    if !e.has_saves() {
        return if scan.save_places_known { "No saves found on this computer yet." } else { "The list doesn't say where this game keeps its saves." }.into();
    }
    let last = scan.saves().flat_map(|g| &g.files).map(|f| f.modified).max();
    let when = last.map(|t| format!(" Last changed {}.", words::date(&chrono::DateTime::<chrono::Utc>::from(t)))).unwrap_or_default();
    format!("Found {}.{when}", words::amount(scan.saves()))
}

fn web(ui: &Ui, url: &str) {
    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
}
