//! The step between pressing a button and anything happening: what will be touched, and what won't.

use crate::app::App;
use crate::words;
use gm_core::scan::Group;

const SHOWN: usize = 200;

/// One place in the review, with a box to tick.
pub struct Line {
    pub group: Option<Group>,
    pub title: String,
    pub detail: String,
    pub note: Option<String>,
    pub can_tick: bool,
    pub ticked: bool,
    pub items: Vec<String>,
    pub open: bool,
}

impl Line {
    pub fn plain(title: String, detail: String, mut items: Vec<String>) -> Line {
        if items.len() > SHOWN {
            let more = items.len() - SHOWN;
            items.truncate(SHOWN);
            items.push(format!("and {} more", words::number(more)));
        }
        Line { group: None, title, detail, note: None, can_tick: false, ticked: false, items, open: false }
    }

    pub fn group(g: &Group, ticked: bool, note: Option<String>) -> Line {
        let items = if g.files.len() > 1 { g.files.iter().map(|f| f.full.display().to_string()).collect() } else { vec![] };
        let detail = format!("{} · {}", words::kind(g.kind), words::amount([g]));
        Line { group: Some(g.clone()), note, can_tick: true, ticked, ..Line::plain(words::place(g), detail, items) }
    }
}

pub type OnYes = Box<dyn FnOnce(&mut App, Vec<Group>)>;

pub struct Review {
    pub title: String,
    pub intro: String,
    pub lines_title: &'static str,
    pub lines: Vec<Line>,
    pub kept_title: &'static str,
    pub kept: Vec<Line>,
    pub warnings: Vec<String>,
    pub yes: &'static str,
    pub no: &'static str,
    pub danger: bool,
    /// A box to tick first, for the steps that take saves away.
    pub consent: Option<&'static str>,
    pub has_consent: bool,
    pub on_yes: OnYes,
}

impl Review {
    pub fn new(on_yes: impl FnOnce(&mut App, Vec<Group>) + 'static) -> Review {
        Review {
            title: String::new(),
            intro: String::new(),
            lines_title: "",
            lines: vec![],
            kept_title: "",
            kept: vec![],
            warnings: vec![],
            yes: "Yes",
            no: "Cancel",
            danger: false,
            consent: None,
            has_consent: false,
            on_yes: Box::new(on_yes),
        }
    }

    pub fn chosen(&self) -> impl Iterator<Item = &Group> {
        self.lines.iter().filter(|l| l.ticked).filter_map(|l| l.group.as_ref())
    }

    fn has_ticks(&self) -> bool {
        self.lines.iter().any(|l| l.group.is_some())
    }

    pub fn can_yes(&self) -> bool {
        (self.consent.is_none() || self.has_consent) && (!self.has_ticks() || self.chosen().next().is_some())
    }

    pub fn total(&self) -> String {
        match (self.has_ticks(), self.chosen().next()) {
            (false, _) => String::new(),
            (true, None) => "Nothing is ticked".into(),
            (true, Some(_)) => words::amount(self.chosen()),
        }
    }
}
