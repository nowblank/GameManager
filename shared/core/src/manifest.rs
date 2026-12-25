//! Reads the Ludusavi Manifest (YAML) as a stream, because the file is large.

use crate::System;
use crate::catalog::{GameData, Location, When};
use std::collections::BTreeMap;
use yaml_rust2::Event;
use yaml_rust2::parser::Parser;

pub struct Parsed {
    pub games: Vec<GameData>,
    /// Other names, from the name to the game's real one.
    pub aliases: BTreeMap<String, String>,
}

pub fn parse(text: &str) -> Result<Parsed, String> {
    let mut r = Reader { parser: Parser::new_from_str(text) };
    loop {
        match r.next()? {
            Event::MappingStart(..) => break,
            Event::StreamStart | Event::DocumentStart | Event::Nothing => {}
            _ => return Err("it isn't a list of games".into()),
        }
    }
    let mut out = Parsed { games: Vec::with_capacity(60_000), aliases: BTreeMap::new() };
    r.entries(&mut |r, name| {
        let first = r.next()?;
        if !matches!(first, Event::MappingStart(..)) {
            return r.skip(first);
        }
        let mut game = GameData { name, ..GameData::default() };
        let mut alias = None;
        r.entries(&mut |r, key| r.game_field(&key, &mut game, &mut alias))?;
        match alias {
            Some(real) => drop(out.aliases.insert(game.name, real)),
            None => out.games.push(game),
        }
        Ok(())
    })?;
    Ok(out)
}

struct Reader<'a> {
    parser: Parser<std::str::Chars<'a>>,
}

type Outcome<T = ()> = Result<T, String>;

impl Reader<'_> {
    fn next(&mut self) -> Outcome<Event> {
        self.parser.next_token().map(|(e, _)| e).map_err(|e| e.to_string())
    }

    /// Reads past a value of any shape that began with `first`.
    fn skip(&mut self, first: Event) -> Outcome {
        let mut depth = 0usize;
        let mut e = first;
        loop {
            match e {
                Event::MappingStart(..) | Event::SequenceStart(..) => depth += 1,
                Event::MappingEnd | Event::SequenceEnd => depth = depth.saturating_sub(1),
                Event::StreamEnd | Event::DocumentEnd => return Err("it ends too early".into()),
                _ => {}
            }
            if depth == 0 {
                return Ok(());
            }
            e = self.next()?;
        }
    }

    /// Calls back for each key of a mapping that has begun. The callback must read the value.
    fn entries(&mut self, f: &mut dyn FnMut(&mut Self, String) -> Outcome) -> Outcome {
        loop {
            match self.next()? {
                Event::MappingEnd => return Ok(()),
                Event::Scalar(key, ..) => f(self, key)?,
                _ => return Err("a name is missing".into()),
            }
        }
    }

    /// A mapping that may turn out to be something else, which is then skipped.
    fn map(&mut self, f: &mut dyn FnMut(&mut Self, String) -> Outcome) -> Outcome {
        match self.next()? {
            Event::MappingStart(..) => self.entries(f),
            other => self.skip(other),
        }
    }

    fn scalar(&mut self) -> Outcome<Option<String>> {
        match self.next()? {
            Event::Scalar(v, ..) => Ok(Some(v)),
            other => self.skip(other).map(|()| None),
        }
    }

    /// The plain values of a list, or of a single value. Anything nested counts as `None`.
    fn values(&mut self) -> Outcome<Vec<Option<String>>> {
        match self.next()? {
            Event::Scalar(v, ..) => Ok(vec![Some(v)]),
            Event::SequenceStart(..) => {
                let mut out = vec![];
                loop {
                    match self.next()? {
                        Event::SequenceEnd => return Ok(out),
                        Event::Scalar(v, ..) => out.push(Some(v)),
                        other => {
                            self.skip(other)?;
                            out.push(None);
                        }
                    }
                }
            }
            other => self.skip(other).map(|()| vec![]),
        }
    }

    fn ids(&mut self, into: &mut Vec<u64>) -> Outcome {
        into.extend(self.values()?.into_iter().flatten().filter_map(|v| v.parse::<u64>().ok()));
        Ok(())
    }

    fn ignore(&mut self) -> Outcome {
        let first = self.next()?;
        self.skip(first)
    }

    fn game_field(&mut self, key: &str, game: &mut GameData, alias: &mut Option<String>) -> Outcome {
        match key {
            "alias" => *alias = self.scalar()?,
            "files" => self.map(&mut |r, path| {
                game.files.extend(r.location(path)?);
                Ok(())
            })?,
            "registry" => self.map(&mut |r, path| {
                game.registry.extend(r.location(path)?);
                Ok(())
            })?,
            "installDir" => self.map(&mut |r, dir| {
                game.install_dirs.push(dir);
                r.ignore()
            })?,
            "steam" | "gog" => self.map(&mut |r, k| if k == "id" { r.ids(if key == "steam" { &mut game.steam } else { &mut game.gog }) } else { r.ignore() })?,
            "id" => self.map(&mut |r, k| match k.as_str() {
                "steamExtra" => r.ids(&mut game.steam),
                "gogExtra" => r.ids(&mut game.gog),
                _ => r.ignore(),
            })?,
            "cloud" => self.map(&mut |r, store| {
                if r.scalar()?.as_deref() == Some("true") {
                    game.cloud.push(store);
                }
                Ok(())
            })?,
            _ => self.ignore()?,
        }
        Ok(())
    }

    fn location(&mut self, path: String) -> Outcome<Option<Location>> {
        let mut l = Location { path, ..Location::default() };
        let mut unknown_tag = false;
        let mut conditions = 0;
        self.map(&mut |r, field| match field.as_str() {
            "tags" => {
                for tag in r.values()? {
                    match tag.as_deref() {
                        Some("save") => l.save = true,
                        Some("config") => l.settings = true,
                        // A tag from the future: treat the place as unknown, never as settings.
                        _ => unknown_tag = true,
                    }
                }
                Ok(())
            }
            "when" => match r.next()? {
                Event::SequenceStart(..) => loop {
                    match r.next()? {
                        Event::SequenceEnd => return Ok(()),
                        Event::MappingStart(..) => {
                            conditions += 1;
                            let (mut w, mut usable) = (When::default(), true);
                            r.entries(&mut |r, k| {
                                let v = r.scalar()?;
                                match (k.as_str(), v.as_deref()) {
                                    ("os", Some("windows")) => w.system = Some(System::Windows),
                                    ("os", Some("linux")) => w.system = Some(System::Linux),
                                    ("os", Some("mac")) => w.system = Some(System::Mac),
                                    ("os", Some(_)) => usable = false,
                                    ("store", Some(s)) => w.store = Some(s.to_owned()),
                                    _ => {}
                                }
                                Ok(())
                            })?;
                            if usable {
                                l.when.push(w);
                            }
                        }
                        other => r.skip(other)?,
                    }
                },
                other => r.skip(other),
            },
            _ => r.ignore(),
        })?;
        if unknown_tag {
            l.settings = false;
        }
        // Every condition was about a system this app doesn't run on.
        Ok(if conditions > 0 && l.when.is_empty() { None } else { Some(l) })
    }
}
