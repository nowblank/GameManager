//! Keeps a copy of the location list on this computer and refreshes it from the Ludusavi project.

use crate::catalog::{Catalog, GameData};
use crate::manifest;
use chrono::{DateTime, Utc};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read};
use std::path::PathBuf;

pub const SOURCE: &str = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/data/data/manifest.yaml";
const MOST: u64 = 200 * 1024 * 1024;
const FORMAT: u32 = 1;
/// The real list has more than 50,000 games. Fewer than this means a cut-off or wrong page.
const FEWEST: usize = 1000;

/// What came back when asking for a newer list.
pub enum Answer {
    Unchanged,
    New { text: String, tag: Option<String> },
}

/// Fetches the list. Tests put in their own.
pub trait Web: Send + Sync {
    fn get(&self, tag: Option<&str>) -> io::Result<Answer>;
}

pub struct RealWeb;

impl Web for RealWeb {
    fn get(&self, tag: Option<&str>) -> io::Result<Answer> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(300)))
            .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .user_agent(concat!("GameManager/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let mut ask = agent.get(SOURCE);
        if let Some(t) = tag {
            ask = ask.header("If-None-Match", t);
        }
        let mut got = ask.call().map_err(io::Error::other)?;
        if got.status() == 304 {
            return Ok(Answer::Unchanged);
        }
        let tag = got.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_owned);
        let mut text = String::new();
        got.body_mut().as_reader().take(MOST + 1).read_to_string(&mut text)?;
        Ok(Answer::New { text, tag })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Info {
    format: u32,
    tag: Option<String>,
    checked: DateTime<Utc>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    games: Vec<GameData>,
    aliases: BTreeMap<String, String>,
}

pub struct ListStore {
    folder: PathBuf,
    web: Box<dyn Web>,
    /// How long a second try waits, in seconds.
    patience: u64,
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

impl ListStore {
    pub fn new(folder: PathBuf, web: Box<dyn Web>) -> ListStore {
        ListStore { folder, web, patience: 1 }
    }

    /// For tests, which shouldn't have to wait.
    pub fn impatient(self) -> ListStore {
        ListStore { patience: 0, ..self }
    }

    fn data_file(&self) -> PathBuf {
        self.folder.join("places.json.gz")
    }

    fn info_file(&self) -> PathBuf {
        self.folder.join("places-info.json")
    }

    fn info(&self) -> Option<Info> {
        if !self.data_file().is_file() {
            return None;
        }
        serde_json::from_slice::<Info>(&fs::read(self.info_file()).ok()?).ok().filter(|i| i.format == FORMAT)
    }

    /// When the app last made sure that the list is the newest.
    pub fn last_checked(&self) -> Option<DateTime<Utc>> {
        self.info().map(|i| i.checked)
    }

    pub fn load(&self) -> Option<Catalog> {
        self.info()?;
        let mut text = String::new();
        GzDecoder::new(BufReader::new(File::open(self.data_file()).ok()?)).read_to_string(&mut text).ok()?;
        let saved: Saved = serde_json::from_str(&text).ok()?;
        Some(Catalog::new(saved.games, &saved.aliases))
    }

    /// Asks for a newer list. Returns `None` when the one on this computer is already the newest.
    pub fn refresh(&self) -> io::Result<Option<Catalog>> {
        fs::create_dir_all(&self.folder)?;
        let old = self.info();
        match self.ask(old.as_ref().and_then(|i| i.tag.as_deref()))? {
            Answer::Unchanged => {
                let old = old.ok_or_else(|| bad("the list didn't come"))?;
                self.write_info(&Info { checked: Utc::now(), ..old })?;
                Ok(None)
            }
            Answer::New { text, tag } => {
                if text.len() as u64 > MOST {
                    return Err(bad("the location list is far larger than expected"));
                }
                let parsed = manifest::parse(&text).map_err(|e| bad(&format!("the location list can't be read: {e}")))?;
                // A bad download must not replace a good list.
                if parsed.games.len() < FEWEST {
                    return Err(bad("the downloaded location list looks incomplete"));
                }
                let saved = Saved { games: parsed.games, aliases: parsed.aliases };
                let temp = self.data_file().with_extension("new");
                let mut gz = GzEncoder::new(BufWriter::new(File::create(&temp)?), Compression::fast());
                serde_json::to_writer(&mut gz, &saved)?;
                gz.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
                fs::rename(&temp, self.data_file())?;
                self.write_info(&Info { format: FORMAT, tag, checked: Utc::now() })?;
                Ok(Some(Catalog::new(saved.games, &saved.aliases)))
            }
        }
    }

    /// A connection that drops once is common, so this tries a few times.
    fn ask(&self, tag: Option<&str>) -> io::Result<Answer> {
        for pause in [1, 3] {
            match self.web.get(tag) {
                Err(_) => std::thread::sleep(std::time::Duration::from_secs(pause * self.patience)),
                good => return good,
            }
        }
        self.web.get(tag)
    }

    fn write_info(&self, info: &Info) -> io::Result<()> {
        let temp = self.info_file().with_extension("new");
        fs::write(&temp, serde_json::to_vec(info)?)?;
        fs::rename(temp, self.info_file())
    }
}
