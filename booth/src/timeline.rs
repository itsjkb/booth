//! Where the time on a track is counted from, and bringing an older collection
//! round to it.
//!
//! It is counted from where a player starts playing the file. That is not where
//! the sound starts: see [`lead_in`]. rekordbox counts from there and so do the
//! players, so a number here can go on a drive, or come off one, as it is.
//!
//! What was measured here used to be counted from the sound instead, 25 or
//! 51 ms later on nearly every MP3, while a grid taken from rekordbox went on
//! being counted from where rekordbox does. One track then had two clocks. The
//! grid was drawn a twentieth of a second after the kicks, the cues of an
//! analysis sat that far off its lines, and on a CDJ they came in that far
//! ahead of the beat.
//!
//! So a collection from then is brought round, once, a track at a time. What
//! was measured here moves by the [`Lead`] of its file, which keeps it exactly
//! where it was in the sound. What came from rekordbox was right and stays.
//!
//! [`Lead`]: booth_cli::audio::decode::Lead

use std::path::Path;

use booth_cli::audio::decode::lead_in;

use crate::library::{CueMark, Library, Track, BEATS_PER_BAR};
use crate::versions::{self, Parts, Version};

/// A shift smaller than this is not one anybody hears or a player stores.
pub const STILL_MS: f64 = 1.0;

/// How far off a line a position can be and still have been put on it. Lines
/// fall between milliseconds and positions do not.
const ON_IT_MS: f64 = 1.5;

/// Which of the things placed in time on a track are to move.
struct Moving {
    grid: bool,
    phrases: bool,
    /// One for each cue, in the order the track has them.
    cues: Vec<bool>,
    /// What can only have been put on the sound itself: the words, and the
    /// beats somebody marked.
    heard: bool,
    /// How long the track is, which is where it ends.
    length: bool,
}

/// Move everything placed in time on a track. Not its length: this is for a
/// file with the same music further along in it, and the length is that file's.
pub fn shift(track: &mut Track, later_ms: f64) {
    let cues = vec![true; track.cues.len()];
    let all = Moving { grid: true, phrases: true, cues, heard: true, length: false };
    shift_these(track, later_ms, &all);
}

fn shift_these(track: &mut Track, later_ms: f64, moving: &Moving) {
    if later_ms.abs() < STILL_MS {
        return;
    }
    let moved = |ms: &mut u32| *ms = (f64::from(*ms) + later_ms).round().max(0.0) as u32;
    if moving.grid {
        track.beat_ms.iter_mut().for_each(moved);
        if let Some(downbeat) = &mut track.downbeat_ms {
            let at = f64::from(*downbeat) + later_ms;
            // Every downbeat of an even grid says the same, so one that would
            // come before the track starts is the next one along. Held at the
            // start, as a cue is, it would take the whole grid off the beat.
            let bar = 60_000.0 / track.bpm.max(1.0) * BEATS_PER_BAR as f64;
            *downbeat = if at < 0.0 { at.rem_euclid(bar) } else { at }.round() as u32;
        }
    }
    if moving.phrases {
        for phrase in &mut track.phrases {
            moved(&mut phrase.start_ms);
            moved(&mut phrase.end_ms);
        }
    }
    for (cue, _) in track.cues.iter_mut().zip(&moving.cues).filter(|(_, moves)| **moves) {
        moved(&mut cue.time_ms);
        cue.loop_end_ms.iter_mut().for_each(moved);
    }
    if moving.heard {
        track.beat_marks.iter_mut().for_each(moved);
        for line in &mut track.lyrics {
            moved(&mut line.start_ms);
            moved(&mut line.end_ms);
        }
        track.refrains.iter_mut().flat_map(|refrain| &mut refrain.at).for_each(moved);
        for (start, end) in &mut track.sounds {
            moved(start);
            moved(end);
        }
    }
    if moving.length {
        track.duration_secs += later_ms / 1000.0;
    }
}

/// The lines of a grid, to ask whether something was put on one.
struct Lines {
    first_ms: f64,
    beat: f64,
    /// Every beat, for a grid that bends.
    bent: Vec<u32>,
}

impl Lines {
    fn of(version: &Version) -> Option<Self> {
        (version.has_grid && version.bpm > 0.0).then(|| Self {
            first_ms: f64::from(version.first_beat_ms),
            beat: 60_000.0 / version.bpm,
            bent: version.beat_ms.clone(),
        })
    }

    fn holds(&self, at_ms: u32) -> bool {
        let off = match self.bent.is_empty() {
            true => {
                let past = (f64::from(at_ms) - self.first_ms).rem_euclid(self.beat);
                past.min(self.beat - past)
            }
            false => {
                let next = self.bent.partition_point(|beat| *beat < at_ms);
                let near = &self.bent[next.saturating_sub(1)..(next + 1).min(self.bent.len())];
                near.iter().map(|beat| f64::from(beat.abs_diff(at_ms))).fold(f64::MAX, f64::min)
            }
        };
        off <= ON_IT_MS
    }
}

/// What on a track was counted from its sound.
///
/// `imported` is the track as it was before anything was done to it here,
/// where that was kept. It is what tells a grid rekordbox gave from the same
/// grid slid by hand since, which was slid onto the sound as it was drawn.
fn counted_from_the_sound(track: &Track, imported: Option<&Version>) -> Moving {
    let kept = track.from_rekordbox;
    let now = Version::of(track, None);
    let theirs = match kept.grid {
        true => Lines::of(imported.filter(|was| was.has_grid).unwrap_or(&now)),
        false => None,
    };
    let here = Lines::of(&now);
    let on = |lines: &Option<Lines>, at_ms| lines.as_ref().is_some_and(|it| it.holds(at_ms));

    // Everything put down by hand went onto the nearest line, so the line it
    // is on says which clock it was put down by. Only a cue on neither has to
    // be guessed at: rekordbox's, where it gave any, and otherwise somebody's
    // here with no grid to put it on.
    let cue = |cue: &CueMark| {
        !cue.yours || (!on(&theirs, cue.time_ms) && (on(&here, cue.time_ms) || !kept.cues))
    };
    Moving {
        grid: track.has_grid && !on(&theirs, now.first_beat_ms),
        phrases: !kept.phrases,
        cues: track.cues.iter().map(cue).collect(),
        heard: true,
        // Only what an analysis measured, which is to the sample. Before one
        // it is what rekordbox or the file's header says, and rekordbox says
        // whole seconds.
        length: track.analyzed,
    }
}

impl Moving {
    fn anything(&self, track: &Track) -> bool {
        self.grid
            || self.length
            || (self.phrases && !track.phrases.is_empty())
            || self.cues.contains(&true)
            || (self.heard
                && !(track.lyrics.is_empty()
                    && track.sounds.is_empty()
                    && track.beat_marks.is_empty()))
    }
}

/// Bring one track round, if it has not been. Returns whether anything on it
/// moved.
///
/// One whose file cannot be read now is left for the next time: how far to
/// move it is in the file.
pub fn bring_round(track: &mut Track, history: &Path) -> bool {
    if track.players_clock {
        return false;
    }
    let first = versions::first(history, track);
    let moving = counted_from_the_sound(track, first.as_ref());
    let mut moved = false;
    if moving.anything(track) {
        if !track.path.exists() {
            return false;
        }
        let lead_ms = lead_in(&track.path).ms();
        moved = lead_ms >= STILL_MS;
        shift_these(track, lead_ms, &moving);
    }
    track.players_clock = true;
    moved
}

/// Bring a collection round as it is opened, and say how many tracks moved.
///
/// The file it was read from is copied beside itself first, once and only when
/// there is something to move, so that what it said is still there to be gone
/// back to.
pub fn bring_all_round(library: &mut Library, at: &Path) -> usize {
    let history = versions::folder(at);
    let mut brought = library.tracks.clone();
    let moved = brought.iter_mut().filter_map(|track| bring_round(track, &history).then_some(()));
    let moved = moved.count();
    if moved > 0 {
        let copy = at.with_file_name("library-before-players-clock.json");
        if !copy.exists() {
            if let Err(e) = std::fs::copy(at, &copy) {
                crate::warn!("the collection stays as it was: no copy of it could be made: {e}");
                return 0;
            }
        }
        crate::info!(
            "{} counted from where the players do; the collection as it was is in {}",
            crate::library::plural(moved, "track"),
            copy.display()
        );
    }
    library.tracks = brought;
    moved
}

/// An older version of a track, as it is counted now.
pub fn version_now(was: &Version, track: &Track, first: Option<&Version>) -> Version {
    if was.players_clock {
        return was.clone();
    }
    let mut then = track.clone();
    then.players_clock = false;
    was.put_back(&mut then, Parts::ALL);
    let moving = counted_from_the_sound(&then, first);
    shift_these(&mut then, lead_in(&track.path).ms(), &moving);
    then.players_clock = true;
    Version { grid_confidence: was.grid_confidence, ..Version::of(&then, was.at) }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use booth_cli::audio::encode::{write_file, Codec, EncodeOptions};
    use booth_cli::audio::Audio;

    use super::*;
    use crate::library::{Kept, Lyric, Phrase};

    /// What an mp3 made here has in front of its sound, to the millisecond.
    const LEAD_MS: u32 = 51;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("booth-timeline-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// A short file, as the track it might be: 120 BPM, with rekordbox's
        /// grid from 100 ms in.
        fn track(&self, name: &str) -> Track {
            let path = self.0.join(name);
            let codec = if name.ends_with(".mp3") { Codec::Mp3 } else { Codec::Wav };
            let audio = Audio::new(44_100, vec![vec![0.1; 44_100]; 2]).unwrap();
            write_file(&path, &audio, codec, &EncodeOptions::default()).unwrap();
            let mut library = Library::new();
            let id = library.add(&path);
            let mut track = library.get(id).unwrap().clone();
            track.bpm = 120.0;
            track.has_grid = true;
            track.downbeat_ms = Some(100);
            track.duration_secs = 300.0;
            track.from_rekordbox = Kept { grid: true, phrases: true, ..Kept::default() };
            track.phrases = vec![Phrase { start_ms: 100, end_ms: 16_100, kind: "intro".into() }];
            track.players_clock = false;
            track
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cue(letter: u8, time_ms: u32, yours: bool) -> CueMark {
        CueMark {
            letter,
            time_ms,
            label: String::new(),
            color: [0, 0, 0],
            loop_end_ms: None,
            yours,
        }
    }

    fn times(track: &Track) -> Vec<u32> {
        track.cues.iter().map(|cue| cue.time_ms).collect()
    }

    #[test]
    fn the_cues_measured_here_come_onto_rekordboxs_lines_and_its_grid_stays() {
        let scratch = Scratch::new("onto");
        let mut track = scratch.track("a.mp3");
        // Both on a beat of the sound, which was 51 ms ahead of the line.
        track.cues = vec![cue(0, 2_049, false), cue(1, 16_049, false)];
        track.cues[1].loop_end_ms = Some(20_049);
        assert!(bring_round(&mut track, &scratch.0));
        assert_eq!(times(&track), [2_100, 16_100]);
        assert_eq!(track.cues[1].loop_end_ms, Some(20_100));
        assert_eq!(track.downbeat_ms, Some(100));
        assert_eq!(track.phrases[0].end_ms, 16_100, "its phrases were on its grid already");
        assert!(track.players_clock);
        assert!(!bring_round(&mut track, &scratch.0), "once");
        assert_eq!(times(&track), [2_100, 16_100]);
    }

    #[test]
    fn a_cue_put_on_one_of_rekordboxs_lines_by_hand_is_where_it_should_be() {
        let scratch = Scratch::new("by-hand");
        let mut track = scratch.track("a.mp3");
        track.cues = vec![cue(1, 4_100, true), cue(2, 8_049, false)];
        assert!(bring_round(&mut track, &scratch.0));
        assert_eq!(times(&track), [4_100, 8_100]);
    }

    #[test]
    fn a_grid_slid_here_onto_the_sound_stays_on_the_sound() {
        let scratch = Scratch::new("slid");
        let mut library = Library::new();
        let mut track = scratch.track("a.mp3");
        track.cues = vec![cue(1, 4_100, true)];
        library.tracks = vec![track.clone()];
        let at = scratch.0.join("library.json");
        let mut seen = versions::Seen::of(&library);
        // Slid by eye onto kicks drawn 51 ms ahead of it, a cue put on it
        // after that, and the beat that was marked to do it by.
        library.tracks[0].downbeat_ms = Some(49);
        library.tracks[0].beat_marks = vec![49];
        library.tracks[0].cues.push(cue(2, 8_049, true));
        assert!(seen.keep_changes(&library, &versions::folder(&at)).is_none());

        let track = &mut library.tracks[0];
        assert!(bring_round(track, &versions::folder(&at)));
        assert_eq!(track.downbeat_ms, Some(100), "back on the line rekordbox had");
        assert_eq!(track.beat_marks, [100]);
        assert_eq!(times(track), [4_100, 8_100], "the first was on rekordbox's line all along");
    }

    #[test]
    fn what_was_all_measured_here_moves_together() {
        let scratch = Scratch::new("together");
        let mut track = scratch.track("a.mp3");
        track.from_rekordbox = Kept::default();
        track.cues = vec![cue(0, 100, false), cue(1, 4_100, true)];
        track.lyrics = vec![Lyric { start_ms: 5_000, end_ms: 6_000, text: "hold me".into() }];
        track.sounds = vec![(5_000, 6_000)];
        assert!(bring_round(&mut track, &scratch.0));
        assert_eq!(track.downbeat_ms, Some(100 + LEAD_MS));
        assert_eq!(times(&track), [100 + LEAD_MS, 4_100 + LEAD_MS]);
        assert_eq!(track.phrases[0].start_ms, 100 + LEAD_MS);
        assert_eq!(track.lyrics[0].start_ms, 5_000 + LEAD_MS);
        assert_eq!(track.sounds, [(5_000 + LEAD_MS, 6_000 + LEAD_MS)]);
    }

    #[test]
    fn a_length_measured_here_takes_in_what_is_in_front_of_the_sound() {
        let scratch = Scratch::new("length");
        for (analyzed, secs) in [(true, 300.051), (false, 300.0)] {
            let mut track = scratch.track("a.mp3");
            (track.analyzed, track.cues) = (analyzed, vec![cue(1, 4_049, false)]);
            assert!(bring_round(&mut track, &scratch.0));
            assert_eq!(times(&track), [4_100]);
            let off = (track.duration_secs - secs).abs();
            assert!(off < 0.001, "{} where analysed is {analyzed}", track.duration_secs);
        }
    }

    #[test]
    fn a_track_with_nothing_measured_here_is_left_as_rekordbox_had_it() {
        let scratch = Scratch::new("untouched");
        let mut track = scratch.track("a.mp3");
        track.from_rekordbox.cues = true;
        track.cues = vec![cue(0, 100, true), cue(1, 4_317, true)];
        let was = track.clone();
        assert!(!bring_round(&mut track, &scratch.0));
        assert_eq!(times(&track), times(&was));
        assert_eq!(track.downbeat_ms, was.downbeat_ms);
        assert!(track.players_clock);
    }

    #[test]
    fn a_wav_starts_where_its_sound_does_and_nothing_moves() {
        let scratch = Scratch::new("wav");
        let mut track = scratch.track("a.wav");
        track.cues = vec![cue(1, 4_049, false)];
        assert!(!bring_round(&mut track, &scratch.0));
        assert_eq!(times(&track), [4_049]);
        assert!(track.players_clock);
    }

    #[test]
    fn a_file_out_of_reach_waits_until_it_can_be_read() {
        let scratch = Scratch::new("away");
        let mut track = scratch.track("a.mp3");
        track.cues = vec![cue(1, 4_049, false)];
        let (here, away) = (track.path.clone(), scratch.0.join("unplugged.mp3"));
        track.path = away;
        assert!(!bring_round(&mut track, &scratch.0));
        assert!(!track.players_clock, "or it would never be brought round");
        track.path = here;
        assert!(bring_round(&mut track, &scratch.0));
        assert_eq!(times(&track), [4_100]);
    }

    #[test]
    fn a_collection_is_brought_round_once_and_what_it_was_is_kept_beside_it() {
        let scratch = Scratch::new("collection");
        let at = scratch.0.join("library.json");
        let mut library = Library::new();
        let mut track = scratch.track("a.mp3");
        track.cues = vec![cue(1, 4_049, false)];
        library.tracks = vec![track];
        library.save(&at).unwrap();
        // A collection from before the mark says nothing of it.
        let mut old: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&at).unwrap()).unwrap();
        let marked = old["tracks"][0].as_object_mut().unwrap().remove("players_clock");
        assert_eq!(marked, Some(false.into()));
        let old = old.to_string();
        std::fs::write(&at, &old).unwrap();

        let mut opened = Library::load(&at).unwrap();
        assert_eq!(bring_all_round(&mut opened, &at), 1);
        assert_eq!(times(&opened.tracks[0]), [4_100]);
        let kept = scratch.0.join("library-before-players-clock.json");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), old);

        opened.save(&at).unwrap();
        let mut again = Library::load(&at).unwrap();
        assert_eq!(bring_all_round(&mut again, &at), 0);
        assert_eq!(times(&again.tracks[0]), [4_100]);
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), old, "the copy is of what it was");
    }

    #[test]
    fn an_older_version_put_back_comes_back_where_it_was_in_the_sound() {
        let scratch = Scratch::new("versions");
        let at = scratch.0.join("library.json");
        let mut library = Library::new();
        let mut track = scratch.track("a.mp3");
        track.cues = vec![cue(1, 4_049, false)];
        library.tracks = vec![track];
        let mut seen = versions::Seen::of(&library);
        library.tracks[0].cues[0].time_ms = 8_049;
        assert!(seen.keep_changes(&library, &versions::folder(&at)).is_none());
        assert!(bring_round(&mut library.tracks[0], &versions::folder(&at)));
        assert_eq!(times(&library.tracks[0]), [8_100]);

        let versions = versions::read(&versions::folder(&at), &library.tracks[0]).unwrap();
        let cues: Vec<u32> = versions.iter().map(|was| was.cues[0].time_ms).collect();
        assert_eq!(cues, [4_100, 8_100]);
        let now = Version::of(&library.tracks[0], None);
        let offered = versions::offered(&versions, &now, Parts::ALL);
        assert_eq!(offered.len(), 1, "the one the track holds is not offered as another");
    }

    #[test]
    fn a_downbeat_that_would_come_before_the_track_is_the_next_one_along() {
        let scratch = Scratch::new("downbeat");
        let mut track = scratch.track("a.wav");
        track.downbeat_ms = Some(20);
        track.cues = vec![cue(0, 20, false), cue(1, 4_020, false)];
        shift(&mut track, -51.0);
        assert_eq!(track.downbeat_ms, Some(2_000 - 31), "120 BPM has a bar every two seconds");
        assert_eq!(times(&track), [0, 3_969]);
    }
}
