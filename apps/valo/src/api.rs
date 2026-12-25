//! Talking to the media server.
//!
//! Two kinds of servers are supported:
//! * **API servers** answer `GET /api/info` with JSON and serve the catalog at
//!   `GET /api/library`, optionally behind `POST /api/login` (see docs/api/).
//! * **Plain file servers** (nginx/Apache/Caddy directory listings): the
//!   listing is crawled and movies/series are guessed from folder and file names.
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;

use crate::util::percent_decode;

pub mod check;

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "wmv", "mpg", "mpeg", "ogv", "ts", "3gp",
];
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];

// ------------------------------------------------------------------ model

/// Lists may come as `null` from servers; treat that like a missing list.
fn null_as_empty<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

/// A list of names, given as strings or as objects named by `title`,
/// `name` or `id` (the PHP server's `removed_movies: [{"id": 3, "title": …}]`).
/// `null` is an empty list.
fn names<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v: Vec<Value> = null_as_empty(d)?;
    Ok(v.into_iter()
        .filter_map(|v| match v {
            Value::String(s) => Some(s),
            Value::Object(o) => ["title", "name", "id"]
                .iter()
                .find_map(|k| match o.get(*k)? {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                }),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .collect())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub enum Kind {
    #[default]
    Movie,
    Series,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Item {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub title: String,
    pub year: Option<u32>,
    pub overview: String,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    /// Landscape artwork (16:9, usually with the title on it) for wide
    /// cards such as Continue watching; the backdrop stands in without it.
    pub thumb: Option<String>,
    #[serde(deserialize_with = "null_as_empty")]
    pub genres: Vec<String>,
    /// Age rating such as "PG-13".
    pub rating: Option<String>,
    /// Seconds.
    pub duration: Option<f64>,
    /// Unix time the item was added to the library.
    pub added: Option<i64>,
    /// Movies only.
    pub stream: Option<String>,
    /// Movies only: subtitle files to pick from in the player.
    #[serde(deserialize_with = "null_as_empty")]
    pub subtitles: Vec<SubtitleTrack>,
    /// Series only.
    #[serde(deserialize_with = "null_as_empty")]
    pub seasons: Vec<Season>,
    #[serde(skip)]
    pub kind: Kind,

    // Optional extras for the details page; sections without data are hidden.
    /// Title artwork (transparent PNG) shown instead of the title text.
    pub logo: Option<String>,
    /// Movies.
    pub director: Option<String>,
    /// Series.
    #[serde(deserialize_with = "null_as_empty")]
    pub creators: Vec<String>,
    #[serde(deserialize_with = "null_as_empty")]
    pub cast: Vec<CastMember>,
    /// Release date, "YYYY-MM-DD".
    pub released: Option<String>,
    /// Series: last year it aired ("2021–2024").
    pub end_year: Option<u32>,
    /// Series: "Netflix".
    pub network: Option<String>,
    /// Series: "Ended", "Returning Series", …
    pub status: Option<String>,
    /// US dollars.
    pub budget: Option<u64>,
    /// Box office, US dollars.
    pub revenue: Option<u64>,
    /// Audience score out of 10, e.g. 7.2 …
    pub score: Option<f32>,
    /// … and where it's from, e.g. "TMDB".
    pub score_source: Option<String>,
    /// Movies: about the video file.
    pub file: Option<FileInfo>,
    /// Critics' quotes.
    #[serde(deserialize_with = "null_as_empty")]
    pub reviews: Vec<Review>,
    /// "tt1375666"
    pub imdb_id: Option<String>,
    /// The collection it belongs to ("Batman"): A to Z, its titles sit
    /// together under that name, in `collection_index` order (else oldest first).
    #[serde(deserialize_with = "name_or_object")]
    pub collection: Option<String>,
    /// Its place in the collection, 0 first.
    pub collection_index: Option<u32>,
    /// An admin marked it as being moved between disks: it can't be played
    /// until they unmark it, and its poster carries a MOVING band. A
    /// series' episodes all follow it.
    #[serde(alias = "moving")]
    pub unavailable: bool,

    // Admin lists and records only.
    /// Movies: it has at least one subtitle.
    pub has_subtitles: Option<bool>,
    /// Series: episodes without a subtitle.
    #[serde(alias = "missing_subtitle_count")]
    pub missing_subtitles: Option<u32>,
    /// Fields an admin edited, which syncs leave alone.
    #[serde(deserialize_with = "null_as_empty")]
    pub locked: Vec<String>,
    pub tmdb_id: Option<Value>,

    /// What a Stremio addon told us that the library has no field for.
    #[serde(skip)]
    pub addon: Option<AddonInfo>,
}

/// Extra details from a Stremio addon.
#[derive(Clone, Default, Debug)]
pub struct AddonInfo {
    pub writers: Vec<String>,
    /// "United States"
    pub country: Option<String>,
    /// "Won 2 Oscars. 159 wins & 220 nominations total"
    pub awards: Option<String>,
    /// A YouTube video id.
    pub trailer: Option<String>,
    /// The addon it came from.
    pub source: String,
}

/// "2021-11-06 00:00:00" (a database timestamp) -> "2021-11-06".
fn trim_date(d: &mut Option<String>) {
    if let Some(s) = d.as_mut() {
        let b = s.as_bytes();
        if s.len() > 10 && b[4] == b'-' && b[7] == b'-' && s.is_char_boundary(10) {
            s.truncate(10);
        }
    }
}

/// `"Batman"` or `{"name": "Batman", …}`; anything else counts as missing.
fn name_or_object<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let name = match Value::deserialize(d)? {
        Value::String(s) => s,
        Value::Object(o) => match o.get("name") {
            Some(Value::String(s)) => s.clone(),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    let name = name.trim();
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

/// An id that may come as a number or a string, as a string.
fn id_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => s,
        Value::Null => String::new(),
        v => v.to_string(),
    })
}

fn id_strings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = Option::<Vec<Value>>::deserialize(d)?.unwrap_or_default();
    Ok(v.into_iter()
        .map(|v| match v {
            Value::String(s) => s,
            v => v.to_string(),
        })
        .collect())
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct CastMember {
    pub name: String,
    pub character: Option<String>,
    pub photo: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct FileInfo {
    /// "1080p"
    pub quality: Option<String>,
    /// "mkv"
    pub container: Option<String>,
    /// "h264"
    pub video_codec: Option<String>,
    /// "aac"
    pub audio_codec: Option<String>,
    pub audio_channels: Option<u32>,
    /// Bits per second.
    pub bitrate: Option<u64>,
    /// Bytes.
    pub size: Option<u64>,
    /// File name.
    pub name: Option<String>,
    /// Where it lives on the server, e.g. "/movies/28 Days Later".
    pub path: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Review {
    pub quote: String,
    /// "Reverse Shot"
    pub source: Option<String>,
    /// "4.5 / 5"
    pub score: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Season {
    pub number: u32,
    pub title: Option<String>,
    #[serde(deserialize_with = "null_as_empty")]
    pub episodes: Vec<Episode>,
}

/// The season number of a show's Featurettes: after every real season, so
/// playing a series still starts at its first episode.
pub const FEATURETTES: u32 = 999;

impl Season {
    pub fn label(&self) -> String {
        self.title.clone().unwrap_or_else(|| match self.number {
            0 => "Specials".into(),
            FEATURETTES => "Featurettes".into(),
            n => format!("Season {n}"),
        })
    }
}

/// "Featurette 2" in place of an episode code ("S01E02") for a featurette.
pub fn featurette(season: u32, ep: u32) -> Option<String> {
    (season == FEATURETTES).then(|| format!("Featurette {ep}"))
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Episode {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub number: u32,
    pub title: String,
    pub overview: String,
    pub still: Option<String>,
    pub duration: Option<f64>,
    pub stream: String,
    /// Air date, "YYYY-MM-DD".
    pub aired: Option<String>,
    /// Audience score out of 10.
    pub score: Option<f32>,
    pub file: Option<FileInfo>,
    #[serde(deserialize_with = "null_as_empty")]
    pub subtitles: Vec<SubtitleTrack>,
    /// Being moved (see [`Item::unavailable`]).
    #[serde(alias = "moving")]
    pub unavailable: bool,
    /// Unix time the episode was added to the library.
    pub added: Option<i64>,
    /// Where its recap, intro and credits are, when the server knows.
    pub markers: Option<Markers>,
}

/// An episode's recap, intro and credits as `[start, end]` seconds
/// (`"markers"` in the library), for the player's skip buttons.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Markers {
    pub recap: Option<[f64; 2]>,
    pub intro: Option<[f64; 2]>,
    pub credits: Option<[f64; 2]>,
}

/// A subtitle file for a movie or episode (`"subtitles"` in the library).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SubtitleTrack {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    /// "en", "nb", …; "und" when unknown.
    pub language: String,
    /// "English (SDH)"
    pub label: Option<String>,
    /// "srt", "vtt", "ass" or "ssa"; taken from the URL when missing.
    pub format: Option<String>,
    /// Only the parts in another language (signs, foreign dialogue).
    pub forced: bool,
    /// With sound descriptions, for the deaf and hard of hearing.
    pub sdh: bool,
    pub url: String,
    /// From a Stremio addon, not our server: fetched without our credentials.
    #[serde(skip)]
    pub external: bool,
}

impl SubtitleTrack {
    pub fn label(&self) -> String {
        match &self.label {
            Some(l) if !l.trim().is_empty() => l.trim().to_owned(),
            _ if self.language.is_empty() || self.language == "und" => "Unknown".into(),
            _ => self.language.clone(),
        }
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Library {
    #[serde(deserialize_with = "null_as_empty")]
    pub movies: Vec<Item>,
    #[serde(deserialize_with = "null_as_empty")]
    pub series: Vec<Item>,
}

/// Where an item goes A to Z: under its collection's name, in the
/// collection's order (else oldest first), otherwise under its title.
pub fn title_key(i: &Item) -> (String, u32, u32, String) {
    let title = i.title.to_lowercase();
    match &i.collection {
        Some(c) => (
            c.to_lowercase(),
            i.collection_index.unwrap_or(u32::MAX),
            i.year.unwrap_or(u32::MAX),
            title,
        ),
        None => (title, 0, 0, String::new()),
    }
}

impl Item {
    /// How many seasons a series has, its Featurettes not counted.
    pub fn season_count(&self) -> usize {
        self.seasons
            .iter()
            .filter(|s| s.number != FEATURETTES)
            .count()
    }

    /// Absolute URLs and tagged ids, as the rest of the app expects them.
    fn finish(&mut self, base: &str, kind: Kind) {
        let fix = |u: &mut Option<String>| {
            if let Some(s) = u.as_mut() {
                *s = join(base, s);
            }
        };
        self.kind = kind;
        trim_date(&mut self.released);
        fix(&mut self.poster);
        fix(&mut self.backdrop);
        fix(&mut self.thumb);
        fix(&mut self.logo);
        for c in &mut self.cast {
            fix(&mut c.photo);
        }
        fix(&mut self.stream);
        self.subtitles.retain(|t| !t.url.is_empty());
        for t in &mut self.subtitles {
            t.url = join(base, &t.url);
        }
        if self.id.is_empty() {
            self.id = self.stream.clone().unwrap_or_else(|| self.title.clone());
        }
        // servers often number movies, series and episodes separately
        let tag = if kind == Kind::Movie {
            "movie"
        } else {
            "series"
        };
        self.id = format!("{tag}:{}", self.id);
        self.seasons.sort_by_key(|s| s.number);
        for s in &mut self.seasons {
            s.episodes.sort_by_key(|e| e.number);
            for e in &mut s.episodes {
                trim_date(&mut e.aired);
                fix(&mut e.still);
                e.stream = join(base, &e.stream);
                e.subtitles.retain(|t| !t.url.is_empty());
                for t in &mut e.subtitles {
                    t.url = join(base, &t.url);
                }
                if e.id.is_empty() {
                    e.id = e.stream.clone();
                }
                e.id = format!("episode:{}", e.id);
                e.unavailable |= self.unavailable;
                // a new episode brings its series back to Recently added
                if s.number != FEATURETTES && e.added > self.added {
                    self.added = e.added;
                }
            }
        }
    }

    /// The id the server knows it by (ours carries a "movie:"/"series:" tag).
    pub fn server_id(&self) -> &str {
        self.id.split_once(':').map_or(&self.id, |(_, id)| id)
    }
}

impl Library {
    pub fn all(&self) -> impl Iterator<Item = &Item> {
        self.movies.iter().chain(&self.series)
    }

    pub fn find(&self, id: &str) -> Option<&Item> {
        self.all().find(|i| i.id == id)
    }

    /// Series, season index and episode index for an episode id.
    pub fn find_episode(&self, ep_id: &str) -> Option<(&Item, usize, usize)> {
        self.series.iter().find_map(|s| {
            s.seasons.iter().enumerate().find_map(|(si, season)| {
                let ei = season.episodes.iter().position(|e| e.id == ep_id)?;
                Some((s, si, ei))
            })
        })
    }

    /// Genres ordered by how many titles have them.
    pub fn genres(&self) -> Vec<String> {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for g in self.all().flat_map(|i| &i.genres) {
            *count.entry(g.as_str()).or_default() += 1;
        }
        let mut v: Vec<_> = count.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.into_iter().map(|(g, _)| g.to_owned()).collect()
    }

    fn finish(&mut self, base: &str) {
        for it in &mut self.movies {
            it.finish(base, Kind::Movie);
        }
        for it in &mut self.series {
            it.finish(base, Kind::Series);
        }
        self.movies.retain(|m| m.stream.is_some());
        self.series
            .retain(|s| s.seasons.iter().any(|x| !x.episodes.is_empty()));
        self.movies.sort_by_cached_key(title_key);
        self.series.sort_by_cached_key(title_key);
    }
}

/// A `null` where a number or flag belongs counts as missing ("duration": null
/// when the server doesn't know it yet).
fn null_as_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Someone else who played a movie or a series (`GET /api/watchers/…`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Watcher {
    pub name: String,
    pub display_name: Option<String>,
    /// Watched the movie, or every episode of the series.
    #[serde(deserialize_with = "null_as_default")]
    pub completed: bool,
    /// Unix time they last played it.
    #[serde(deserialize_with = "null_as_default")]
    pub updated: i64,
    /// For a series: the episodes they watched, by the library's episode id
    /// or as "S01E02". Empty from servers that don't send it.
    #[serde(deserialize_with = "id_strings")]
    pub episodes: Vec<String>,
    /// For a series: every episode they played at all (0–100%), named like
    /// `episodes`. Empty from servers that don't send it.
    #[serde(deserialize_with = "id_strings", alias = "started", alias = "watching")]
    pub viewed: Vec<String>,
}

/// A title other users played lately (`GET /api/watchers`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Viewed {
    /// "movie" or "series"
    #[serde(rename = "type")]
    pub kind: String,
    /// The library's id for it; a number or a string.
    pub id: Value,
    /// Who played it, latest first.
    #[serde(deserialize_with = "null_as_empty")]
    pub watchers: Vec<Watcher>,
}

impl Viewed {
    /// Our id for it ("movie:42").
    pub fn key(&self) -> Option<String> {
        let id = match &self.id {
            Value::String(s) if !s.is_empty() => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        matches!(self.kind.as_str(), "movie" | "series").then(|| format!("{}:{id}", self.kind))
    }
}

impl Watcher {
    /// Their display name, or the username.
    pub fn shown(&self) -> &str {
        self.display_name
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .unwrap_or(&self.name)
    }
}

/// One title's watch state as `/api/progress` sends and takes it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Watched {
    /// "movie" or "episode"
    #[serde(rename = "type")]
    pub kind: String,
    /// The library's id for it; a number or a string.
    pub id: Value,
    #[serde(deserialize_with = "null_as_default")]
    pub position: f64,
    #[serde(deserialize_with = "null_as_default")]
    pub duration: f64,
    /// Watched to the end (the server decides where that is).
    #[serde(deserialize_with = "null_as_default")]
    pub completed: bool,
    /// Unix time of the last change.
    #[serde(deserialize_with = "null_as_default")]
    pub updated: i64,
}

impl Watched {
    /// The id the rest of the app uses ("movie:42"; see [`Library::finish`]).
    pub fn key(&self) -> Option<String> {
        let id = match &self.id {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        matches!(self.kind.as_str(), "movie" | "episode").then(|| format!("{}:{id}", self.kind))
    }

    /// The reverse of [`Watched::key`]. Ids that look like numbers go out as numbers.
    pub fn from_key(key: &str, position: f64, duration: f64) -> Option<Self> {
        let (kind, id) = key.split_once(':')?;
        if !matches!(kind, "movie" | "episode") {
            return None;
        }
        let id = match id.parse::<u64>() {
            Ok(n) if n.to_string() == id => Value::from(n),
            _ => Value::from(id),
        };
        Some(Self {
            kind: kind.to_owned(),
            id,
            position,
            duration,
            ..Default::default()
        })
    }
}

/// A My list change (`/api/mylist`) or a title taken off Continue watching
/// (`/api/hidden`), as the server sends and takes them.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Listed {
    /// "movie" or "series"
    #[serde(rename = "type")]
    pub kind: String,
    /// The library's id for it; a number or a string.
    pub id: Value,
    /// An addon's id for a title that isn't on the server ("tt1375666").
    pub addon_id: Option<String>,
    /// On My list (`false`: taken off). Not used for `/api/hidden`.
    #[serde(deserialize_with = "null_as_default")]
    pub on: bool,
    /// Unix time of the change.
    #[serde(deserialize_with = "null_as_default")]
    pub updated: i64,
}

impl Listed {
    /// The id the rest of the app uses: "movie:42", or "addon:movie:tt1375666"
    /// (see [`crate::addons::remote_id`]).
    pub fn key(&self) -> Option<String> {
        if !matches!(self.kind.as_str(), "movie" | "series") {
            return None;
        }
        if let Some(a) = self.addon_id.as_ref().filter(|a| !a.is_empty()) {
            return Some(crate::addons::remote_id(&self.kind, a));
        }
        let id = match &self.id {
            Value::String(s) if !s.is_empty() => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        Some(format!("{}:{id}", self.kind))
    }

    /// The body for a POST: `{"type", "id"}` or `{"type", "addon_id"}`; `None`
    /// for an id that isn't a title's.
    pub fn body(key: &str) -> Option<Value> {
        if let Some((kind, id)) = crate::addons::split_remote(key) {
            return Some(serde_json::json!({ "type": kind, "addon_id": id }));
        }
        let (kind, id) = key.split_once(':')?;
        if !matches!(kind, "movie" | "series") {
            return None;
        }
        let id = match id.parse::<u64>() {
            Ok(n) if n.to_string() == id => Value::from(n),
            _ => Value::from(id),
        };
        Some(serde_json::json!({ "type": kind, "id": id }))
    }
}

// ----------------------------------------------------------------- client

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Api,
    Directory,
}

#[derive(Clone, Debug)]
pub struct ServerInfo {
    pub name: String,
    pub auth: bool,
    pub mode: Mode,
}

#[derive(Deserialize)]
struct InfoJson {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    auth: bool,
}

#[derive(Deserialize)]
pub struct Session {
    pub token: String,
    #[serde(default)]
    pub name: Option<String>,
    /// The server lets this user open its /admin page.
    #[serde(default)]
    pub admin: bool,
}

/// The server rejected our token; the user has to sign in again.
#[derive(Debug)]
pub struct Unauthorized;

impl std::fmt::Display for Unauthorized {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("session expired, please sign in again")
    }
}
impl std::error::Error for Unauthorized {}

/// `GET /api/me`.
#[derive(Deserialize)]
pub struct Me {
    #[serde(default)]
    pub admin: bool,
    /// An admin asked them to pick a new password.
    #[serde(default)]
    pub must_change_password: bool,
    /// The profile this sign-in is on, on servers with profiles.
    #[serde(default)]
    pub profile: Option<Profile>,
}

/// One of the signed-in account's profiles (`GET /api/profiles`): who's
/// watching, with their own progress and My list.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// The account's own profile, which can't be deleted.
    #[serde(default)]
    pub main: bool,
    /// Has an age limit: only titles rated for `max_age` or younger.
    #[serde(default)]
    pub kid: bool,
    #[serde(default)]
    pub max_age: Option<u32>,
    /// Switching into it asks for its 4-digit PIN.
    #[serde(default)]
    pub locked: bool,
}

/// `GET /api/profiles`.
#[derive(Clone, Debug, Deserialize)]
pub struct Profiles {
    pub profiles: Vec<Profile>,
    /// The profile this sign-in is on now.
    #[serde(default)]
    pub current: Option<String>,
    /// How many profiles an account can have.
    #[serde(default = "five")]
    pub max: usize,
    /// False on a kids profile: it can pick a profile but not change them.
    #[serde(default)]
    pub can_manage: bool,
}

fn five() -> usize {
    5
}

/// Choosing a locked profile needs its PIN (or the PIN given was wrong).
#[derive(Debug)]
pub struct PinNeeded(pub String);

impl std::fmt::Display for PinNeeded {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for PinNeeded {}

/// A user as the admin API lists them.
#[derive(Clone, Debug, Deserialize)]
pub struct AdminUser {
    pub name: String,
    /// Shown instead of the username, when it differs.
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub admin: bool,
    /// A kids account: they only see titles rated for `max_age`.
    #[serde(default)]
    pub kid: bool,
    #[serde(default)]
    pub max_age: Option<u32>,
    /// Asked to pick a new password the next time they open the app.
    #[serde(default)]
    pub must_change_password: bool,
    /// How many devices are signed in.
    #[serde(default)]
    pub sessions: Option<u32>,
    /// Unix seconds of their last saved watch progress.
    #[serde(default)]
    pub last_active: Option<i64>,
}

/// Active this recently, a user counts as using Valo right now.
pub const ACTIVE_NOW_SECS: i64 = 5 * 60;

impl AdminUser {
    /// Used Valo in the last five minutes: an open app talks to the server
    /// at least once a minute, so this means it's open now.
    pub fn active_now(&self) -> bool {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        self.last_active.is_some_and(|t| now - t < ACTIVE_NOW_SECS)
    }
}

/// What `POST /api/admin/rescan` found.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Rescan {
    pub movies: Option<usize>,
    pub series: Option<usize>,
    pub episodes: Option<usize>,
    /// The scan carries on in the background, so new titles show up later.
    pub running: bool,
}

/// A movie or series folder files can be uploaded into
/// (`GET /api/admin/upload/folders`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct UploadRoot {
    /// "movies-0", "series-1": what the other upload calls name it by.
    pub id: String,
    /// "movies" or "series".
    pub kind: String,
    /// "Disk 1", "Disk 2"; `None`: the server couldn't tell.
    pub disk: Option<String>,
    /// Where it is on the server.
    pub path: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub writable: bool,
}

impl UploadRoot {
    /// "Disk 1 · Movies".
    pub fn label(&self) -> String {
        let kind = if self.kind == "series" {
            "Series"
        } else {
            "Movies"
        };
        match &self.disk {
            Some(d) => format!("{d} · {kind}"),
            None => format!("{kind} · {}", self.path),
        }
    }
}

/// A file in a folder being browsed for Upload.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UploadFile {
    pub name: String,
    pub size: u64,
}

/// A folder in a folder being browsed for Upload.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UploadDir {
    pub name: String,
}

/// The upload roots, and with one asked for, what's in a folder of it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UploadFolders {
    #[serde(deserialize_with = "null_as_empty")]
    pub roots: Vec<UploadRoot>,
    /// The largest chunk the server takes at once, in bytes.
    pub chunk_size: u64,
    /// The server can rename and delete what's in the folders.
    pub manage: bool,
    /// The root and folder (relative to it, "" for the root) listed.
    pub root: Option<String>,
    pub path: String,
    #[serde(deserialize_with = "null_as_empty")]
    pub folders: Vec<UploadDir>,
    #[serde(deserialize_with = "null_as_empty")]
    pub files: Vec<UploadFile>,
}

impl UploadFolders {
    /// A root's label by its id; the id when it's gone.
    pub fn label_by_id(&self, id: &str) -> String {
        self.roots
            .iter()
            .find(|r| r.id == id)
            .map_or_else(|| id.to_owned(), UploadRoot::label)
    }
}

/// An upload the server is taking (`/api/admin/uploads`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UploadInfo {
    pub id: String,
    pub root: String,
    pub path: String,
    pub filename: String,
    pub size: u64,
    /// How much has arrived: where the next chunk starts.
    pub offset: u64,
    pub chunk_size: u64,
    /// Who started it.
    pub by: String,
    /// ISO 8601.
    pub started_at: String,
}

/// What the server did with a chunk.
#[derive(Debug, PartialEq)]
pub enum Chunk {
    /// Taken: the upload is this far now.
    Taken(u64),
    /// It didn't start where the upload is: send from here instead.
    Moved(u64),
}

/// `GET /api/admin/status`: how the server and what it talks to are doing.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AdminStatus {
    /// The server's own version, e.g. "1.4.0".
    pub version: Option<String>,
    /// Seconds since the server started.
    pub uptime: Option<u64>,
    /// Outside services: metadata source, Discord bot, database, …
    #[serde(deserialize_with = "null_as_empty")]
    pub services: Vec<Service>,
    /// The server's own library checks. When it sends any, they replace
    /// the app's, so the page shows what the website shows.
    #[serde(deserialize_with = "null_as_empty")]
    pub health: Vec<HealthCheck>,
    /// The server's own numbers; they win over counting the library.
    pub library: Option<LibraryStats>,
    /// Upgrade images: the run going on now, or the last one's totals.
    pub image_upgrades: Option<UpgradeRun>,
}

/// One run of Upgrade images (`GET /api/admin/images`, and its totals in
/// `/api/admin/status`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UpgradeRun {
    pub running: bool,
    /// ISO 8601.
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    /// Titles to check, and checked so far.
    pub total: u64,
    pub checked: u64,
    /// Images replaced with a larger one, missing ones downloaded, ones
    /// already the largest, and ones that couldn't be done.
    pub upgraded: u64,
    pub added: u64,
    pub kept: u64,
    pub failed: u64,
    #[serde(deserialize_with = "null_as_empty")]
    pub changes: Vec<ImageChange>,
    #[serde(deserialize_with = "null_as_empty")]
    pub failures: Vec<ImageFailure>,
}

impl UpgradeRun {
    /// When it finished (else started), as Unix time.
    pub fn when(&self) -> Option<i64> {
        iso_unix(self.finished_at.as_deref().or(self.started_at.as_deref())?)
    }

    /// How long it took, in seconds.
    pub fn took(&self) -> Option<i64> {
        Some(iso_unix(self.finished_at.as_deref()?)? - iso_unix(self.started_at.as_deref()?)?)
    }
}

/// An image Upgrade images replaced or added.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ImageChange {
    pub title: String,
    /// "movie" or "series".
    pub kind: String,
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    /// "poster", "backdrop", "thumb" or "logo".
    pub slot: String,
    /// The old image's size; `None`: there was none.
    pub from: Option<[u32; 2]>,
    pub to: [u32; 2],
    pub tier: String,
}

/// An image Upgrade images couldn't do, and why.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ImageFailure {
    pub title: String,
    pub kind: String,
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub slot: String,
    pub reason: String,
}

/// The Admin page's Images section (`GET /api/admin/images`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ImagesReport {
    pub running: bool,
    pub current: Option<UpgradeRun>,
    pub last: Option<UpgradeRun>,
    /// Earlier runs' totals, newest first.
    #[serde(deserialize_with = "null_as_empty")]
    pub runs: Vec<UpgradeRun>,
    /// Per slot: how many images are "4K", "1440p", "1080p", "720p", "SD",
    /// "missing", and "locked" (set by hand).
    pub library: std::collections::BTreeMap<String, std::collections::BTreeMap<String, u64>>,
    /// The server has a TMDB key.
    pub tmdb: bool,
}

/// "2026-11-19T19:46:28+00:00" (or …Z, or without an offset, read as UTC)
/// as Unix time.
pub fn iso_unix(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, sec) = (n(11..13)?, n(14..16)?, n(17..19)?);
    // days since 1970-01-01 (Howard Hinnant's days_from_civil)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    // the offset after the seconds (and any fraction)
    let rest = s[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match rest.as_bytes().first() {
        Some(b'+' | b'-') => {
            let sign = if rest.starts_with('-') { -1 } else { 1 };
            let oh: i64 = rest.get(1..3)?.parse().ok()?;
            let om: i64 = rest.get(4..6).and_then(|m| m.parse().ok()).unwrap_or(0);
            sign * (oh * 3600 + om * 60)
        }
        _ => 0,
    };
    Some(days * 86_400 + h * 3600 + mi * 60 + sec - off)
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LibraryStats {
    pub movies: Option<u64>,
    pub series: Option<u64>,
    pub episodes: Option<u64>,
    /// Bytes.
    pub size: Option<u64>,
    pub users: Option<u64>,
    /// Any other numbers the server counts ("mp4", "series_complete"),
    /// shown as more tiles.
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Service {
    pub name: String,
    pub ok: bool,
    /// "online, 3 guilds", "no API key"
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct HealthCheck {
    /// "Files without a database entry"
    pub label: String,
    pub count: usize,
    /// Examples (file paths, titles), shown when the row is opened.
    #[serde(deserialize_with = "null_as_empty")]
    pub items: Vec<String>,
    /// The titles it's about, so the app can open them in the editor.
    #[serde(deserialize_with = "null_as_empty")]
    pub titles: Vec<CollectionItem>,
}

/// One TMDB image an admin can pick for a title's poster, backdrop,
/// thumbnail or logo (`GET /api/admin/<kind>/<id>/images?type=…`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TmdbImage {
    /// The full-size file, which the server downloads when it's picked.
    pub url: String,
    /// A small copy for the picker.
    pub preview: String,
    pub width: u32,
    pub height: u32,
    /// "4K", "1440p", "1080p", "720p" or "SD", by the long edge.
    pub tier: String,
    /// The text on it ("en"); `None` for no text.
    pub language: Option<String>,
    pub votes: f64,
    /// The one a sync would take.
    pub best: bool,
}

impl TmdbImage {
    /// "3840 × 2160 · no text"
    pub fn caption(&self) -> String {
        let lang = match self.language.as_deref() {
            None | Some("") | Some("xx") => "no text".to_owned(),
            Some(l) => l.to_uppercase(),
        };
        format!("{} × {} · {lang}", self.width, self.height)
    }
}

/// What a sync found (`POST /api/admin/sync/<what>`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SyncReport {
    #[serde(deserialize_with = "names")]
    pub added: Vec<String>,
    #[serde(deserialize_with = "names")]
    pub removed: Vec<String>,
    #[serde(deserialize_with = "names")]
    pub updated: Vec<String>,
    /// The changes were written (false: a dry run).
    pub applied: bool,
    /// It carries on in the background; follow the log.
    pub running: bool,
    pub message: Option<String>,
    /// Episode files without `SxxEyy` in the name: numbered from their
    /// season folder, or ones the server couldn't place. Shown as a warning.
    #[serde(deserialize_with = "null_as_empty")]
    pub unnamed: Vec<String>,
    /// Titles whose image files are gone, which the next movie or series
    /// sync downloads again (`missing_images`, or `missing_art`).
    #[serde(alias = "missing_art")]
    pub missing_images: MissingImages,
    /// Files on disk that aren't in the library yet. Unlike `added`,
    /// applying the folder sync doesn't add them: _Sync movies_ or _Sync
    /// series_ does.
    pub new: MissingImages,
    /// Files whose names don't follow the library's naming, often with the
    /// name the server would give them after an arrow (`unrenamed`).
    #[serde(skip)]
    pub to_rename: Vec<String>,
    /// Entries no sync has fetched details for yet (`unedited`).
    #[serde(skip)]
    pub unedited_list: Vec<String>,
    /// Changes per kind (movies, series) when the server lists them apart,
    /// counted before `added` and `removed` drop repeated names.
    #[serde(skip)]
    split: Option<(usize, usize)>,
    /// The names those per-kind lists held: the rest of `added` and
    /// `removed` is placed by its path.
    #[serde(skip)]
    sorted: HashSet<String>,

    // Other shapes servers answer with, folded into the above by `tidy`.
    #[serde(deserialize_with = "names")]
    added_movies: Vec<String>,
    #[serde(deserialize_with = "names")]
    added_series: Vec<String>,
    #[serde(deserialize_with = "names")]
    removed_movies: Vec<String>,
    #[serde(deserialize_with = "names")]
    removed_series: Vec<String>,
    dry_run: Option<bool>,
    started: bool,
    /// `{"movies": […], "series": […], "seasons": […], "episodes": […]}`
    unrenamed: MissingImages,
    unedited: MissingImages,
}

impl SyncReport {
    /// Fold per-kind lists, `unrenamed`, `unedited`, `dry_run` and
    /// `started` into the documented fields; `accepted` is a `202` answer
    /// (started, not done).
    fn tidy(mut self, accepted: bool) -> Self {
        self.to_rename = self.unrenamed.lines();
        self.unedited_list = self.unedited.lines();
        let movies = self.added_movies.len() + self.removed_movies.len();
        let series = self.added_series.len() + self.removed_series.len();
        if movies + series > 0 {
            self.split = Some((movies, series));
        }
        self.sorted = [
            &self.added_movies,
            &self.added_series,
            &self.removed_movies,
            &self.removed_series,
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        // servers that send both shapes list each file twice: once is enough
        let fold = |all: &mut Vec<String>, more: Vec<String>| {
            for f in more {
                if !all.contains(&f) {
                    all.push(f);
                }
            }
        };
        fold(&mut self.added, std::mem::take(&mut self.added_movies));
        fold(&mut self.added, std::mem::take(&mut self.added_series));
        fold(&mut self.removed, std::mem::take(&mut self.removed_movies));
        fold(&mut self.removed, std::mem::take(&mut self.removed_series));
        if let Some(dry) = self.dry_run {
            self.applied = !dry;
        }
        if self.started || accepted {
            self.running = true;
            self.applied = true;
        }
        self
    }

    /// Whether this folder scan found work for _Sync movies_ (`Kind::Movie`)
    /// or _Sync series_: new or removed files of that kind, or missing
    /// images (an episode's count for its series). A file the app can't
    /// place counts for both, and so does a scan still running.
    pub fn has_work(&self, kind: Kind) -> bool {
        let of_kind = |g: &MissingImages| match kind {
            Kind::Movie => !g.movies.is_empty(),
            Kind::Series => !g.series.is_empty() || !g.seasons.is_empty() || !g.episodes.is_empty(),
        };
        let images = of_kind(&self.missing_images) || of_kind(&self.new);
        if self.running || images {
            return true;
        }
        let (movies, series) = self.split.unwrap_or_default();
        if if kind == Kind::Movie { movies } else { series } > 0 {
            return true;
        }
        self.added
            .iter()
            .chain(&self.removed)
            .filter(|p| !self.sorted.contains(*p))
            .any(|p| path_kind(p).is_none_or(|k| k == kind))
    }
}

/// Whether a media file's path is a movie's or an episode's: by its top
/// folder (`/media/movies/…`, `Series/…`), else by an `S01E02` in it.
fn path_kind(path: &str) -> Option<Kind> {
    for seg in path.split(['/', '\\']) {
        match seg.to_lowercase().as_str() {
            "movies" | "movie" | "films" | "film" => return Some(Kind::Movie),
            "series" | "tv" | "shows" | "tv shows" | "tvshows" => return Some(Kind::Series),
            _ => {}
        }
    }
    let b = path.to_lowercase().into_bytes();
    let digits = |i: usize| b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    (0..b.len())
        .any(|i| {
            let n = if b[i] == b's' { digits(i + 1) } else { 0 };
            (1..=2).contains(&n) && b.get(i + 1 + n) == Some(&b'e') && digits(i + 2 + n) > 0
        })
        .then_some(Kind::Series)
}

/// Lists from a folder scan grouped by kind, as lines: titles whose image
/// files are missing ("Arcane (poster, logo)"), new files, files to rename.
/// Servers send `{"movies": […], "series": […], "seasons": […],
/// "episodes": […]}` with strings or objects (`title`, `year`, `season`,
/// `episode`, `missing`), or one list of objects with a `type`.
#[derive(Clone, Debug, Default)]
pub struct MissingImages {
    pub movies: Vec<String>,
    pub series: Vec<String>,
    pub seasons: Vec<String>,
    pub episodes: Vec<String>,
}

impl MissingImages {
    pub fn len(&self) -> usize {
        self.movies.len() + self.series.len() + self.seasons.len() + self.episodes.len()
    }

    /// Every line, movies first.
    pub fn lines(&self) -> Vec<String> {
        [&self.movies, &self.series, &self.seasons, &self.episodes]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn group(&mut self, kind: &str) -> Option<&mut Vec<String>> {
        match kind.to_lowercase().as_str() {
            "movies" | "movie" => Some(&mut self.movies),
            "series" | "show" | "shows" => Some(&mut self.series),
            "seasons" | "season" => Some(&mut self.seasons),
            "episodes" | "episode" => Some(&mut self.episodes),
            _ => None,
        }
    }

    /// One entry as a line: a string as it is; an object as
    /// "Title (Year) S01E02 (poster, logo)".
    fn line(v: &Value) -> Option<String> {
        if let Some(s) = v.as_str() {
            return Some(s.to_owned());
        }
        let text = |k: &str| match v.get(k)? {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        };
        let mut out = ["title", "name", "series", "path"]
            .iter()
            .find_map(|k| text(k))?;
        if let Some(y) = text("year") {
            out.push_str(&format!(" ({y})"));
        }
        let num = |k: &str| v.get(k).and_then(Value::as_u64);
        match (num("season"), num("episode")) {
            (Some(s), Some(e)) => out.push_str(&format!(" S{s:02}E{e:02}")),
            (None, Some(e)) => out.push_str(&format!(" E{e:02}")),
            (Some(s), None) => out.push_str(&format!(" Season {s}")),
            (None, None) => {}
        }
        let missing: Vec<&str> = ["missing", "images", "fields", "art"]
            .iter()
            .find_map(|k| v.get(*k)?.as_array())
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !missing.is_empty() {
            out.push_str(&format!(" ({})", missing.join(", ")));
        }
        Some(out)
    }
}

impl<'de> Deserialize<'de> for MissingImages {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut out = Self::default();
        match Value::deserialize(d)? {
            Value::Object(groups) => {
                for (kind, list) in groups {
                    let Some(dest) = out.group(&kind) else {
                        continue;
                    };
                    let list = list.as_array().cloned().unwrap_or_default();
                    dest.extend(list.iter().filter_map(Self::line));
                }
            }
            Value::Array(list) => {
                for v in &list {
                    let kind = v
                        .get("type")
                        .or_else(|| v.get("kind"))
                        .and_then(Value::as_str)
                        .unwrap_or("movie");
                    if let (Some(line), Some(dest)) = (Self::line(v), out.group(kind)) {
                        dest.push(line);
                    }
                }
            }
            _ => {}
        }
        Ok(out)
    }
}

/// One line of the server's log (`GET /api/admin/logs`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LogLine {
    pub id: u64,
    /// Unix seconds.
    pub time: i64,
    /// "info", "warning", "error"
    pub level: String,
    #[serde(alias = "text", alias = "line")]
    pub message: String,
}

/// `GET /api/admin/analytics?days=N`
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Analytics {
    pub plays: u64,
    pub hours: f64,
    pub active_users: u32,
    /// Oldest first, one per day of the range.
    #[serde(deserialize_with = "null_as_empty")]
    pub days: Vec<DayStat>,
    /// Most played first.
    #[serde(deserialize_with = "null_as_empty")]
    pub top: Vec<TitleStat>,
    #[serde(deserialize_with = "null_as_empty")]
    pub users: Vec<UserStat>,
    /// Best rated by users, best first.
    #[serde(deserialize_with = "null_as_empty")]
    pub top_rated: Vec<RatedStat>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RatedStat {
    pub title: String,
    /// "movie" or "series"
    pub kind: Option<String>,
    /// Out of 10.
    pub avg_rating: f32,
    pub rating_count: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DayStat {
    /// "2026-10-14"
    pub day: String,
    pub plays: u32,
    pub hours: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TitleStat {
    /// Optional; lets the app open the title.
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub title: String,
    /// "movie" or "series"
    pub kind: Option<String>,
    pub plays: u32,
    pub hours: f64,
    /// How many different users played it.
    pub users: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UserStat {
    pub name: String,
    pub plays: u32,
    pub hours: f64,
    pub movies: Option<u32>,
    pub episodes: Option<u32>,
    pub last_active: Option<i64>,
}

/// `GET /api/admin/analytics/users/<name>?days=N`: one user's watching.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct UserAnalytics {
    pub name: String,
    pub display_name: Option<String>,
    pub admin: bool,
    pub plays: u64,
    pub hours: f64,
    pub movies: Option<u32>,
    pub episodes: Option<u32>,
    pub finished: Option<u32>,
    pub in_progress: Option<u32>,
    pub last_active: Option<i64>,
    /// Oldest first, one per day of the range.
    #[serde(deserialize_with = "null_as_empty")]
    pub days: Vec<DayStat>,
    /// Plays started in each hour of the day, 0 to 23 (server time).
    #[serde(deserialize_with = "null_as_empty")]
    pub hours_of_day: Vec<u32>,
    /// Plays on each weekday, Monday first.
    #[serde(deserialize_with = "null_as_empty")]
    pub weekdays: Vec<u32>,
    /// Most watched first.
    #[serde(deserialize_with = "null_as_empty")]
    pub top: Vec<TitleStat>,
    #[serde(deserialize_with = "null_as_empty")]
    pub genres: Vec<GenreStat>,
    /// Newest first.
    #[serde(deserialize_with = "null_as_empty")]
    pub recent: Vec<RecentPlay>,
    #[serde(deserialize_with = "null_as_empty")]
    pub sessions: Vec<UserSession>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GenreStat {
    pub name: String,
    pub hours: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RecentPlay {
    /// "movie" or "episode"
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub title: String,
    /// The episode's series, for episodes; empty otherwise.
    #[serde(deserialize_with = "id_string")]
    pub series_id: String,
    /// "S01E02 · Pilot"
    pub episode: Option<String>,
    pub position: f64,
    pub duration: f64,
    pub completed: bool,
    pub updated: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UserSession {
    pub device: Option<String>,
    pub ip: Option<String>,
    pub created: Option<i64>,
    pub last_used: Option<i64>,
}

/// A title someone asked for, e.g. through the Discord bot
/// (`GET /api/admin/requests`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MediaRequest {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub title: String,
    pub year: Option<u32>,
    /// "movie" or "series"
    pub kind: Option<String>,
    pub imdb_id: Option<String>,
    pub poster: Option<String>,
    /// Their Discord (or Valo) name.
    pub requested_by: Option<String>,
    /// "discord", "app", …
    pub source: Option<String>,
    /// "pending", "approved", "available" or "denied"
    pub status: String,
    /// Unix seconds.
    pub created: Option<i64>,
    /// What the requester wrote, or the admin's answer.
    pub note: Option<String>,
    /// `false`: the requester couldn't be told about the last answer
    /// (their Discord DMs are closed, …).
    pub notified: Option<bool>,
}

/// Who the bot can message about new requests
/// (`GET /api/admin/requests/notify`): one entry for each Discord server
/// whose bot points at this Valo server.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RequestNotify {
    pub guilds: Vec<NotifyGuild>,
}

/// A Discord server that uses the bot, and who in it gets a DM.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NotifyGuild {
    pub id: String,
    pub name: String,
    /// Where the bot posts requests there.
    pub channel: Option<NotifyChannel>,
    /// Everyone (not bots) in that Discord server.
    pub members: Vec<DiscordMember>,
    /// Why the bot couldn't list them (Server Members Intent off, …).
    pub error: Option<String>,
    /// Discord ids of those who get a DM for each new request there.
    pub selected: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NotifyChannel {
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DiscordMember {
    pub id: String,
    /// Their nickname there, or display name.
    pub name: String,
    pub username: String,
    pub avatar: Option<String>,
}

/// A Stremio addon the admin turned on (`GET /api/addons`): catalogs,
/// metadata and/or subtitles. Never streams.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Addon {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    /// Its manifest: `https://…/manifest.json`.
    pub url: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    /// "movie", "series"; empty: whatever it says in its manifest.
    #[serde(deserialize_with = "null_as_empty")]
    pub types: Vec<String>,
    /// What it offers. Empty: subtitles (older servers).
    #[serde(deserialize_with = "null_as_empty")]
    pub resources: Vec<AddonResource>,
    /// Lists of titles, shown as rows on the home page.
    #[serde(deserialize_with = "null_as_empty")]
    pub catalogs: Vec<AddonCatalog>,
    /// Unix seconds.
    pub added: Option<i64>,
    pub added_by: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AddonResource {
    /// "catalog", "meta" or "subtitles".
    pub name: String,
    /// Empty: any.
    #[serde(deserialize_with = "null_as_empty")]
    pub types: Vec<String>,
    /// Ids it knows ("tt", "tmdb:"); None: any.
    pub id_prefixes: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AddonCatalog {
    /// "movie" or "series".
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    pub name: String,
}

/// What the server's admin set for everyone's home page (`GET /api/layout`).
#[derive(Clone, Debug, Default, Deserialize, serde::Serialize, PartialEq)]
#[serde(default)]
pub struct ServerLayout {
    /// Rows nobody sees: "recent", "genre:Drama", "catalog:<addon id>:movie:top", …
    #[serde(deserialize_with = "null_as_empty")]
    pub home_hidden: Vec<String>,
    /// The home page's rows top to bottom: "continue", "catalog:…", "genres", …
    /// Empty for the usual order.
    #[serde(deserialize_with = "null_as_empty")]
    pub home_order: Vec<String>,
}

impl ServerLayout {
    pub fn shows(&self, key: &str) -> bool {
        !self.home_hidden.iter().any(|k| k == key)
    }

    /// `keys`, the rows in their usual order, in the admin's order. A row the
    /// admin never placed, like a new addon's, goes after the row it follows.
    pub fn ordered(&self, keys: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::with_capacity(keys.len());
        for k in &self.home_order {
            if keys.contains(k) && !out.contains(k) {
                out.push(k.clone());
            }
        }
        for (i, k) in keys.iter().enumerate() {
            if out.contains(k) {
                continue;
            }
            let at = keys[..i]
                .iter()
                .rev()
                .find_map(|p| out.iter().position(|o| o == p))
                .map_or(0, |p| p + 1);
            out.insert(at, k.clone());
        }
        out
    }
}

impl Addon {
    /// It answers `resource` requests for this type and id.
    pub fn serves(&self, resource: &str, kind: &str, id: &str) -> bool {
        if self.resources.is_empty() {
            return resource == "subtitles"
                && (self.types.is_empty() || self.types.iter().any(|t| t == kind));
        }
        self.resources.iter().any(|r| {
            r.name == resource
                && (r.types.is_empty() || r.types.iter().any(|t| t == kind))
                && r.id_prefixes
                    .as_ref()
                    .is_none_or(|p| p.iter().any(|p| id.starts_with(p.as_str())))
        })
    }

    /// "Catalogs · Metadata · Subtitles"
    pub fn offers(&self) -> String {
        let has = |n: &str| self.resources.iter().any(|r| r.name == n);
        let mut out = Vec::new();
        if has("catalog") || !self.catalogs.is_empty() {
            out.push("Catalogs");
        }
        if has("meta") {
            out.push("Metadata");
        }
        if has("subtitles") || self.resources.is_empty() {
            out.push("Subtitles");
        }
        out.join(" · ")
    }
}

/// A TMDB search result, to match a title by hand.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TmdbMatch {
    #[serde(deserialize_with = "id_string")]
    pub tmdb_id: String,
    pub title: String,
    pub year: Option<u32>,
    pub poster: Option<String>,
    pub overview: Option<String>,
}

/// A subtitle file the server has for a title or episode.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Subtitle {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    /// "en", "nb", …
    pub language: String,
    /// "English (SDH)"
    pub label: Option<String>,
    /// "upload", "opensubtitles", "embedded"
    pub source: Option<String>,
    /// For a series: which episode ("S01E02").
    pub episode: Option<String>,
}

/// A subtitle the server can download (`GET …/subtitles/search`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SubtitleResult {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub name: String,
    /// The video release it was timed for ("Parasite.2019.1080p.BluRay.x264-REGRET").
    pub release: Option<String>,
    pub language: Option<String>,
    pub downloads: Option<u32>,
    pub episode: Option<String>,
    /// Made for this exact file (OpenSubtitles' movie hash matched).
    pub moviehash_match: bool,
}

/// A hand-made collection (`GET /api/admin/collections`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Collection {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    pub name: String,
    /// Its titles in the order the app shows them.
    #[serde(deserialize_with = "null_as_empty")]
    pub items: Vec<CollectionItem>,
    /// Servers without an order may list library ids by kind instead.
    #[serde(deserialize_with = "id_strings")]
    pub movies: Vec<String>,
    #[serde(deserialize_with = "id_strings")]
    pub series: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CollectionItem {
    /// "movie" or "series"
    #[serde(rename = "type")]
    pub kind: String,
    /// The library id, as the server knows it.
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    /// What to show for it, for titles the app's library doesn't have
    /// (no file yet, hidden from users).
    pub title: Option<String>,
    pub year: Option<u32>,
    pub poster: Option<String>,
}

impl CollectionItem {
    /// Our id for it ("movie:12").
    pub fn key(&self) -> String {
        let tag = if self.kind == "series" {
            "series"
        } else {
            "movie"
        };
        format!("{tag}:{}", self.id)
    }
}

impl Collection {
    /// Our item ids ("movie:12"), in order.
    pub fn members(&self) -> Vec<String> {
        if !self.items.is_empty() {
            return self.items.iter().map(CollectionItem::key).collect();
        }
        let movies = self.movies.iter().map(|id| format!("movie:{id}"));
        movies
            .chain(self.series.iter().map(|id| format!("series:{id}")))
            .collect()
    }
}

/// A device signed in as the current user (`GET /api/sessions`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DeviceSession {
    /// Not the token: an id the server gives the session.
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    /// What the app said it is at sign-in: "Valo on user-pc (Linux)".
    pub device: Option<String>,
    pub ip: Option<String>,
    /// Unix seconds.
    pub created: Option<i64>,
    pub last_used: Option<i64>,
    /// The session this request came from: this device.
    pub current: bool,
}

/// What this app calls itself at sign-in, so the user can tell their
/// devices apart: "Valo on user-pc (Linux)".
pub fn device_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty());
    let os = match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        o => o,
    };
    match host {
        Some(h) => format!("Valo on {h} ({os})"),
        None => format!("Valo ({os})"),
    }
}

/// The server has no admin API (`/api/admin/...`).
#[derive(Debug)]
pub struct NoAdminApi;

impl std::fmt::Display for NoAdminApi {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("this server doesn't have the Valo admin API (/api/admin/users)")
    }
}
impl std::error::Error for NoAdminApi {}

/// An admin request failed. The server's own message (`error` for the
/// Python server, `message` for Laravel) says why, e.g. "user exists".
fn admin_err(e: crate::net::Error) -> anyhow::Error {
    match e {
        crate::net::Error::Status(401, _) => anyhow!(Unauthorized),
        crate::net::Error::Status(403, _) => anyhow!("the server says this account isn't an admin"),
        crate::net::Error::Status(code, r) => {
            let text = r.status_text().to_owned();
            let msg = r.into_json::<Value>().ok().and_then(|v| {
                let m = v.get("error").or_else(|| v.get("message"))?;
                m.as_str().map(str::to_owned)
            });
            match msg {
                Some(m) => anyhow!("{m}"),
                None if matches!(code, 404 | 405 | 501) => anyhow!(NoAdminApi),
                None => anyhow!("server answered {code} {text}"),
            }
        }
        crate::net::Error::Transport(t) => anyhow!("can't reach the server: {t}"),
    }
}

/// Like [`admin_err`], but a `404`/`405`/`501` always means the server
/// doesn't have this part of the admin API (even with a message).
fn admin_missing(e: crate::net::Error) -> anyhow::Error {
    match e {
        crate::net::Error::Status(404 | 405 | 501, _) => anyhow!(NoAdminApi),
        e => admin_err(e),
    }
}

/// "wrong PIN" -> "Wrong PIN".
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Percent-encode one URL path segment (a user name).
pub fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Where the Valo API is documented, for server admins.
pub const API_DOCS: &str = "https://github.com/Okaza03/Valo/blob/main/docs/api/README.md";
/// Signed-in devices, in the sign-in docs.
pub const SESSIONS_DOCS: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/auth.md#get-apisessions-optional";
/// The admin API part of those docs.
pub const ADMIN_API_DOCS: &str = "https://github.com/Okaza03/Valo/blob/main/docs/api/admin.md";
/// Each Admin page section's setup guide.
pub const ADMIN_DOCS_DASHBOARD: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-dashboard.md";
pub const ADMIN_DOCS_ANALYTICS: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-analytics.md";
pub const ADMIN_DOCS_REQUESTS: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-requests.md";
pub const ADMIN_DOCS_LIBRARY: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-library.md";
pub const ADMIN_DOCS_IMAGES: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-images.md";
pub const ADMIN_DOCS_UPLOAD: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-upload.md";
pub const ADMIN_DOCS_COLLECTIONS: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-collections.md";
pub const ADMIN_DOCS_ADDONS: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-addons.md";
/// Where to ask for an addon to go on the list.
pub const ADDON_REQUEST_URL: &str =
    "https://github.com/Okaza03/Valo/issues/new?template=addon_request.yml";
pub const ADMIN_DOCS_LAYOUT: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-layout.md";
pub const ADMIN_DOCS_MOVING: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-moving.md";
pub const ADMIN_DOCS_SKIP: &str =
    "https://github.com/Okaza03/Valo/blob/main/docs/api/admin-skip-markers.md";

/// Our ids ("movie:12", "series:7") of the titles `GET /api/admin/moving`
/// marks as being moved. It may list just those (`{"movies": [12], "series":
/// [7]}`), or every title with a flag (`{"movies": [{"id": 12, "moving":
/// true}, …]}`, `moving` or `unavailable`), or one list with a `type` each.
fn moving_ids(v: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut add = |tag: &str, e: &Value| {
        let (id, on) = match e {
            Value::Object(o) => {
                let on = ["moving", "unavailable"]
                    .iter()
                    .any(|k| o.get(*k).and_then(Value::as_bool) == Some(true));
                (o.get("id").cloned().unwrap_or(Value::Null), on)
            }
            v => (v.clone(), true),
        };
        let id = match id {
            Value::String(s) => s,
            Value::Number(n) => n.to_string(),
            _ => return,
        };
        if on {
            out.insert(format!("{tag}:{id}"));
        }
    };
    let tag = |k: &str| match k.to_lowercase().as_str() {
        "movies" | "movie" => Some("movie"),
        "series" | "show" | "shows" => Some("series"),
        _ => None,
    };
    match v {
        Value::Object(groups) => {
            for (k, list) in groups {
                if let (Some(t), Some(list)) = (tag(k), list.as_array()) {
                    list.iter().for_each(|e| add(t, e));
                }
            }
        }
        Value::Array(list) => {
            for e in list {
                let kind = e
                    .get("type")
                    .or_else(|| e.get("kind"))
                    .and_then(Value::as_str);
                if let Some(t) = kind.and_then(tag) {
                    add(t, e);
                }
            }
        }
        _ => {}
    }
    out
}

/// The server is reachable but lacks a part of the Valo API, so only
/// its admin can fix it. The UI offers a message the user can send them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// No `/api/info` and no usable file listing.
    Api,
    /// `/api/info` says sign-in is required but `/api/login` isn't there.
    Login,
    /// `/api/info` exists but `/api/library` doesn't.
    Library,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Missing::Api => {
                "This server doesn't support Valo: it has no Valo API \
                 (/api/info) and doesn't share its files as a folder listing either."
            }
            Missing::Login => {
                "This server says you have to sign in, but it has no sign-in API \
                 (/api/login), so Valo can't sign you in."
            }
            Missing::Library => {
                "This server has a Valo API but no library endpoint \
                 (/api/library), so there's nothing to show."
            }
        })
    }
}
impl std::error::Error for Missing {}

impl Missing {
    /// What the user can do about it.
    pub fn hint(self) -> &'static str {
        match self {
            Missing::Api | Missing::Library => {
                "Only the server's admin can add it. Send them the message below; \
                 it explains exactly what to set up."
            }
            Missing::Login => {
                "Only the server's admin can fix this: they can add the sign-in API, \
                 or turn sign-in off. Send them the message below."
            }
        }
    }

    /// A ready-to-send request for the server's admin.
    pub fn admin_note(self, base: &str) -> String {
        let (problem, wanted) = match self {
            Missing::Api => (
                "it doesn't have the Valo API",
                "  GET  /api/info     -> {\"name\": \"My server\", \"auth\": false, \"version\": 1}\n\
                 \x20 GET  /api/library  -> the list of movies and series, with stream URLs\n\
                 \x20 POST /api/login    -> only needed if you set \"auth\": true\n\n\
                 If you'd rather not write code, either of these works too:\n\
                 \x20 - run the ready-made server: python3 valo_server.py /path/to/videos\n\
                 \x20 - share the video folder as a plain directory listing\n\
                 \x20   (nginx \"autoindex on;\", Caddy \"file_server browse\", or Apache)",
            ),
            Missing::Login => (
                "it asks me to sign in but has no sign-in endpoint",
                "  POST /api/login  with {\"username\": \"...\", \"password\": \"...\"}\n\
                 \x20   -> {\"token\": \"...\", \"name\": \"...\"}, or 401 for a wrong password\n\
                 \x20 After that every request carries \"Authorization: Bearer <token>\".\n\n\
                 Or, if the library doesn't need to be private, return \"auth\": false from /api/info.",
            ),
            Missing::Library => (
                "it has /api/info but no /api/library",
                "  GET  /api/library  -> {\"movies\": [...], \"series\": [...]}\n\
                 \x20   (each movie needs a title and a stream URL that supports Range requests)",
            ),
        };
        format!(
            "Hi! I'd like to watch the videos on your server ({base}) with the Valo app, \
             but {problem}.\n\n\
             Could you add this?\n\n\
             {wanted}\n\n\
             The full spec, with examples (including a Laravel snippet), is here:\n\
             {API_DOCS}\n\n\
             Thanks!"
        )
    }
}

#[derive(Clone)]
pub struct Client {
    pub base: String,
    pub info: ServerInfo,
    pub token: Option<String>,
    /// Signed in as an admin: show the Admin buttons. Only hides them;
    /// the server's /admin page must check permissions itself.
    pub admin: bool,
    agent: crate::net::Agent,
}

fn agent() -> crate::net::Agent {
    crate::net::Builder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(30))
        .user_agent(concat!("Valo/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// "192.168.1.5:8080/" -> "http://192.168.1.5:8080"
pub fn normalize(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.contains("://") {
        s.to_owned()
    } else {
        format!("http://{s}")
    }
}

fn origin(url: &str) -> &str {
    let start = url.find("://").map_or(0, |i| i + 3);
    url[start..].find('/').map_or(url, |i| &url[..start + i])
}

/// Resolve a possibly-relative URL against the server base.
pub fn join(base: &str, rel: &str) -> String {
    if rel.contains("://") {
        rel.to_owned()
    } else if let Some(r) = rel.strip_prefix('/') {
        format!("{}/{r}", origin(base))
    } else {
        format!("{}/{rel}", base.trim_end_matches('/'))
    }
}

fn status_err(e: crate::net::Error, what: &str) -> anyhow::Error {
    match e {
        crate::net::Error::Status(401 | 403, _) => anyhow!(Unauthorized),
        crate::net::Error::Status(code, r) => {
            anyhow!("{what}: server answered {code} {}", r.status_text())
        }
        crate::net::Error::Transport(t) => anyhow!("{what}: {t}"),
    }
}

impl Client {
    /// Find out what kind of server lives at `address`.
    pub fn connect(address: &str) -> Result<Self> {
        let base = normalize(address);
        if base.len() <= "http://".len() {
            bail!("enter the server's address, e.g. 192.168.1.20:8080");
        }
        let agent = agent();
        let api = agent
            .get(&format!("{base}/api/info"))
            .set("Accept", "application/json")
            .call()
            .ok()
            .and_then(|r| r.into_json::<InfoJson>().ok());
        let host = base.split("://").nth(1).unwrap_or(&base).to_owned();
        let info = match api {
            Some(i) => ServerInfo {
                name: i.name.unwrap_or(host),
                auth: i.auth,
                mode: Mode::Api,
            },
            None => {
                // not an API server: is it at least a file listing?
                match agent.get(&format!("{base}/")).call() {
                    Ok(_) => {}
                    // it answered, so it's up, but there's nothing for us here
                    Err(crate::net::Error::Status(..)) => bail!(Missing::Api),
                    Err(e) => return Err(status_err(e, "can't reach the server")),
                }
                ServerInfo {
                    name: host,
                    auth: false,
                    mode: Mode::Directory,
                }
            }
        };
        Ok(Self {
            base,
            info,
            token: None,
            admin: false,
            agent,
        })
    }

    fn new(base: String, info: ServerInfo) -> Self {
        Self {
            base,
            info,
            token: None,
            admin: false,
            agent: agent(),
        }
    }

    pub fn auth_header(&self) -> Option<String> {
        self.token.as_ref().map(|t| format!("Bearer {t}"))
    }

    fn get(&self, url: &str) -> crate::net::Request {
        let r = self.agent.get(url);
        match self.auth_header() {
            Some(h) => r.set("Authorization", &h),
            None => r,
        }
    }

    pub fn login(&self, username: &str, password: &str) -> Result<Session> {
        let r = self
            .agent
            .post(&format!("{}/api/login", self.base))
            .set("Accept", "application/json")
            .send_json(serde_json::json!({
                "username": username, "password": password, "device": device_name(),
            }));
        match r {
            // e.g. a web app answering every path with its HTML page
            Ok(r) => r.into_json().map_err(|_| anyhow!(Missing::Login)),
            Err(crate::net::Error::Status(400 | 401 | 403 | 422, _)) => {
                bail!("Wrong username or password")
            }
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => bail!(Missing::Login),
            Err(e) => Err(status_err(e, "sign-in failed")),
        }
    }

    /// Best-effort; the session is forgotten locally either way.
    pub fn logout(&self) {
        if self.info.mode == Mode::Api && self.token.is_some() {
            let url = format!("{}/api/logout", self.base);
            let mut r = self
                .agent
                .post(&url)
                .set("Accept", "application/json")
                .timeout(Duration::from_secs(3));
            if let Some(h) = self.auth_header() {
                r = r.set("Authorization", &h);
            }
            let _ = r.call();
        }
    }

    pub fn library(&self) -> Result<Library> {
        let mut lib = self.raw_library()?;
        lib.finish(&self.base);
        Ok(lib)
    }

    /// The library as the server sent it, before unplayable entries are dropped.
    fn raw_library(&self) -> Result<Library> {
        Ok(match self.info.mode {
            Mode::Api => match self
                .get(&format!("{}/api/library", self.base))
                .set("Accept", "application/json")
                .call()
            {
                Err(crate::net::Error::Status(404 | 405 | 501, _)) => bail!(Missing::Library),
                r => r.map_err(|e| status_err(e, "can't load the library"))?,
            }
            .into_json::<Library>()
            .context("the server sent a library this app doesn't understand")?,
            Mode::Directory => self.crawl()?,
        })
    }

    /// Everyone's watch state for the signed-in user (`GET /api/progress`).
    /// `Ok(None)`: this server doesn't keep progress.
    pub fn progress(&self) -> Result<Option<Vec<Watched>>> {
        if self.info.mode != Mode::Api {
            return Ok(None);
        }
        match self
            .get(&format!("{}/api/progress", self.base))
            .set("Accept", "application/json")
            .call()
        {
            Ok(r) => Ok(Some(
                r.into_json()
                    .context("the server sent progress this app doesn't understand")?,
            )),
            // 401 also covers servers without sign-in, which have no user to keep it for
            Err(crate::net::Error::Status(401 | 404 | 405 | 501, _)) => Ok(None),
            Err(e) => Err(status_err(e, "can't load watch progress")),
        }
    }

    /// Everyone else who played a movie or a series' episodes, latest first
    /// (`GET /api/watchers/<movie|series>/<id>`, by the server's id). Empty
    /// when the server doesn't say.
    pub fn watchers(&self, kind: Kind, id: &str) -> Result<Vec<Watcher>> {
        if self.info.mode != Mode::Api {
            return Ok(Vec::new());
        }
        let kind = if kind == Kind::Movie {
            "movie"
        } else {
            "series"
        };
        let url = format!("{}/api/watchers/{kind}/{}", self.base, encode_segment(id));
        match self.get(&url).set("Accept", "application/json").call() {
            Ok(r) => Ok(r.into_json().unwrap_or_default()),
            Err(crate::net::Error::Status(401 | 403 | 404 | 405 | 501, _)) => Ok(Vec::new()),
            Err(e) => Err(status_err(e, "can't load who watched this")),
        }
    }

    /// What other users played lately, latest first (`GET /api/watchers`).
    /// `Ok(None)`: the server doesn't say.
    pub fn viewed(&self) -> Result<Option<Vec<Viewed>>> {
        if self.info.mode != Mode::Api {
            return Ok(None);
        }
        let url = format!("{}/api/watchers", self.base);
        match self.get(&url).set("Accept", "application/json").call() {
            Ok(r) => Ok(r.into_json().ok()),
            Err(crate::net::Error::Status(401 | 403 | 404 | 405 | 501, _)) => Ok(None),
            Err(e) => Err(status_err(e, "can't load what others watched")),
        }
    }

    /// Save one entry (`POST /api/progress`). The server answers with what it
    /// stored, or `Ok(None)` when it doesn't know the item or rejects it.
    pub fn save_progress(&self, w: &Watched) -> Result<Option<Watched>> {
        let mut r = self
            .agent
            .post(&format!("{}/api/progress", self.base))
            .set("Accept", "application/json");
        if let Some(h) = self.auth_header() {
            r = r.set("Authorization", &h);
        }
        let body = serde_json::json!({
            "type": w.kind, "id": w.id, "position": w.position, "duration": w.duration,
        });
        match r.send_json(body) {
            Ok(r) => Ok(r.into_json().ok()),
            Err(crate::net::Error::Status(404 | 422, _)) => Ok(None),
            Err(e) => Err(status_err(e, "can't save watch progress")),
        }
    }

    /// The user's My list changes (`GET /api/mylist`) or what they took off
    /// Continue watching (`GET /api/hidden`); `path` is "mylist" or "hidden".
    /// `None`: the server doesn't keep them.
    pub fn lists(&self, path: &str) -> Result<Option<Vec<Listed>>> {
        if self.info.mode != Mode::Api {
            return Ok(None);
        }
        match self
            .get(&format!("{}/api/{path}", self.base))
            .set("Accept", "application/json")
            .call()
        {
            Ok(r) => Ok(Some(
                r.into_json()
                    .context("the server sent a list this app doesn't understand")?,
            )),
            Err(crate::net::Error::Status(401 | 404 | 405 | 501, _)) => Ok(None),
            Err(e) => Err(status_err(e, "can't load your lists")),
        }
    }

    /// Save one change (`POST /api/mylist` or `/api/hidden`). The server
    /// answers with what it stored, or `Ok(None)` when it turns it down.
    pub fn save_listed(&self, path: &str, body: &Value) -> Result<Option<Listed>> {
        let mut r = self
            .agent
            .post(&format!("{}/api/{path}", self.base))
            .set("Accept", "application/json");
        if let Some(h) = self.auth_header() {
            r = r.set("Authorization", &h);
        }
        match r.send_json(body) {
            Ok(r) => Ok(r.into_json().ok()),
            Err(crate::net::Error::Status(404 | 405 | 422 | 501, _)) => Ok(None),
            Err(e) => Err(status_err(e, "can't save your lists")),
        }
    }

    /// Who the saved token belongs to (`GET /api/me`), so a remembered
    /// session picks up admin rights given or taken since it signed in.
    /// `None`: no session, or the server doesn't have the endpoint.
    pub fn me(&self) -> Option<Me> {
        if self.info.mode != Mode::Api || self.token.is_none() {
            return None;
        }
        self.get(&format!("{}/api/me", self.base))
            .set("Accept", "application/json")
            .call()
            .ok()?
            .into_json()
            .ok()
    }

    /// Change the signed-in user's own password (`POST /api/password`).
    /// This session stays signed in.
    pub fn change_password(&self, current: &str, new: &str) -> Result<()> {
        let url = format!("{}/api/password", self.base);
        let mut r = self.agent.post(&url).set("Accept", "application/json");
        if let Some(h) = self.auth_header() {
            r = r.set("Authorization", &h);
        }
        match r.send_json(serde_json::json!({ "current_password": current, "password": new })) {
            Ok(_) => Ok(()),
            Err(crate::net::Error::Status(401, _)) => Err(anyhow!(Unauthorized)),
            Err(crate::net::Error::Status(403, _)) => bail!("Your current password isn't right"),
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => {
                bail!("This server can't change passwords from the app")
            }
            Err(crate::net::Error::Status(code, r)) => {
                let msg = r
                    .into_json::<Value>()
                    .ok()
                    .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned));
                bail!(msg.unwrap_or_else(|| format!("The server answered {code}")))
            }
            Err(e) => Err(status_err(e, "can't change the password")),
        }
    }

    /// Where the signed-in user is signed in (`GET /api/sessions`).
    /// `Ok(None)`: the server doesn't list sessions.
    pub fn sessions(&self) -> Result<Option<Vec<DeviceSession>>> {
        match self
            .get(&format!("{}/api/sessions", self.base))
            .set("Accept", "application/json")
            .call()
        {
            Ok(r) => Ok(r.into_json().ok()),
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => Ok(None),
            Err(e) => Err(admin_err(e)),
        }
    }

    /// Sign one of the user's devices out (`DELETE /api/sessions/<id>`).
    pub fn end_session(&self, id: &str) -> Result<()> {
        let mut r = self
            .agent
            .delete(&format!(
                "{}/api/sessions/{}",
                self.base,
                encode_segment(id)
            ))
            .set("Accept", "application/json");
        if let Some(h) = self.auth_header() {
            r = r.set("Authorization", &h);
        }
        r.call().map_err(admin_err)?;
        Ok(())
    }

    // ------------------------------------------------------------ profiles

    fn profiles_req(&self, method: &str, path: &str) -> crate::net::Request {
        let r = self
            .agent
            .request(method, &format!("{}/api/profiles{path}", self.base))
            .set("Accept", "application/json");
        match self.auth_header() {
            Some(h) => r.set("Authorization", &h),
            None => r,
        }
    }

    /// The account's profiles (`GET /api/profiles`); `None` when the server
    /// has none, and everyone watches as the account.
    pub fn profiles(&self) -> Result<Option<Profiles>> {
        if self.info.mode != Mode::Api || self.token.is_none() {
            return Ok(None);
        }
        match self.profiles_req("GET", "").call() {
            Ok(r) => Ok(r.into_json().ok()),
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => Ok(None),
            Err(e) => Err(admin_err(e)),
        }
    }

    /// Watch as profile `id` from now on (`POST /api/profiles/<id>/select`).
    /// A locked one needs `pin`: without it, or with a wrong one, the error
    /// is a [`PinNeeded`].
    pub fn select_profile(&self, id: &str, pin: Option<&str>) -> Result<Me> {
        let body = match pin {
            Some(p) => serde_json::json!({ "pin": p }),
            None => serde_json::json!({}),
        };
        match self
            .profiles_req("POST", &format!("/{}/select", encode_segment(id)))
            .send_json(body)
        {
            Ok(r) => Ok(r.into_json()?),
            Err(crate::net::Error::Status(403, r)) => {
                let v = r.into_json::<Value>().unwrap_or_default();
                let msg = v
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("Wrong PIN");
                if v.get("pin_required").and_then(Value::as_bool) == Some(true) {
                    bail!(PinNeeded(capitalize(msg)))
                }
                bail!(capitalize(msg))
            }
            Err(e) => Err(admin_err(e)),
        }
    }

    /// Add a profile (`POST /api/profiles`): `max_age` makes it a kids
    /// profile, `pin` (4 digits) locks it.
    pub fn add_profile(
        &self,
        name: &str,
        max_age: Option<u32>,
        pin: Option<&str>,
    ) -> Result<Profile> {
        let mut body = serde_json::json!({ "name": name.trim() });
        if let Some(a) = max_age {
            body["max_age"] = a.into();
        }
        if let Some(p) = pin.filter(|p| !p.is_empty()) {
            body["pin"] = p.into();
        }
        let r = self
            .profiles_req("POST", "")
            .send_json(body)
            .map_err(admin_err)?;
        Ok(r.into_json()?)
    }

    /// Change a profile (`PATCH /api/profiles/<id>`) with any of `name`,
    /// `max_age` (null: no limit) and `pin` (null: no PIN).
    pub fn update_profile(&self, id: &str, body: Value) -> Result<Profile> {
        let r = self
            .profiles_req("PATCH", &format!("/{}", encode_segment(id)))
            .send_json(body)
            .map_err(admin_err)?;
        Ok(r.into_json()?)
    }

    /// Delete a profile with its progress and My list (`DELETE /api/profiles/<id>`).
    pub fn delete_profile(&self, id: &str) -> Result<()> {
        self.profiles_req("DELETE", &format!("/{}", encode_segment(id)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    // ------------------------------------------------------------ admin API

    /// The server has its own admin web page at `/admin` (any answer but
    /// "not here": a login page or a redirect to one counts).
    pub fn has_admin_page(&self) -> bool {
        let url = format!("{}/admin", self.base);
        !matches!(
            self.agent.get(&url).call(),
            Err(crate::net::Error::Status(404 | 405 | 501, _) | crate::net::Error::Transport(_))
        )
    }

    fn admin(&self, method: &str, path: &str) -> crate::net::Request {
        let r = self
            .agent
            .request(method, &format!("{}/api/admin/{path}", self.base))
            .set("Accept", "application/json");
        match self.auth_header() {
            Some(h) => r.set("Authorization", &h),
            None => r,
        }
    }

    /// Everyone who can sign in (`GET /api/admin/users`).
    pub fn admin_users(&self) -> Result<Vec<AdminUser>> {
        match self.admin("GET", "users").call() {
            Ok(r) => r.into_json().map_err(|_| anyhow!(NoAdminApi)), // e.g. a web app's HTML page
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => bail!(NoAdminApi),
            Err(e) => Err(admin_err(e)),
        }
    }

    pub fn admin_add_user(
        &self,
        name: &str,
        password: &str,
        admin: bool,
        display_name: Option<&str>,
        max_age: Option<u32>,
    ) -> Result<()> {
        let mut body =
            serde_json::json!({ "username": name, "password": password, "admin": admin });
        if let Some(d) = display_name.map(str::trim).filter(|d| !d.is_empty()) {
            body["display_name"] = d.into();
        }
        if let Some(age) = max_age {
            body["max_age"] = age.into();
        }
        self.admin("POST", "users")
            .send_json(body)
            .map_err(admin_err)?;
        Ok(())
    }

    /// Change a user's password and/or admin rights (`PATCH /api/admin/users/<name>`).
    pub fn admin_update_user(
        &self,
        name: &str,
        password: Option<&str>,
        admin: Option<bool>,
    ) -> Result<()> {
        let mut body = serde_json::Map::new();
        if let Some(p) = password {
            body.insert("password".into(), p.into());
        }
        if let Some(a) = admin {
            body.insert("admin".into(), a.into());
        }
        self.admin("PATCH", &format!("users/{}", encode_segment(name)))
            .send_json(body)
            .map_err(admin_err)?;
        Ok(())
    }

    /// Make a user a kids account who only sees titles rated for `age`, or
    /// (`None`) a normal account again (`PATCH /api/admin/users/<name>` with `max_age`).
    pub fn admin_set_max_age(&self, name: &str, age: Option<u32>) -> Result<()> {
        self.admin("PATCH", &format!("users/{}", encode_segment(name)))
            .send_json(serde_json::json!({ "max_age": age }))
            .map_err(admin_err)?;
        Ok(())
    }

    pub fn admin_delete_user(&self, name: &str) -> Result<()> {
        self.admin("DELETE", &format!("users/{}", encode_segment(name)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    /// Ask a user to pick a new password, or stop asking
    /// (`PATCH /api/admin/users/<name>` with `must_change_password`).
    pub fn admin_require_password_change(&self, name: &str, on: bool) -> Result<()> {
        self.admin("PATCH", &format!("users/{}", encode_segment(name)))
            .send_json(serde_json::json!({ "must_change_password": on }))
            .map_err(admin_err)?;
        Ok(())
    }

    /// End all of a user's sessions (`POST /api/admin/users/<name>/logout`).
    pub fn admin_logout_user(&self, name: &str) -> Result<()> {
        self.admin("POST", &format!("users/{}/logout", encode_segment(name)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    /// Re-read the media folders now (`POST /api/admin/rescan`).
    pub fn admin_rescan(&self) -> Result<Rescan> {
        let r = self.admin("POST", "rescan").call().map_err(admin_err)?;
        Ok(r.into_json().unwrap_or_default())
    }

    /// GET an optional admin endpoint; `NoAdminApi` when the server doesn't have it.
    fn admin_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let r = self.admin("GET", path).call().map_err(admin_missing)?;
        r.into_json().map_err(|_| anyhow!(NoAdminApi))
    }

    pub fn admin_status(&self) -> Result<AdminStatus> {
        self.admin_json("status")
    }

    /// `what`: "folders" (dry run), "movies" or "series".
    pub fn admin_sync(&self, what: &str) -> Result<SyncReport> {
        let r = self
            .admin("POST", &format!("sync/{what}"))
            .timeout(Duration::from_secs(600))
            .call()
            .map_err(admin_missing)?;
        let accepted = r.status() == 202;
        let rep: SyncReport = r.into_json().unwrap_or_default();
        Ok(rep.tidy(accepted))
    }

    /// Log lines after `after` (0: the latest ones).
    pub fn admin_logs(&self, after: u64) -> Result<Vec<LogLine>> {
        self.admin_json(&format!("logs?after={after}"))
    }

    /// Our ids of the titles marked as being moved (`GET /api/admin/moving`).
    pub fn admin_moving(&self) -> Result<HashSet<String>> {
        let v: Value = self.admin_json("moving")?;
        Ok(moving_ids(&v))
    }

    /// Mark a movie or series as being moved, so nobody can play it, or
    /// make it playable again (`PUT /api/admin/moving`).
    pub fn admin_set_moving(&self, item: &Item, moving: bool) -> Result<()> {
        let id = item.server_id();
        let id = id
            .parse::<u64>()
            .map_or_else(|_| Value::from(id), Value::from);
        let kind = if item.kind == Kind::Movie {
            "movie"
        } else {
            "series"
        };
        self.admin("PUT", "moving")
            .send_json(serde_json::json!({ "type": kind, "id": id, "moving": moving }))
            .map_err(admin_missing)?;
        Ok(())
    }

    /// Empty the server's log for every admin (`DELETE /api/admin/logs`);
    /// `NoAdminApi` when the server can't.
    pub fn admin_clear_logs(&self) -> Result<()> {
        self.admin("DELETE", "logs").call().map_err(admin_missing)?;
        Ok(())
    }

    pub fn admin_analytics(&self, days: u32) -> Result<Analytics> {
        self.admin_json(&format!("analytics?days={days}"))
    }

    pub fn admin_user_analytics(&self, name: &str, days: u32) -> Result<UserAnalytics> {
        self.admin_json(&format!(
            "analytics/users/{}?days={days}",
            encode_segment(name)
        ))
    }

    pub fn admin_requests(&self) -> Result<Vec<MediaRequest>> {
        self.admin_json("requests")
    }

    /// Answer a request: a new `status`, with a note for the requester.
    pub fn admin_update_request(&self, id: &str, status: &str, note: Option<&str>) -> Result<()> {
        let mut body = serde_json::json!({ "status": status });
        if let Some(n) = note.filter(|n| !n.trim().is_empty()) {
            body["note"] = n.trim().into();
        }
        self.admin("PATCH", &format!("requests/{}", encode_segment(id)))
            .send_json(body)
            .map_err(admin_err)?;
        Ok(())
    }

    pub fn admin_delete_request(&self, id: &str) -> Result<()> {
        self.admin("DELETE", &format!("requests/{}", encode_segment(id)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    /// Who in each of the bot's Discord servers gets a DM about new requests.
    pub fn admin_request_notify(&self) -> Result<RequestNotify> {
        self.admin_json("requests/notify")
    }

    /// Choose who in a Discord server gets a DM about new requests (Discord ids).
    pub fn admin_set_request_notify(&self, guild: &str, users: &[String]) -> Result<()> {
        self.admin("PUT", "requests/notify")
            .send_json(serde_json::json!({ "guild": guild, "users": users }))
            .map_err(admin_missing)?;
        Ok(())
    }

    /// Any admin request with an optional JSON body; the answer as JSON
    /// (`null` for an empty one). `404`/`405`/`501`: not on this server.
    pub fn admin_call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let r = self.admin(method, path).timeout(Duration::from_secs(120));
        let r = match body {
            Some(b) => r.send_json(b),
            None => r.call(),
        }
        .map_err(admin_missing)?;
        Ok(r.into_json().unwrap_or(Value::Null))
    }

    /// GET an admin endpoint as `T`.
    pub fn admin_get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.admin_json(path)
    }

    /// PUT a file (subtitle, image) as the request body.
    pub fn admin_upload(&self, path: &str, data: &[u8], mime: &str) -> Result<()> {
        self.admin("PUT", path)
            .set("Content-Type", mime)
            .timeout(Duration::from_secs(120))
            .send_bytes(data)
            .map_err(admin_missing)?;
        Ok(())
    }

    /// "movies/<id>" or "series/<id>" for an item of the library.
    pub fn item_path(item: &Item) -> String {
        let kind = match item.kind {
            Kind::Movie => "movies",
            Kind::Series => "series",
        };
        format!("{kind}/{}", encode_segment(item.server_id()))
    }

    /// Every movie or series the server has, as its admin sees them
    /// (`GET /api/admin/movies`, `/api/admin/series`): titles without a
    /// file included.
    pub fn admin_items(&self, kind: Kind) -> Result<Vec<Item>> {
        let path = if kind == Kind::Movie {
            "movies"
        } else {
            "series"
        };
        let mut items: Vec<Item> = self.admin_json(path)?;
        for it in &mut items {
            it.finish(&self.base, kind);
        }
        items.sort_by_cached_key(title_key);
        Ok(items)
    }

    /// One title with every field the server keeps (`GET /api/admin/<kind>/<id>`).
    pub fn admin_item(&self, item: &Item) -> Result<Item> {
        let mut it: Item = self.admin_json(&Self::item_path(item))?;
        it.finish(&self.base, item.kind);
        it.id = item.id.clone(); // keep ours, whatever shape the answer had
        Ok(it)
    }

    /// What Upgrade images is doing or did, and the library's images by
    /// resolution. `fresh`: count the images again, not from the server's cache.
    pub fn admin_images_report(&self, fresh: bool) -> Result<ImagesReport> {
        self.admin_json(if fresh { "images?fresh=1" } else { "images" })
    }

    /// The folders files can be uploaded into; with `root`, also what's in
    /// its folder `path` ("" for the root itself).
    pub fn admin_upload_folders(&self, root: Option<&str>, path: &str) -> Result<UploadFolders> {
        match root {
            None => self.admin_json("upload/folders"),
            Some(r) => {
                // a folder that's gone is a 404 too: say so, not "not set up"
                let r = self
                    .admin(
                        "GET",
                        &format!(
                            "upload/folders?root={}&path={}",
                            encode_segment(r),
                            encode_segment(path)
                        ),
                    )
                    .call()
                    .map_err(admin_err)?;
                r.into_json().map_err(|_| anyhow!(NoAdminApi))
            }
        }
    }

    /// Make the folder `name` in `path` of `root`; its path.
    pub fn admin_make_folder(&self, root: &str, path: &str, name: &str) -> Result<String> {
        let r = self
            .admin("POST", "upload/folders")
            .send_json(serde_json::json!({ "root": root, "path": path, "name": name }))
            .map_err(admin_err)?;
        let v: Value = r.into_json().unwrap_or(Value::Null);
        Ok(v["path"].as_str().unwrap_or(name).to_owned())
    }

    /// Make the folder `name` in `path` of `root`, unless it's there already.
    pub fn admin_ensure_folder(&self, root: &str, path: &str, name: &str) -> Result<()> {
        match self
            .admin("POST", "upload/folders")
            .send_json(serde_json::json!({ "root": root, "path": path, "name": name }))
        {
            Ok(_) | Err(crate::net::Error::Status(409, _)) => Ok(()),
            Err(e) => Err(admin_err(e)),
        }
    }

    /// Rename the file or folder `path` of `root`; its new path, and what the
    /// server has to say about it, if anything.
    pub fn admin_rename_file(
        &self,
        root: &str,
        path: &str,
        name: &str,
    ) -> Result<(String, Option<String>)> {
        let r = self
            .admin("PATCH", "upload/item")
            .timeout(Duration::from_secs(120))
            .send_json(serde_json::json!({ "root": root, "path": path, "name": name }))
            .map_err(admin_err)?;
        let v: Value = r.into_json().unwrap_or(Value::Null);
        let path = match v["path"].as_str() {
            Some(p) => p.to_owned(),
            None => match path.rsplit_once('/') {
                Some((dir, _)) => format!("{dir}/{name}"),
                None => name.to_owned(),
            },
        };
        Ok((path, v["note"].as_str().map(str::to_owned)))
    }

    /// Delete the file or folder `path` of `root` for good, a folder with
    /// everything in it.
    pub fn admin_delete_file(&self, root: &str, path: &str) -> Result<()> {
        self.admin(
            "DELETE",
            &format!(
                "upload/item?root={}&path={}",
                encode_segment(root),
                encode_segment(path)
            ),
        )
        .timeout(Duration::from_secs(120))
        .call()
        .map_err(admin_err)?;
        Ok(())
    }

    /// The uploads the server hasn't finished.
    pub fn admin_uploads(&self) -> Result<Vec<UploadInfo>> {
        self.admin_json("uploads")
    }

    /// Start uploading `filename` (`size` bytes) into `path` of `root`. When
    /// the same file was on its way there already, that upload, to carry on.
    pub fn admin_start_upload(
        &self,
        root: &str,
        path: &str,
        filename: &str,
        size: u64,
    ) -> Result<UploadInfo> {
        let r = self
            .admin("POST", "uploads")
            .send_json(serde_json::json!({
                "root": root, "path": path, "filename": filename, "size": size,
            }))
            .map_err(admin_missing)?;
        Ok(r.into_json()?)
    }

    /// Send the bytes that start at `offset`.
    pub fn admin_upload_chunk(&self, id: &str, offset: u64, data: &[u8]) -> Result<Chunk> {
        let r = self
            .admin(
                "PUT",
                &format!("uploads/{}?offset={offset}", encode_segment(id)),
            )
            .set("Content-Type", "application/octet-stream")
            .timeout(Duration::from_secs(600))
            .send_bytes(data);
        match r {
            Ok(r) => {
                let v: Value = r.into_json().unwrap_or(Value::Null);
                Ok(Chunk::Taken(
                    v["offset"].as_u64().unwrap_or(offset + data.len() as u64),
                ))
            }
            Err(crate::net::Error::Status(409, r)) => {
                let v: Value = r.into_json().unwrap_or(Value::Null);
                match v["offset"].as_u64() {
                    Some(o) => Ok(Chunk::Moved(o)),
                    None => bail!("the server refused the chunk"),
                }
            }
            Err(crate::net::Error::Status(413, _)) => bail!(
                "the server refused a {} chunk as too large: raise nginx's client_max_body_size, \
                 or lower MEDIA_UPLOAD_CHUNK_MB",
                crate::ui::browse::details::bytes(data.len() as u64)
            ),
            Err(e) => Err(admin_err(e)),
        }
    }

    /// Move the whole file into its folder; its path on the server.
    pub fn admin_finish_upload(&self, id: &str) -> Result<String> {
        let r = self
            .admin("POST", &format!("uploads/{}/finish", encode_segment(id)))
            .timeout(Duration::from_secs(120))
            .call()
            .map_err(admin_err)?;
        let v: Value = r.into_json().unwrap_or(Value::Null);
        Ok(v["path"].as_str().unwrap_or_default().to_owned())
    }

    /// Stop an upload and delete what arrived.
    pub fn admin_cancel_upload(&self, id: &str) -> Result<()> {
        self.admin("DELETE", &format!("uploads/{}", encode_segment(id)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    /// Every TMDB image for one of the item's artwork slots ("poster",
    /// "backdrop", "thumb", "logo"), largest first.
    pub fn admin_images(&self, item: &Item, which: &str) -> Result<Vec<TmdbImage>> {
        self.admin_json(&format!("{}/images?type={which}", Self::item_path(item)))
    }

    /// Change an item's details. `fields` uses the library's names;
    /// `null` clears one.
    pub fn admin_update_item(&self, item: &Item, fields: &Value) -> Result<()> {
        self.admin("PATCH", &Self::item_path(item))
            .send_json(fields)
            .map_err(admin_missing)?;
        Ok(())
    }

    /// Look the item up on IMDb (by `imdb_id`, else by title and year).
    /// Nothing is saved; the answer is library-shaped, for the editor.
    pub fn admin_fetch_item(&self, item: &Item, imdb_id: Option<&str>) -> Result<Item> {
        let mut body = serde_json::json!({ "title": item.title, "year": item.year });
        if let Some(id) = imdb_id.filter(|i| !i.trim().is_empty()) {
            body["imdb_id"] = id.trim().into();
        }
        let r = self
            .admin("POST", &format!("{}/fetch", Self::item_path(item)))
            .timeout(Duration::from_secs(60))
            .send_json(body)
            .map_err(admin_missing)?;
        let mut found: Item = r
            .into_json()
            .context("the server sent details this app doesn't understand")?;
        for u in [
            &mut found.poster,
            &mut found.backdrop,
            &mut found.thumb,
            &mut found.logo,
        ] {
            if let Some(s) = u.as_mut() {
                *s = join(&self.base, s);
            }
        }
        Ok(found)
    }

    /// Upload artwork: `which` is "poster", "backdrop", "thumb" or "logo".
    pub fn admin_upload_art(
        &self,
        item: &Item,
        which: &str,
        data: &[u8],
        mime: &str,
    ) -> Result<()> {
        self.admin("PUT", &format!("{}/art/{which}", Self::item_path(item)))
            .set("Content-Type", mime)
            .timeout(Duration::from_secs(120))
            .send_bytes(data)
            .map_err(admin_missing)?;
        Ok(())
    }

    pub fn admin_collections(&self) -> Result<Vec<Collection>> {
        self.admin_json("collections")
    }

    /// Create (`id` None) or change a collection; lists replace the old ones.
    pub fn admin_save_collection(&self, id: Option<&str>, body: &Value) -> Result<()> {
        let r = match id {
            Some(id) => self.admin("PATCH", &format!("collections/{}", encode_segment(id))),
            None => self.admin("POST", "collections"),
        };
        r.send_json(body).map_err(admin_missing)?;
        Ok(())
    }

    pub fn admin_delete_collection(&self, id: &str) -> Result<()> {
        self.admin("DELETE", &format!("collections/{}", encode_segment(id)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    /// The admin's Stremio subtitle addons, for everyone (`GET /api/addons`).
    /// A server without them has none.
    pub fn addons(&self) -> Result<Vec<Addon>> {
        if self.info.mode != Mode::Api {
            return Ok(Vec::new());
        }
        match self
            .get(&format!("{}/api/addons", self.base))
            .set("Accept", "application/json")
            .call()
        {
            Ok(r) => Ok(r.into_json().unwrap_or_default()),
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => Ok(Vec::new()),
            Err(e) => Err(status_err(e, "addons")),
        }
    }

    /// The admin's home page layout, for everyone (`GET /api/layout`).
    /// A server without it shows everything.
    pub fn layout(&self) -> Result<ServerLayout> {
        if self.info.mode != Mode::Api {
            return Ok(ServerLayout::default());
        }
        match self
            .get(&format!("{}/api/layout", self.base))
            .set("Accept", "application/json")
            .call()
        {
            Ok(r) => Ok(r.into_json().unwrap_or_default()),
            Err(crate::net::Error::Status(404 | 405 | 501, _)) => Ok(ServerLayout::default()),
            Err(e) => Err(status_err(e, "layout")),
        }
    }

    /// The layout for the Admin page; a server without it is "not set up".
    pub fn admin_layout(&self) -> Result<ServerLayout> {
        self.admin_json("layout")
    }

    pub fn admin_set_layout(&self, layout: &ServerLayout) -> Result<ServerLayout> {
        let r = self
            .admin("PATCH", "layout")
            .send_json(layout)
            .map_err(admin_missing)?;
        Ok(r.into_json().unwrap_or_else(|_| layout.clone()))
    }

    /// The signed-in user's own requests (`GET /api/requests`).
    pub fn my_requests(&self) -> Result<Vec<MediaRequest>> {
        let r = self
            .get(&format!("{}/api/requests", self.base))
            .set("Accept", "application/json")
            .call()
            .map_err(admin_missing)?;
        r.into_json().map_err(|_| anyhow!(NoAdminApi))
    }

    /// Ask the admin for a title that isn't on the server (`POST /api/requests`).
    pub fn request_title(&self, item: &Item) -> Result<MediaRequest> {
        let kind = match item.kind {
            Kind::Movie => "movie",
            Kind::Series => "series",
        };
        let mut r = self
            .agent
            .post(&format!("{}/api/requests", self.base))
            .set("Accept", "application/json");
        if let Some(h) = self.auth_header() {
            r = r.set("Authorization", &h);
        }
        let r = r
            .send_json(serde_json::json!({
                "title": item.title,
                "year": item.year,
                "kind": kind,
                "imdb_id": item.imdb_id,
                "poster": item.poster,
                "source": "app",
            }))
            .map_err(admin_missing)?;
        Ok(r.into_json().unwrap_or_default())
    }

    /// The addon list for the Admin page; a server without it is "not set up".
    pub fn admin_addons(&self) -> Result<Vec<Addon>> {
        let r = self
            .get(&format!("{}/api/addons", self.base))
            .set("Accept", "application/json")
            .call()
            .map_err(admin_missing)?;
        r.into_json().map_err(|_| anyhow!(NoAdminApi))
    }

    /// Turn an addon on by its manifest URL; the server refuses stream addons.
    pub fn admin_add_addon(&self, url: &str) -> Result<Addon> {
        let r = self
            .admin("POST", "addons")
            .send_json(serde_json::json!({ "url": url.trim() }))
            .map_err(admin_err)?;
        Ok(r.into_json().unwrap_or_default())
    }

    /// Turn an addon off.
    pub fn admin_delete_addon(&self, id: &str) -> Result<()> {
        self.admin("DELETE", &format!("addons/{}", encode_segment(id)))
            .call()
            .map_err(admin_err)?;
        Ok(())
    }

    /// Download an image (poster, backdrop) with our credentials.
    pub fn fetch(&self, url: &str) -> Result<Vec<u8>> {
        let mut r = self.agent.get(url);
        if url.starts_with(&self.base) {
            if let Some(h) = self.auth_header() {
                r = r.set("Authorization", &h);
            }
        }
        let r = r.call().map_err(|e| status_err(e, "image"))?;
        let mut buf = Vec::new();
        r.into_reader().take(25 << 20).read_to_end(&mut buf)?;
        Ok(buf)
    }

    // ------------------------------------------------------- directory mode

    fn crawl(&self) -> Result<Library> {
        let root = format!("{}/", self.base);
        let mut queue = VecDeque::from([(root.clone(), 0usize)]);
        let mut seen = HashSet::new();
        let mut videos = Vec::new();
        let mut images: HashMap<String, Vec<(String, String)>> = HashMap::new();
        while let Some((dir, depth)) = queue.pop_front() {
            if seen.len() > 5000 || !seen.insert(dir.clone()) {
                continue;
            }
            let html = match self.get(&dir).call() {
                Ok(r) => r.into_string().unwrap_or_default(),
                Err(e) if depth == 0 => return Err(status_err(e, "can't list the server")),
                Err(_) => continue,
            };
            for href in hrefs(&html) {
                let url = resolve_href(&dir, &href);
                if url.len() <= dir.len() || !url.starts_with(&dir) {
                    continue; // parent, sorting links, other hosts
                }
                if url.ends_with('/') {
                    if depth < 6 {
                        queue.push_back((url, depth + 1));
                    }
                    continue;
                }
                let name = percent_decode(url.rsplit('/').next().unwrap_or_default());
                let (stem, ext) = split_ext(&name);
                if VIDEO_EXTS.contains(&ext.as_str()) {
                    let rel = percent_decode(&dir[root.len()..]);
                    let dirs = rel
                        .split('/')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    videos.push(Found {
                        url,
                        dir: dir.clone(),
                        dirs,
                        stem: stem.to_owned(),
                    });
                } else if IMAGE_EXTS.contains(&ext.as_str()) {
                    images
                        .entry(dir.clone())
                        .or_default()
                        .push((stem.to_lowercase(), url));
                }
            }
        }
        if videos.is_empty() {
            bail!(Missing::Api);
        }
        Ok(classify(&root, videos, &images))
    }
}

struct Found {
    url: String,
    dir: String,
    /// decoded folder names below the server root
    dirs: Vec<String>,
    stem: String,
}

fn hrefs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("href=") {
        rest = &rest[i + 5..];
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        let Some(end) = rest[1..].find(q) else { break };
        out.push(rest[1..1 + end].replace("&amp;", "&"));
        rest = &rest[1 + end..];
    }
    out
}

fn resolve_href(dir: &str, href: &str) -> String {
    let href = href.split(['?', '#']).next().unwrap_or_default();
    if href.contains("://") {
        href.to_owned()
    } else if let Some(r) = href.strip_prefix("//") {
        format!("{}://{r}", dir.split("://").next().unwrap_or("http"))
    } else if href.starts_with('/') {
        format!("{}{href}", origin(dir))
    } else {
        format!("{dir}{}", href.trim_start_matches("./"))
    }
}

fn split_ext(name: &str) -> (&str, String) {
    match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e.to_lowercase()),
        _ => (name, String::new()),
    }
}

const SHOW_DIRS: &[&str] = &["tv", "tv shows", "tvshows", "shows", "series", "tv series"];
const MOVIE_DIRS: &[&str] = &["movies", "movie", "films", "film"];
const JUNK: &[&str] = &[
    "2160p", "1080p", "1080i", "720p", "576p", "480p", "4k", "uhd", "bluray", "blu-ray", "bdrip",
    "brrip", "webrip", "web-dl", "webdl", "web", "hdtv", "dvdrip", "hdrip", "remux", "x264",
    "x265", "h264", "h265", "hevc", "avc", "xvid", "hdr", "hdr10", "dv", "10bit", "proper",
    "repack", "extended", "unrated", "aac", "ac3", "dts", "ddp5", "atmos", "imax",
];

fn is_season_dir(name: &str) -> Option<u32> {
    let l = name.to_lowercase();
    if l == "specials" {
        return Some(0);
    }
    if l == "featurettes" {
        return Some(FEATURETTES);
    }
    let n = l.strip_prefix("season").or_else(|| l.strip_prefix('s'))?;
    n.trim_matches(|c: char| c == ' ' || c == '_' || c == '.')
        .parse()
        .ok()
}

/// "Show.Name.S02E05.Title.1080p" -> (2, 5, "Show.Name.", ".Title.1080p")
fn parse_episode(stem: &str) -> Option<(u32, u32, &str, &str)> {
    let b = stem.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let num = |from: usize, n: usize| stem[from..from + n].parse::<u32>().ok();
    for i in 0..b.len() {
        let boundary = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        if !boundary {
            continue;
        }
        // S01E02 / s1e2 / S01.E02
        if b[i].eq_ignore_ascii_case(&b's') {
            let sn = digits(i + 1);
            if (1..=2).contains(&sn) {
                let mut j = i + 1 + sn;
                if j < b.len() && matches!(b[j], b'.' | b' ' | b'_' | b'-') {
                    j += 1;
                }
                if j < b.len() && b[j].eq_ignore_ascii_case(&b'e') {
                    let en = digits(j + 1);
                    if (1..=3).contains(&en) {
                        let end = j + 1 + en;
                        return Some((num(i + 1, sn)?, num(j + 1, en)?, &stem[..i], &stem[end..]));
                    }
                }
            }
        }
        // 1x02
        let sn = digits(i);
        if (1..=2).contains(&sn) && b.get(i + sn).is_some_and(|c| c.eq_ignore_ascii_case(&b'x')) {
            let en = digits(i + sn + 1);
            if (2..=3).contains(&en) {
                let end = i + sn + 1 + en;
                return Some((num(i, sn)?, num(i + sn + 1, en)?, &stem[..i], &stem[end..]));
            }
        }
    }
    None
}

/// "2.Fast.2.Furious.2003.2160p" -> ("2 Fast 2 Furious", Some(2003))
pub fn clean_title(raw: &str) -> (String, Option<u32>) {
    let mut s = String::with_capacity(raw.len());
    let mut depth = 0;
    for c in raw.chars() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth = (depth - 1).max(0),
            '.' | '_' | '(' | ')' if depth == 0 => s.push(' '),
            c if depth == 0 => s.push(c),
            _ => {}
        }
    }
    let mut words = Vec::new();
    let mut year = None;
    for (i, w) in s.split_whitespace().enumerate() {
        let lw = w.to_lowercase();
        if i > 0 && w.len() == 4 {
            if let Ok(y @ 1900..=2099) = w.parse::<u32>() {
                year = Some(y);
                break;
            }
        }
        if i > 0 && JUNK.contains(&lw.as_str()) {
            break;
        }
        words.push(w);
    }
    while words.last().is_some_and(|w| *w == "-") {
        words.pop();
    }
    while words.first().is_some_and(|w| *w == "-") {
        words.remove(0);
    }
    (words.join(" "), year)
}

fn pick_image(images: Option<&Vec<(String, String)>>, names: &[&str]) -> Option<String> {
    let imgs = images?;
    names
        .iter()
        .find_map(|n| imgs.iter().find(|(s, _)| s == n).map(|(_, u)| u.clone()))
}

fn classify(
    root: &str,
    videos: Vec<Found>,
    images: &HashMap<String, Vec<(String, String)>>,
) -> Library {
    let mut lib = Library::default();
    let mut shows: HashMap<String, Item> = HashMap::new();
    for v in videos {
        let category = v.dirs.first().map(|d| d.to_lowercase()).unwrap_or_default();
        let in_movies = MOVIE_DIRS.contains(&category.as_str());
        let in_shows = SHOW_DIRS.contains(&category.as_str());
        let season_dir = v.dirs.iter().rposition(|d| is_season_dir(d).is_some());
        let ep = parse_episode(&v.stem);
        let dir_url = |upto: usize| {
            // URL of v.dirs[..upto]; v.dir is the URL of all of them
            let mut u = v.dir.clone();
            for _ in upto..v.dirs.len() {
                u.truncate(u[..u.len() - 1].rfind('/').map_or(u.len(), |i| i + 1));
            }
            u
        };

        if in_movies || !(ep.is_some() || in_shows || season_dir.is_some()) {
            let (mut title, mut year) = clean_title(&v.stem);
            let own_folder = !v.dirs.is_empty() && v.dirs.len() > usize::from(in_movies);
            if own_folder {
                let (t, y) = clean_title(v.dirs.last().unwrap());
                year = year.or(y);
                if title.is_empty() {
                    title = t;
                }
            }
            if title.is_empty() {
                title = v.stem.clone();
            }
            let stem = v.stem.to_lowercase();
            let imgs = images.get(&v.dir);
            let (poster_names, backdrop_names): (Vec<&str>, Vec<&str>) = if own_folder {
                (
                    vec![&stem, "poster", "folder", "cover"],
                    vec!["fanart", "backdrop", "background"],
                )
            } else {
                (vec![&stem], vec![])
            };
            let fanart = format!("{stem}-fanart");
            let poster2 = format!("{stem}-poster");
            lib.movies.push(Item {
                id: v.url.clone(),
                title,
                year,
                poster: pick_image(imgs, &poster_names).or_else(|| pick_image(imgs, &[&poster2])),
                backdrop: pick_image(imgs, &backdrop_names)
                    .or_else(|| pick_image(imgs, &[&fanart])),
                stream: Some(v.url),
                ..Default::default()
            });
            continue;
        }

        let (ep_s, ep_e, before, after) = match ep {
            Some((s, e, b, a)) => (Some(s), Some(e), b, a),
            None => (None, None, v.stem.as_str(), ""),
        };
        let show_idx = if in_shows && v.dirs.len() >= 2 {
            Some(1)
        } else if let Some(i) = season_dir.filter(|i| *i > 0) {
            Some(i - 1)
        } else if !v.dirs.is_empty() && !in_shows {
            Some(v.dirs.len() - 1)
        } else {
            None
        };
        let (show_name, show_url) = match show_idx {
            Some(i) => (clean_title(&v.dirs[i]).0, Some(dir_url(i + 1))),
            None => (clean_title(before).0, None),
        };
        let show_name = if show_name.is_empty() {
            "Unknown show".to_owned()
        } else {
            show_name
        };
        let dir_season = season_dir.and_then(|i| is_season_dir(&v.dirs[i]));
        let featurette = dir_season == Some(FEATURETTES);
        let season_no = if featurette {
            FEATURETTES
        } else {
            ep_s.or(dir_season).unwrap_or(1)
        };
        // a featurette is titled after its file, whatever it's called
        let ep_title = clean_title(if featurette { &v.stem } else { after }).0;

        let key = show_name.to_lowercase();
        let show = shows.entry(key.clone()).or_insert_with(|| {
            let imgs = show_url.as_ref().and_then(|u| images.get(u));
            Item {
                id: format!("{root}#show:{key}"),
                title: show_name.clone(),
                kind: Kind::Series,
                poster: pick_image(imgs, &["poster", "folder", "cover", "show"]),
                backdrop: pick_image(imgs, &["fanart", "backdrop", "background"]),
                ..Default::default()
            }
        });
        if show.poster.is_none() {
            show.poster = pick_image(images.get(&v.dir), &["poster", "folder", "cover"]);
        }
        let season = match show.seasons.iter_mut().position(|s| s.number == season_no) {
            Some(i) => &mut show.seasons[i],
            None => {
                show.seasons.push(Season {
                    number: season_no,
                    ..Default::default()
                });
                show.seasons.last_mut().unwrap()
            }
        };
        let still_name = v.stem.to_lowercase();
        season.episodes.push(Episode {
            id: v.url.clone(),
            number: if featurette { 0 } else { ep_e.unwrap_or(0) },
            title: ep_title,
            still: pick_image(
                images.get(&v.dir),
                &[&still_name, &format!("{still_name}-thumb")],
            ),
            stream: v.url,
            ..Default::default()
        });
    }
    for mut show in shows.into_values() {
        for s in &mut show.seasons {
            s.episodes
                .sort_by(|a, b| a.number.cmp(&b.number).then(a.stream.cmp(&b.stream)));
            if s.episodes.iter().any(|e| e.number == 0) {
                for (i, e) in s.episodes.iter_mut().enumerate() {
                    e.number = i as u32 + 1;
                }
            }
            for e in &mut s.episodes {
                if e.title.is_empty() {
                    e.title = format!("Episode {}", e.number);
                }
            }
        }
        lib.series.push(show);
    }
    lib
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(
            clean_title("2.Fast.2.Furious.2003.2160p"),
            ("2 Fast 2 Furious".into(), Some(2003))
        );
        assert_eq!(
            clean_title("1917 (2019) [1080p]"),
            ("1917".into(), Some(2019))
        );
        assert_eq!(
            clean_title("The_Matrix_1080p_BluRay"),
            ("The Matrix".into(), None)
        );
    }

    #[test]
    fn episodes() {
        let (s, e, before, after) = parse_episode("Breaking.Bad.S02E05.Breakage.720p").unwrap();
        assert_eq!((s, e), (2, 5));
        assert_eq!(clean_title(before).0, "Breaking Bad");
        assert_eq!(clean_title(after).0, "Breakage");
        assert_eq!(
            parse_episode("show 3x07 - Name").map(|x| (x.0, x.1)),
            Some((3, 7))
        );
        assert!(parse_episode("2.Fast.2.Furious.2003.2160p").is_none());
        assert!(parse_episode("Inception.2010.1080p.x264").is_none());
    }

    #[test]
    fn urls() {
        assert_eq!(normalize(" 10.0.0.2:8080/ "), "http://10.0.0.2:8080");
        assert_eq!(join("http://h:1/media", "/a/b.jpg"), "http://h:1/a/b.jpg");
        assert_eq!(join("http://h:1", "a/b.jpg"), "http://h:1/a/b.jpg");
        assert_eq!(resolve_href("http://h/Movies/", "/x/"), "http://h/x/");
        assert_eq!(
            resolve_href("http://h/Movies/", "A%20B.mkv?x"),
            "http://h/Movies/A%20B.mkv"
        );
    }

    #[test]
    fn null_lists() {
        let lib: Library = serde_json::from_str(
            r#"{"movies":[{"title":"M","stream":"/s","cast":null,"genres":null,"reviews":null}],"series":null}"#,
        )
        .unwrap();
        assert!(lib.movies[0].cast.is_empty() && lib.series.is_empty());
    }

    #[test]
    fn session_admin_flag() {
        let s: Session = serde_json::from_str(r#"{"token":"t","name":"N"}"#).unwrap();
        assert!(!s.admin);
        let s: Session = serde_json::from_str(r#"{"token":"t","admin":true}"#).unwrap();
        assert!(s.admin);
    }

    #[test]
    fn collections_sort_together_in_their_order() {
        let mut lib: Library = serde_json::from_str(
            r#"{"movies": [
                {"id": "1", "title": "The Batman", "year": 2022, "stream": "a", "collection": "Batman", "collection_index": 0},
                {"id": "2", "title": "Avatar", "year": 2009, "stream": "b"},
                {"id": "3", "title": "Batman Returns", "year": 1992, "stream": "c", "collection": {"name": "Batman"}, "collection_index": 2},
                {"id": "4", "title": "Batman", "year": 1989, "stream": "d", "collection": "Batman", "collection_index": 1},
                {"id": "5", "title": "Casino", "year": 1995, "stream": "e", "collection": 7}
            ]}"#,
        )
        .unwrap();
        lib.finish("http://h");
        let titles: Vec<&str> = lib.movies.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Avatar", "The Batman", "Batman", "Batman Returns", "Casino"]
        );
        assert_eq!(lib.movies[1].server_id(), "1");
    }

    #[test]
    fn collection_members() {
        let c: Collection = serde_json::from_str(
            r#"{"id": 3, "name": "B", "items": [{"type": "series", "id": "x"}, {"type": "movie", "id": 9}]}"#,
        )
        .unwrap();
        assert_eq!(
            (c.id.as_str(), c.members()),
            ("3", vec!["series:x".into(), "movie:9".into()])
        );
        let old: Collection =
            serde_json::from_str(r#"{"id": "a", "name": "B", "movies": [1, 2], "series": null}"#)
                .unwrap();
        assert_eq!(old.members(), ["movie:1", "movie:2"]);
    }

    #[test]
    fn other_sync_and_log_shapes() {
        let r: SyncReport = serde_json::from_str(
            r#"{"dry_run":true,"added_movies":["a"],"removed_movies":[],"added_series":["b"],"removed_series":["c"]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert_eq!(
            (r.added, r.removed, r.applied, r.running),
            (vec!["a".into(), "b".into()], vec!["c".into()], false, false)
        );
        // both shapes at once: each file counts once
        let r: SyncReport = serde_json::from_str(
            r#"{"added":["a","b"],"added_movies":["a"],"added_series":["b"],"removed":["c"],"removed_series":["c"]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert_eq!((r.added.len(), r.removed.len()), (2, 1));
        assert!(r.has_work(Kind::Movie) && r.has_work(Kind::Series));
        let r: SyncReport = serde_json::from_str(r#"{"started":true,"target":"movies"}"#).unwrap();
        assert!(r.tidy(false).running);
        assert!(SyncReport::default().tidy(true).running);
        let l: Vec<LogLine> =
            serde_json::from_str(r#"[{"id":1,"text":"[00:39:39] folders"}]"#).unwrap();
        assert_eq!(
            (l[0].message.as_str(), l[0].time),
            ("[00:39:39] folders", 0)
        );
    }

    #[test]
    fn a_new_episode_brings_its_series_back() {
        let mut lib: Library = serde_json::from_str(
            r#"{"series": [{"id": 7, "title": "S", "added": 100, "seasons": [
                {"number": 1, "episodes": [{"id": 1, "number": 1, "stream": "/e/1", "added": 100},
                                           {"id": 2, "number": 2, "stream": "/e/2", "added": 500}]},
                {"number": 999, "episodes": [{"id": 3, "number": 1, "stream": "/e/3", "added": 900}]}]}]}"#,
        )
        .unwrap();
        lib.finish("http://h");
        assert_eq!(lib.series[0].added, Some(500));
    }

    #[test]
    fn upgrade_reports() {
        assert_eq!(iso_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_unix("2026-11-19T19:46:28+00:00"), Some(1_795_117_588));
        assert_eq!(iso_unix("2026-11-19T21:46:28+02:00"), Some(1_795_117_588));
        assert_eq!(iso_unix("2026-11-19T19:46:28.123456Z"), Some(1_795_117_588));
        assert_eq!(iso_unix("2024-02-29T00:00:00"), Some(1_709_164_800));
        assert_eq!(iso_unix("soon"), None);
        let r: ImagesReport = serde_json::from_str(
            r#"{"running":false,"current":null,"runs":[{"upgraded":3}],"tmdb":true,
                "last":{"started_at":"2026-11-19T19:00:00+00:00","finished_at":"2026-11-19T19:02:05+00:00",
                  "total":2,"checked":2,"upgraded":1,"added":1,"kept":5,"failed":1,
                  "changes":[{"title":"Heat","kind":"movie","id":7,"slot":"poster","from":[500,750],"to":[2000,3000],"tier":"1440p"},
                             {"title":"Heat","kind":"movie","id":7,"slot":"backdrop","from":null,"to":[3840,2160],"tier":"4K"}],
                  "failures":[{"title":"Dark","kind":"series","id":3,"slot":"logo","reason":"couldn't download it"}]},
                "library":{"poster":{"4K":0,"1440p":1,"missing":2,"locked":1}}}"#,
        )
        .unwrap();
        let last = r.last.unwrap();
        assert_eq!(last.took(), Some(125));
        assert_eq!(last.changes[0].id, "7");
        assert_eq!(last.changes[0].from, Some([500, 750]));
        assert_eq!(last.changes[1].from, None);
        assert_eq!(last.failures[0].reason, "couldn't download it");
        assert_eq!(r.library["poster"]["missing"], 2);
        assert_eq!(r.runs[0].upgraded, 3);
    }

    #[test]
    fn upload_shapes() {
        let f: UploadFolders = serde_json::from_str(
            r#"{"roots":[{"id":"movies-1","kind":"movies","disk":"Disk 1","path":"/mnt/disk1/media/movies",
                  "free_bytes":5,"total_bytes":9,"writable":true},
                 {"id":"series-0","kind":"series","disk":null,"path":"/media/series"}],
                "chunk_size":16777216,"root":"movies-1","path":"Heat",
                "folders":[{"name":"Subs"}],"files":[{"name":"Heat.mkv","size":42}]}"#,
        )
        .unwrap();
        assert_eq!(f.roots[0].label(), "Disk 1 · Movies");
        assert_eq!(f.roots[1].label(), "Series · /media/series");
        assert_eq!(f.label_by_id("movies-1"), "Disk 1 · Movies");
        assert_eq!(f.label_by_id("gone-3"), "gone-3");
        assert_eq!(f.chunk_size, 16_777_216);
        assert_eq!(f.root.as_deref(), Some("movies-1"));
        assert_eq!(f.files[0].size, 42);
        let bare: UploadFolders = serde_json::from_str(r#"{"roots":[],"chunk_size":1}"#).unwrap();
        assert!(bare.root.is_none() && bare.folders.is_empty());
        assert!(!bare.manage, "an older server can't rename or delete");
        let u: UploadInfo = serde_json::from_str(
            r#"{"id":"abc","root":"series-0","path":"Dark/Season 01","filename":"e1.mkv",
                "size":10,"offset":4,"chunk_size":8,"by":"boss","started_at":"2026-11-21T10:00:00+00:00"}"#,
        )
        .unwrap();
        assert_eq!((u.offset, u.size, u.by.as_str()), (4, 10, "boss"));
    }

    #[test]
    fn tmdb_images() {
        let l: Vec<TmdbImage> = serde_json::from_str(
            r#"[{"url":"https://image.tmdb.org/t/p/original/a.jpg","preview":"p","width":3840,"height":2160,
                 "tier":"4K","language":null,"votes":5.4,"best":true},
                {"url":"u","width":1000,"height":1500,"tier":"SD","language":"en","extra":1}]"#,
        )
        .unwrap();
        assert_eq!(l[0].caption(), "3840 × 2160 · no text");
        assert!(l[0].best && !l[1].best);
        assert_eq!(l[1].caption(), "1000 × 1500 · EN");
    }

    #[test]
    fn folder_scan_with_removed_titles() {
        // the PHP server lists removed entries as objects (series by
        // `name`); added ones are file and folder names
        let r: SyncReport = serde_json::from_str(
            r#"{"added":["Heat (1995).mkv","Arcane"],"removed":["Se7en","Dark"],"applied":false,
                "added_movies":["Heat (1995).mkv"],"removed_movies":[{"id":3,"title":"Se7en"}],
                "added_series":["Arcane"],"removed_series":[{"id":9,"name":"Dark"}]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert_eq!(r.added, ["Heat (1995).mkv", "Arcane"]);
        assert_eq!(r.removed, ["Se7en", "Dark"]);
        assert!(r.has_work(Kind::Movie) && r.has_work(Kind::Series));

        // only series changed: Sync movies has nothing to do
        let r: SyncReport = serde_json::from_str(
            r#"{"added":["Arcane"],"removed":["Dark"],"added_movies":[],"removed_movies":[],
                "added_series":["Arcane"],"removed_series":[{"id":9,"name":"Dark"}]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert!(r.has_work(Kind::Series) && !r.has_work(Kind::Movie));

        // only movies removed
        let r: SyncReport = serde_json::from_str(
            r#"{"added":[],"removed":["Se7en"],"removed_movies":[{"id":3,"title":"Se7en"}]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert!(r.has_work(Kind::Movie) && !r.has_work(Kind::Series));

        // two series folders with the same name (on two disks) show once,
        // but they're still only series
        let r: SyncReport =
            serde_json::from_str(r#"{"added":["Dark"],"added_series":["Dark","Dark"]}"#).unwrap();
        let r = r.tidy(false);
        assert_eq!(r.added, ["Dark"]);
        assert!(r.has_work(Kind::Series) && !r.has_work(Kind::Movie));

        // a movie and a series with the same name: both
        let r: SyncReport = serde_json::from_str(
            r#"{"removed_movies":[{"id":3,"title":"Dark"}],"removed_series":[{"id":9,"name":"Dark"}]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert!(r.has_work(Kind::Movie) && r.has_work(Kind::Series));

        // per-kind lists plus a file only in `added`: placed by its path
        let r: SyncReport = serde_json::from_str(
            r#"{"added":["Arcane","/d/The Office/The.Office.s02e10.mkv"],"added_series":["Arcane"]}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert!(r.has_work(Kind::Series) && !r.has_work(Kind::Movie));
        let r: SyncReport =
            serde_json::from_str(r#"{"added":["Arcane","/d/x.mkv"],"added_series":["Arcane"]}"#)
                .unwrap();
        let r = r.tidy(false);
        assert!(r.has_work(Kind::Movie));
    }

    #[test]
    fn grouped_scan_lists() {
        // what the live PHP server answers for a folder dry run
        let r: SyncReport = serde_json::from_str(
            r#"{"added":[],"removed":[],"applied":false,"added_movies":[],"removed_movies":[],
                "added_series":[],"removed_series":[],
                "missing_images":{"movies":[],"series":[],"episodes":[]},
                "new":{"seasons":[],"episodes":["VisionQuest \u00b7 S01E08"]},
                "unrenamed":{"movies":[],"series":[],"seasons":[],"episodes":["a.mkv  \u2192  b.mkv"]},
                "unedited":{"movies":[],"series":[],"seasons":["Chernobyl \u00b7 Season 999"],"episodes":[]}}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        // new files aren't `added`: applying the folder sync only removes
        assert!(r.added.is_empty());
        assert_eq!(r.new.episodes, ["VisionQuest · S01E08"]);
        assert_eq!(r.to_rename, ["a.mkv  →  b.mkv"]);
        assert_eq!(r.unedited_list, ["Chernobyl · Season 999"]);
        assert!(!r.applied);
        assert!(r.has_work(Kind::Series) && !r.has_work(Kind::Movie));
    }

    #[test]
    fn moving_shapes() {
        let ids = |s: &str| {
            let mut v: Vec<String> = moving_ids(&serde_json::from_str(s).unwrap())
                .into_iter()
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            ids(r#"{"movies":[12,45],"series":[7]}"#),
            ["movie:12", "movie:45", "series:7"]
        );
        assert_eq!(
            ids(
                r#"{"movies":[{"id":1,"title":"A","moving":false},{"id":"m:B.mkv","moving":true}],
                   "series":[{"id":7,"unavailable":true}]}"#
            ),
            ["movie:m:B.mkv", "series:7"]
        );
        assert_eq!(
            ids(r#"[{"type":"series","id":7,"moving":true},{"type":"movie","id":2}]"#),
            ["series:7"]
        );
        let mut lib: Library = serde_json::from_str(
            r#"{"series": [{"id": 7, "title": "S", "unavailable": true,
                "seasons": [{"number": 1, "episodes": [{"id": 1, "number": 1, "stream": "/e/1"}]}]}]}"#,
        )
        .unwrap();
        lib.finish("http://h");
        assert!(lib.series[0].seasons[0].episodes[0].unavailable);
    }

    #[test]
    fn folder_scan_work_per_kind() {
        let r: SyncReport = serde_json::from_str(
            r#"{"added": ["/mnt/disk1/media/series/Arcane/Season 1/Arcane.S01E01.mkv"],
                "removed": [], "applied": false,
                "missing_images": {"movies": [], "series": ["Arcane (poster, logo)"],
                  "episodes": [{"title": "Arcane", "season": 1, "episode": 2, "missing": ["thumbnail"]}]}}"#,
        )
        .unwrap();
        let r = r.tidy(false);
        assert_eq!(r.missing_images.series, ["Arcane (poster, logo)"]);
        assert_eq!(r.missing_images.episodes, ["Arcane S01E02 (thumbnail)"]);
        let season: SyncReport = serde_json::from_str(
            r#"{"missing_images": {"seasons": [{"title": "Arcane", "season": 2, "missing": ["poster"]}]}}"#,
        )
        .unwrap();
        assert_eq!(season.missing_images.seasons, ["Arcane Season 2 (poster)"]);
        assert!(season.tidy(false).has_work(Kind::Series));
        assert!(r.has_work(Kind::Series) && !r.has_work(Kind::Movie));

        let r: SyncReport = serde_json::from_str(
            r#"{"added": [], "missing_art": [{"type": "movie", "title": "Heat", "year": 1995, "missing": ["poster"]}]}"#,
        )
        .unwrap();
        assert_eq!(r.missing_images.movies, ["Heat (1995) (poster)"]);
        assert!(r.has_work(Kind::Movie) && !r.has_work(Kind::Series));

        // per-kind lists, and paths the app can't place
        let r: SyncReport = serde_json::from_str(r#"{"added_movies": ["a.mkv"]}"#).unwrap();
        let r = r.tidy(false);
        assert!(r.has_work(Kind::Movie) && !r.has_work(Kind::Series));
        let r: SyncReport = serde_json::from_str(r#"{"removed": ["/data/x.mkv"]}"#).unwrap();
        assert!(r.has_work(Kind::Movie) && r.has_work(Kind::Series));
        assert_eq!(
            path_kind("Movies/Se7en (1995)/Se7en.mkv"),
            Some(Kind::Movie)
        );
        assert_eq!(
            path_kind("/d/The Office/The.Office.s02e10.mkv"),
            Some(Kind::Series)
        );
        assert_eq!(path_kind("/d/Se7en (1995)/Se7en.mkv"), None);
        assert!(!SyncReport::default().has_work(Kind::Movie));
    }

    #[test]
    fn number_ids_and_server_health() {
        let mut lib: Library =
            serde_json::from_str(r#"{"movies": [{"id": 12, "title": "Heat", "stream": "/m/12"}]}"#)
                .unwrap();
        lib.finish("http://h");
        assert_eq!(lib.movies[0].id, "movie:12");
        let s: AdminStatus = serde_json::from_str(
            r#"{"library": {"movies": 3, "size": 9}, "health": [{"label": "No poster", "count": 1,
                "titles": [{"type": "movie", "id": 12, "title": "Heat", "year": 1995}]}]}"#,
        )
        .unwrap();
        assert_eq!(s.library.unwrap().movies, Some(3));
        assert_eq!(s.health[0].titles[0].key(), "movie:12");
    }

    #[test]
    fn dates_lose_their_time() {
        let mut lib: Library = serde_json::from_str(
            r#"{"series": [{"id": 1, "title": "Arcane", "released": "2021-11-06 00:00:00",
                "seasons": [{"number": 1, "episodes": [{"id": 1, "number": 1, "stream": "/e/1", "aired": "2021-11-06 00:00:00"}]}]}]}"#,
        )
        .unwrap();
        lib.finish("http://h");
        let s = &lib.series[0];
        assert_eq!(s.released.as_deref(), Some("2021-11-06"));
        assert_eq!(
            s.seasons[0].episodes[0].aired.as_deref(),
            Some("2021-11-06")
        );
    }

    #[test]
    fn website_parity_shapes() {
        let s: LibraryStats =
            serde_json::from_str(r#"{"movies": 468, "mp4": 271, "series_complete": 17}"#).unwrap();
        assert_eq!((s.movies, s.extra.len()), (Some(468), 2));
        let i: Item = serde_json::from_str(
            r#"{"id": 1, "title": "Arcane", "missing_subtitle_count": 3, "locked": ["genres"], "tmdb_id": 94605}"#,
        )
        .unwrap();
        assert_eq!((i.missing_subtitles, i.locked.len()), (Some(3), 1));
        let a: Analytics = serde_json::from_str(
            r#"{"top": [{"title": "Heat", "kind": "movie", "plays": 3, "users": 2}],
                "top_rated": [{"title": "Heat", "avg_rating": 8.5, "rating_count": 4}]}"#,
        )
        .unwrap();
        assert_eq!((a.top[0].users, a.top_rated[0].rating_count), (Some(2), 4));
        let ua: UserAnalytics = serde_json::from_str(
            r#"{"name": "jo", "hours_of_day": null, "recent": [{"type": "episode", "id": 7, "title": "Arcane", "updated": 1}]}"#,
        )
        .unwrap();
        assert_eq!((ua.recent[0].id.as_str(), ua.hours_of_day.len()), ("7", 0));
        let u: AdminUser =
            serde_json::from_str(r#"{"name": "jo", "display_name": "Jo Ann"}"#).unwrap();
        assert_eq!(u.display_name.as_deref(), Some("Jo Ann"));
    }

    #[test]
    fn admin_api_json() {
        let me: Me = serde_json::from_str(r#"{"name":"N","admin":true}"#).unwrap();
        assert!(me.admin && !me.must_change_password);
        let me: Me = serde_json::from_str(r#"{"must_change_password":true}"#).unwrap();
        assert!(me.must_change_password);
        let u: Vec<AdminUser> = serde_json::from_str(
            r#"[{"name":"a","admin":true,"sessions":2,"last_active":1760400000},{"name":"b"}]"#,
        )
        .unwrap();
        assert_eq!(
            (u[0].sessions, u[1].admin, u[1].last_active),
            (Some(2), false, None)
        );
        let r: Rescan = serde_json::from_str(r#"{"movies":3}"#).unwrap();
        assert_eq!((r.movies, r.series, r.running), (Some(3), None, false));
        let r: Rescan = serde_json::from_str(r#"{"running":true}"#).unwrap();
        assert!(r.running);
        assert_eq!(encode_segment("Jo Ann/ä"), "Jo%20Ann%2F%C3%A4");
    }

    #[test]
    fn admin_notes() {
        for m in [Missing::Api, Missing::Login, Missing::Library] {
            let n = m.admin_note("http://h:8080");
            assert!(n.contains("http://h:8080") && n.contains(API_DOCS), "{n}");
        }
        assert!(Missing::Login.admin_note("x").contains("/api/login"));
        let e = anyhow!(Missing::Login);
        assert_eq!(e.downcast_ref::<Missing>(), Some(&Missing::Login));
    }

    #[test]
    fn ids_unique_across_kinds() {
        let mut lib: Library = serde_json::from_str(
            r#"{"movies":[{"id":"1","title":"M","stream":"/s/m/1"}],
                "series":[{"id":"1","title":"S","seasons":[{"number":1,"episodes":[{"id":"1","number":1,"title":"E","stream":"/s/e/1"}]}]}]}"#,
        )
        .unwrap();
        lib.finish("http://h");
        assert_eq!(lib.find("movie:1").unwrap().title, "M");
        assert_eq!(lib.find("series:1").unwrap().title, "S");
        assert_eq!(lib.find_episode("episode:1").unwrap().0.title, "S");
        assert_eq!(lib.movies[0].stream.as_deref(), Some("http://h/s/m/1"));
    }

    #[test]
    fn classify_listing() {
        let root = "http://h/";
        let f = |path: &str| {
            let (d, file) = path.rsplit_once('/').unwrap_or(("", path));
            let dirs: Vec<String> = d
                .split('/')
                .filter(|s| !s.is_empty())
                .map(Into::into)
                .collect();
            let dir = if dirs.is_empty() {
                root.to_owned()
            } else {
                format!("{root}{d}/")
            };
            Found {
                url: format!("{root}{path}"),
                dir,
                dirs,
                stem: split_ext(file).0.to_owned(),
            }
        };
        let lib = classify(
            root,
            vec![
                f("Movies/Inception (2010)/Inception.mkv"),
                f("2.Fast.2.Furious.2003.2160p.mkv"),
                f("TV/The Office/Season 2/The.Office.S02E01.The.Dundies.mkv"),
                f("TV/The Office/Season 1/The.Office.S01E01.Pilot.mkv"),
                f("TV/The Office/Featurettes/Bloopers.mkv"),
                f("Cartoons/Bluey/Bluey.S01E02.mkv"),
            ],
            &HashMap::from([(
                "http://h/TV/The Office/".to_owned(),
                vec![("poster".into(), "p.jpg".into())],
            )]),
        );
        let mut movies: Vec<_> = lib
            .movies
            .iter()
            .map(|m| (m.title.as_str(), m.year))
            .collect();
        movies.sort();
        assert_eq!(
            movies,
            [("2 Fast 2 Furious", Some(2003)), ("Inception", Some(2010))]
        );
        let office = lib.series.iter().find(|s| s.title == "The Office").unwrap();
        assert_eq!(office.poster.as_deref(), Some("p.jpg"));
        assert_eq!(office.seasons.len(), 3);
        let extras = office
            .seasons
            .iter()
            .find(|s| s.number == FEATURETTES)
            .unwrap();
        assert_eq!(extras.label(), "Featurettes");
        assert_eq!(extras.episodes[0].title, "Bloopers");
        assert!(lib.series.iter().any(|s| s.title == "Bluey"));
    }
}
