// Modified by itsjkb on 26 December 2026. Changed from jwilkins/booth; see the git history.

//! What a track's file last said about itself, and noticing when it says
//! something else.
//!
//! Music gets retagged by other programs, and the collection used to go on
//! showing what the file said the day it was imported. So a track is read back
//! when the browser shows it. That runs without anybody asking, which means it
//! must never cost somebody a name: the collection and the file disagree on
//! purpose all the time, because a name typed into Booth goes into the file
//! only where the file had none, unless Settings says otherwise.
//!
//! The two cases look identical from the values alone. What tells them apart
//! is what the file said *before*: a field the file has changed since is news,
//! and one it has always said is an answer the collection has already been
//! given and may have moved on from. So what each file said is kept with its
//! track, and only a change from that is taken. A track with nothing kept yet
//! has its blanks filled and nothing replaced; the rest is for **Update
//! tags**, which shows both answers and asks.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::library::Track;

/// A name the collection keeps and a file's tags can also hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Artist,
    Title,
    Album,
    Remixer,
    Year,
    Genre,
}

impl Field {
    pub const ALL: [Field; 6] =
        [Field::Artist, Field::Title, Field::Album, Field::Remixer, Field::Year, Field::Genre];

    pub fn name(self) -> &'static str {
        match self {
            Field::Artist => "artist",
            Field::Title => "title",
            Field::Album => "album",
            Field::Remixer => "remixer",
            Field::Year => "year",
            Field::Genre => "genre",
        }
    }

    /// What the collection has for it, empty for nothing.
    pub fn of(self, track: &Track) -> String {
        match self {
            Field::Artist => track.artist.trim().to_string(),
            Field::Title => track.title.trim().to_string(),
            Field::Album => track.album.trim().to_string(),
            Field::Remixer => track.remixer.trim().to_string(),
            Field::Year => track.year.map(|year| year.to_string()).unwrap_or_default(),
            Field::Genre => track.genre.trim().to_string(),
        }
    }

    /// Put the file's answer in the collection.
    pub fn take(self, track: &mut Track, value: &str) {
        let value = value.to_string();
        match self {
            Field::Artist => track.artist = value,
            Field::Title => track.title = value,
            Field::Album => track.album = value,
            Field::Remixer => track.remixer = value,
            Field::Year => track.year = value.parse().ok(),
            Field::Genre => {
                track.genre = value;
                // The tag's word rather than the model's: see `read_record`.
                track.genre_confidence = 0.0;
            }
        }
    }
}

/// When a file was last written and how long it is, which is how one that has
/// not been touched is known without reading it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Stamp {
    /// Milliseconds since the epoch.
    pub modified: u64,
    pub bytes: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        let modified = meta.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
        Ok(Self { modified: modified.as_millis() as u64, bytes: meta.len() })
    }

    /// Whether the file has been left alone long enough to be read. A tagger
    /// rewriting it is often not finished when the clock says it was modified,
    /// and half a tag block reads as no tags at all.
    fn settled(&self) -> bool {
        let written = UNIX_EPOCH + Duration::from_millis(self.modified);
        // A time in the future is a clock that disagrees, not a write under way.
        SystemTime::now().duration_since(written).map_or(true, |ago| ago > SETTLES)
    }
}

const SETTLES: Duration = Duration::from_secs(2);

/// What a file's tags said when it was last read. Empty for a field it did
/// not have.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// Which file it was. A track pointed at another file, by a relink or a
    /// conversion, has nothing kept about that one.
    pub path: PathBuf,
    pub stamp: Stamp,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub artist: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub album: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remixer: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub year: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub genre: String,
    /// The key, as Camelot, empty where it has none. Not a [`Field`]: nothing
    /// here writes one. `None` is a file last read before this was kept, which
    /// is read again for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Read-only EnergyLevel. A partial scan also checks the file's title
    /// prefix. Zero means no rating. Older snapshots have None until read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_level: Option<u8>,
    /// A search looked up the rating before this file's first normal read.
    /// Its empty names must not count as a previous version of the tags.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub energy_only: bool,
}

impl Said {
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let stamp = Stamp::of(path)?;
        let metadata = booth_cli::tag::read_metadata(path)?;
        anyhow::ensure!(Stamp::of(path)? == stamp, "it was being written while it was read");
        Ok(Self::from_metadata(path, stamp, &metadata))
    }

    pub fn from_metadata(path: &Path, stamp: Stamp, tags: &booth_cli::tag::Metadata) -> Self {
        let text = |value: &Option<String>| value.as_deref().unwrap_or_default().trim().to_string();
        Self {
            path: path.to_path_buf(),
            stamp,
            artist: text(&tags.artist),
            title: text(&tags.title),
            album: text(&tags.album),
            remixer: text(&tags.remixer),
            // "1993-02-22" is 1993, as an import reads it.
            year: tags
                .date
                .as_deref()
                .and_then(|date| date.trim().get(..4)?.parse::<u32>().ok())
                .map(|year| year.to_string())
                .unwrap_or_default(),
            genre: text(&tags.genre),
            key: Some(text(&tags.key)),
            energy_level: Some(tags.energy_level.unwrap_or(0)),
            energy_only: false,
        }
    }

    /// The background index must not accept unrelated tag changes, reset
    /// the file watcher, or win a race with a relink or a full tag read.
    pub fn keep_energy(self, track: &mut Track) -> bool {
        if self.path != track.path {
            return false;
        }
        let level = self
            .energy_level
            .filter(|n| (1..=10).contains(n))
            .or_else(|| booth_cli::analysis::key::Key::mixed_in_key_energy(&self.title))
            .unwrap_or(0);
        if let Some(known) = track.file_said.as_mut().filter(|s| s.path == self.path) {
            if known.energy_level.is_some()
                && (known.stamp == self.stamp || known.stamp.modified > self.stamp.modified)
            {
                return false;
            }
            known.energy_level = Some(level);
            // A full snapshot must retain its earlier stamp so the visible
            // row still refreshes the other fields after an external edit.
            if known.energy_only {
                known.stamp = self.stamp;
            }
        } else {
            track.file_said = Some(Box::new(Self {
                path: self.path,
                stamp: self.stamp,
                energy_only: true,
                energy_level: Some(level),
                ..Self::default()
            }));
        }
        true
    }

    /// The key to take from this file: one it did not say when last read. So a
    /// key changed since, on a player say, is not put back by scrolling past.
    pub fn new_key(&self, track: &Track) -> Option<&str> {
        let before = track.file_said.as_deref().filter(|said| said.path == self.path);
        let key = self.key.as_deref().filter(|key| !key.is_empty())?;
        let news = before.and_then(|said| said.key.as_deref()) != Some(key);
        (news && key != track.key).then_some(key)
    }

    pub fn get(&self, field: Field) -> &str {
        match field {
            Field::Artist => &self.artist,
            Field::Title => &self.title,
            Field::Album => &self.album,
            Field::Remixer => &self.remixer,
            Field::Year => &self.year,
            Field::Genre => &self.genre,
        }
    }

    fn slot(&mut self, field: Field) -> &mut String {
        match field {
            Field::Artist => &mut self.artist,
            Field::Title => &mut self.title,
            Field::Album => &mut self.album,
            Field::Remixer => &mut self.remixer,
            Field::Year => &mut self.year,
            Field::Genre => &mut self.genre,
        }
    }

    /// Whether both names are the file's own, which is what
    /// [`Track::from_tags`] means.
    pub fn names_it(&self) -> bool {
        !self.artist.is_empty() && !self.title.is_empty()
    }

    /// Whether this is the file's answer and not an old misreading of a folder
    /// written into it, which taking would put back.
    fn means(&self, field: Field) -> bool {
        !self.get(field).is_empty()
            && !(field == Field::Artist
                && crate::guess::is_misread_artist(&self.path, &self.artist))
    }

    /// Everything the file says that the collection does not, whoever is right.
    /// A blank tag is the file having no opinion, so it is never one of them.
    pub fn against(&self, track: &Track) -> Vec<(Field, String)> {
        Field::ALL
            .into_iter()
            .filter(|field| self.means(*field) && self.get(*field) != field.of(track))
            .map(|field| (field, self.get(field).to_string()))
            .collect()
    }

    /// The part of [`Self::against`] that can be taken without asking: what
    /// the file has changed since it was last read, or, never having been
    /// read, what the collection has nothing for.
    pub fn news(&self, track: &Track) -> Vec<(Field, String)> {
        let before =
            track.file_said.as_deref().filter(|said| said.path == self.path && !said.energy_only);
        let mut news = self.against(track);
        news.retain(|(field, value)| match before {
            Some(before) => before.get(*field) != value,
            None => field.of(track).is_empty(),
        });
        news
    }

    /// This as what to keep for `track`. A field that has gone blank keeps
    /// what it last said: a tag that vanishes and comes back the same is not
    /// news, and would otherwise be taken over a name typed since.
    pub fn kept_for(mut self, track: &Track) -> Self {
        if let Some(before) = track.file_said.as_deref().filter(|said| said.path == self.path) {
            for field in Field::ALL {
                if self.get(field).is_empty() {
                    *self.slot(field) = before.get(field).to_string();
                }
            }
        }
        self
    }
}

/// How long before a file still on the screen is looked at again.
const FRESH: Duration = Duration::from_secs(10);

type Wake = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

/// Looks at the files of the rows on screen, off the painting thread for the
/// reason `probe.rs` gives: a drive that has gone to sleep takes seconds to
/// answer.
pub struct Watcher {
    ask: Option<mpsc::Sender<Asked>>,
    answers: mpsc::Receiver<Answer>,
    /// When each file was last asked about, so that a row is not a question a
    /// frame.
    asked: HashMap<PathBuf, Instant>,
    wake: Wake,
    index: Option<mpsc::Receiver<Vec<(u32, Said)>>>,
    indexed: Option<usize>,
}

struct Asked {
    id: u32,
    path: PathBuf,
    known: Option<Stamp>,
    /// The collection does not know how long it plays for.
    unmeasured: bool,
}

/// What looking at one track's file found out.
pub struct Answer {
    pub id: u32,
    pub path: PathBuf,
    /// Its tags, where it has been written since they were last read.
    pub said: Option<Said>,
    /// How long its header says it is, where the collection did not know.
    pub secs: Option<f64>,
}

impl Default for Watcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Watcher {
    pub fn new() -> Self {
        let wake: Wake = Arc::default();
        let (ask, questions) = mpsc::channel::<Asked>();
        let (answer, answers) = mpsc::channel();
        let waking = wake.clone();
        let started = std::thread::Builder::new().name("rereading tags".into()).spawn(move || {
            // Files whose headers do not say how long they are, so that one
            // left on the screen is not opened again every few seconds.
            let mut silent: HashSet<(PathBuf, Stamp)> = HashSet::new();
            while let Ok(Asked { id, path, known, unmeasured }) = questions.recv() {
                let Ok(stamp) = Stamp::of(&path) else { continue };
                if !stamp.settled() || crate::missing::only_online(&path) {
                    continue;
                }
                let said = match Some(stamp) == known {
                    true => None,
                    false => Said::read(&path)
                        .map_err(|e| crate::debug!("rereading {}: {e:#}", path.display()))
                        .ok(),
                };
                let mut secs = None;
                // Scrolling past a file must not be what downloads it.
                if unmeasured && !silent.contains(&(path.clone(), stamp)) {
                    secs = booth_cli::audio::decode::header_secs(&path);
                    if secs.is_none() {
                        silent.insert((path.clone(), stamp));
                    }
                }
                if said.is_none() && secs.is_none() {
                    continue;
                }
                if answer.send(Answer { id, path, said, secs }).is_err() {
                    break;
                }
                if let Some(wake) = waking.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    wake();
                }
            }
        });
        let ask = match started {
            Ok(_) => Some(ask),
            Err(e) => {
                crate::error!("could not start rereading tags: {e}");
                None
            }
        };
        Self { ask, answers, asked: HashMap::new(), wake, index: None, indexed: None }
    }

    /// A sort or a filter needs ratings for rows that may never have been
    /// visible. Backfill legacy imports in batches on a separate worker so
    /// normal reads of the visible files still have priority.
    pub fn index_energy(&mut self, tracks: &[Track], needed: bool) {
        if !needed {
            self.indexed = None;
            return;
        }
        if self.index.is_some() || self.indexed == Some(tracks.len()) {
            return;
        }
        self.indexed = Some(tracks.len());
        let paths: Vec<_> = tracks
            .iter()
            .filter(|track| !track.path.as_os_str().is_empty())
            .map(|track| {
                let known = track
                    .file_said
                    .as_ref()
                    .filter(|s| s.path == track.path && s.energy_level.is_some())
                    .map(|s| s.stamp);
                (track.id, track.path.clone(), known)
            })
            .collect();
        if paths.is_empty() {
            return;
        }
        let (send, receive) = mpsc::channel();
        let waking = self.wake.clone();
        let started =
            std::thread::Builder::new().name("reading energy ratings".into()).spawn(move || {
                let wake = || {
                    if let Some(wake) = waking.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        wake();
                    }
                };
                for chunk in paths.chunks(256) {
                    let results = chunk
                        .iter()
                        .filter_map(|(id, path, known)| {
                            let stamp = Stamp::of(path).ok()?;
                            if Some(stamp) == *known
                                || !stamp.settled()
                                || crate::missing::only_online(path)
                            {
                                return None;
                            }
                            Some((*id, Said::read(path).ok()?))
                        })
                        .collect();
                    if send.send(results).is_err() {
                        return;
                    }
                    wake();
                }
                drop(send);
                wake();
            });
        match started {
            Ok(_) => self.index = Some(receive),
            Err(e) => crate::error!("could not start reading energy ratings: {e}"),
        }
    }

    pub fn indexing_energy(&self) -> bool {
        self.index.is_some()
    }

    pub fn energy_answers(&mut self) -> Vec<(u32, Said)> {
        let mut answers = Vec::new();
        while let Some(receiver) = &self.index {
            match receiver.try_recv() {
                Ok(batch) => answers.extend(batch),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => self.index = None,
            }
        }
        answers
    }

    pub fn wake_with(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake);
    }

    /// A row for this track is on the screen. Returns at once; anything its
    /// file says that is not already known turns up in [`Self::answers`].
    pub fn shown(&mut self, track: &Track) {
        if self.asked.get(&track.path).is_some_and(|at| at.elapsed() < FRESH) {
            return;
        }
        self.asked.insert(track.path.clone(), Instant::now());
        let known = track.file_said.as_deref().filter(|said| said.path == track.path);
        if let Some(ask) = &self.ask {
            let _ = ask.send(Asked {
                id: track.id,
                path: track.path.clone(),
                known: known
                    .filter(|said| said.key.is_some() && said.energy_level.is_some())
                    .map(|said| said.stamp),
                unmeasured: track.duration_secs <= 0.0,
            });
        }
    }

    pub fn answers(&self) -> Vec<Answer> {
        self.answers.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(artist: &str, genre: &str) -> Said {
        Said {
            path: "/music/a.flac".into(),
            artist: artist.into(),
            genre: genre.into(),
            ..Default::default()
        }
    }

    fn track(artist: &str, genre: &str, before: Option<Said>) -> Track {
        let mut track = Track::placeholder(1);
        track.path = "/music/a.flac".into();
        track.artist = artist.into();
        track.genre = genre.into();
        track.file_said = before.map(Box::new);
        track
    }

    #[test]
    fn a_dedicated_rating_wins_then_prefixes_then_booths_separate_measurement() {
        use crate::library::EnergyScale::{Booth, MixedInKey};
        let mut file = said("Batu", "Techno");
        file.title = "2A - 123 - 6 - Marrow".into();
        file.energy_level = Some(7);
        let mut record = track("Batu", "Techno", Some(file));
        record.title = "1A - 122 - 5 - Marrow".into();
        record.energy = 4;
        assert_eq!(MixedInKey.rating(&record), Some(7));
        assert_eq!(Booth.rating(&record), Some(4));
        assert_eq!(record.browser_title(), "Marrow");
        assert_eq!(record.title, "1A - 122 - 5 - Marrow");
        record.energy = 1;
        let json = serde_json::to_string(&record).unwrap();
        let mut record: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(MixedInKey.rating(&record), Some(7));
        record.file_said.as_mut().unwrap().energy_level = Some(11);
        assert_eq!(MixedInKey.rating(&record), Some(6));
        record.path = "/music/8A - 122 - 10 - Marrow.mp3".into();
        assert_eq!(MixedInKey.rating(&record), Some(5));
        record.title = "Marrow".into();
        assert_eq!(MixedInKey.rating(&record), Some(10));
        record.path = "/music/8A - 122 - 7813004_title.mp3".into();
        assert_eq!(MixedInKey.rating(&record), Some(2));
        record.energy = 0;
        assert_eq!(MixedInKey.rating(&record), None);
    }

    #[test]
    fn a_key_is_taken_once_and_not_put_back_over_a_later_one() {
        let now = Said { key: Some("10A".into()), ..said("Batu", "Techno") };
        let mut track = track("Batu", "Techno", Some(said("Batu", "Techno")));
        track.key = "3B".into();
        assert_eq!(now.new_key(&track), Some("10A"), "never asked for its key before");
        track.file_said = Some(Box::new(now.clone()));
        assert_eq!(now.new_key(&track), None, "said that already, and 3B is newer");
        let silent = Said { key: Some(String::new()), ..said("Batu", "Techno") };
        assert_eq!(silent.new_key(&track), None);
    }

    #[test]
    fn a_tag_the_file_has_changed_is_news() {
        let track = track("Batu", "Techno", Some(said("Batu", "Techno")));
        assert_eq!(said("Batu", "Dubstep").news(&track), [(Field::Genre, "Dubstep".into())]);
    }

    #[test]
    fn a_name_typed_in_booth_is_not_undone_by_a_file_that_never_changed_its_mind() {
        let track = track("Batu & Lurka", "Techno", Some(said("Batu", "Techno")));
        // The genre is what was retagged; the artist is as it always was.
        assert_eq!(said("Batu", "Dubstep").news(&track), [(Field::Genre, "Dubstep".into())]);
    }

    #[test]
    fn a_file_never_read_before_fills_blanks_and_replaces_nothing() {
        let track = track("Batu & Lurka", "", None);
        let now = said("Batu", "Techno");
        assert_eq!(now.news(&track), [(Field::Genre, "Techno".into())]);
        assert_eq!(now.against(&track).len(), 2, "and Update tags still has both to show");
    }

    #[test]
    fn what_another_file_said_is_not_what_this_one_said_before() {
        let elsewhere = Said { path: "/old/a.mp3".into(), ..said("Someone", "House") };
        assert!(said("Batu", "Techno").news(&track("Lurka", "Bass", Some(elsewhere))).is_empty());
    }

    #[test]
    fn a_tag_that_vanishes_and_comes_back_the_same_is_not_news() {
        let mut track = track("Batu & Lurka", "Techno", Some(said("Batu", "Techno")));
        let blank = said("", "");
        assert!(blank.news(&track).is_empty(), "a blank is no opinion");
        track.file_said = Some(Box::new(blank.kept_for(&track)));
        assert!(said("Batu", "Techno").news(&track).is_empty());
    }

    #[test]
    fn an_artist_that_is_only_the_folders_name_is_never_taken() {
        let now = Said { path: "/home/j/Downloads/a.flac".into(), ..said("Downloads", "") };
        let mut track = track("", "", None);
        track.path = now.path.clone();
        assert!(now.against(&track).is_empty());
    }
}
