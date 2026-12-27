//! What a grid is for while a record is being worked on: where things land on
//! it, and when jumps happen.
//!
//! **Snap** is the where. A press on the waveform, a cue and a loop go to the
//! nearest line, because what is put down by eye is a few milliseconds out and
//! a cue a few milliseconds out stutters.
//!
//! **Quantize** is the when. A jump asked for while the record plays waits for
//! the moment that carries the beat on. It is what a player does with its
//! QUANTIZE lit: "the operation does not start immediately after you press the
//! button", because it is put in time with the beat first (CDJ-3000
//! Instruction Manual, page 85).
//!
//! A player has one button for the two. Here they are two, because somebody
//! preparing a record wants the one without the other: the playhead free to go
//! anywhere to look for a pickup, and the jump to it still in time.
//!
//! One [`Step`] says how far apart the lines are, for both.

use serde::{Deserialize, Serialize};

use crate::library::{Track, BEATS_PER_BAR};

/// How far apart the lines are that things are put on, and that jumps wait for.
///
/// A CDJ-3000 has the beat and its halves down to an eighth (page 74). The bar
/// is for here, where a cue is more often put on a phrase than on a beat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Bar,
    /// What a player comes set to.
    #[default]
    Beat,
    Half,
    Quarter,
    Eighth,
}

impl Step {
    pub const ALL: [Self; 5] = [Self::Bar, Self::Beat, Self::Half, Self::Quarter, Self::Eighth];

    /// How many of its lines there are to a beat.
    fn to_a_beat(self) -> f64 {
        match self {
            Self::Bar => 1.0 / BEATS_PER_BAR as f64,
            Self::Beat => 1.0,
            Self::Half => 2.0,
            Self::Quarter => 4.0,
            Self::Eighth => 8.0,
        }
    }

    /// How many parts it cuts a beat into, for the lines between the beats.
    pub fn parts(self) -> usize {
        self.to_a_beat().max(1.0) as usize
    }

    /// Its name in a menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::Bar => "Bar",
            Self::Beat => "Beat",
            Self::Half => "1/2 beat",
            Self::Quarter => "1/4 beat",
            Self::Eighth => "1/8 beat",
        }
    }

    /// And on the button that opens it, where there is room for a word.
    pub fn short(self) -> &'static str {
        match self {
            Self::Bar => "Bar",
            Self::Beat => "Beat",
            Self::Half => "1/2",
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
        }
    }

    /// And in a sentence, after "the nearest".
    pub fn named(self) -> &'static str {
        match self {
            Self::Bar => "bar line",
            Self::Beat => "beat",
            Self::Half => "half beat",
            Self::Quarter => "quarter beat",
            Self::Eighth => "eighth of a beat",
        }
    }
}

/// How late a press can be and still be taken for one on the line it missed, by
/// what is heard when it is made.
///
/// A hand is a few hundredths of a second either side of the beat it means. Made
/// to wait for the line after, a press on the late side would cost a whole beat,
/// which is something DJs hold against QUANTIZE on a player.
const LATE_MS: f64 = 45.0;

/// The most of a step that can be late, so that on lines close together a
/// press before one is not taken for a press after the last.
const LATE_OF_A_STEP: f64 = 0.25;

/// How far off a line counts as on it, in lines. The beats of a grid are kept to
/// the millisecond, so nothing is ever exactly on one.
const ON_IT: f64 = 1e-3;

/// How near half way between two lines is too near to say which was meant, as
/// a part of the way.
const NEITHER: std::ops::RangeInclusive<f64> = 0.4..=0.6;

/// Every beat of a track, in milliseconds, the first of them a bar line.
#[derive(Clone, Copy, Debug)]
enum Beats<'a> {
    /// One by one, as a grid that bends is kept.
    Kept(&'a [u32]),
    /// As a first one and how far apart they are, as an even one is.
    Even { first: f64, apart: f64, many: usize },
}

impl Beats<'_> {
    fn many(self) -> usize {
        match self {
            Self::Kept(beats) => beats.len(),
            Self::Even { many, .. } => many,
        }
    }

    fn at(self, beat: usize) -> f64 {
        match self {
            Self::Kept(beats) => f64::from(beats[beat]),
            // To the millisecond, which is how the window lays them out.
            Self::Even { first, apart, .. } => (first + beat as f64 * apart).round(),
        }
    }

    /// The last beat at or before a moment, or the first of all.
    fn last_by(self, ms: f64) -> usize {
        match self {
            Self::Kept(beats) => {
                beats.partition_point(|beat| f64::from(*beat) <= ms).saturating_sub(1)
            }
            Self::Even { first, apart, many } => {
                let near = (((ms - first) / apart).max(0.0) as usize).min(many - 1);
                // The rounding can take a beat to the other side of the moment.
                if near + 1 < many && self.at(near + 1) <= ms {
                    near + 1
                } else if near > 0 && self.at(near) > ms {
                    near - 1
                } else {
                    near
                }
            }
        }
    }
}

/// The lines of one track's grid.
#[derive(Clone, Copy, Debug)]
pub struct Lines<'a> {
    beats: Beats<'a>,
    to_a_beat: f64,
}

/// When a jump happens, and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jump {
    /// How much is played before it, in milliseconds. Nought is at once.
    pub wait_ms: f64,
    pub to_ms: f64,
}

/// Where something already on a track belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belongs {
    /// On the line it is on.
    Here,
    /// On this one.
    At(u32),
    /// Too near half way between two to say on which.
    Neither,
}

impl<'a> Lines<'a> {
    /// `None` for a track with no grid, which has no lines.
    pub fn new(beats: &'a [u32], step: Step) -> Option<Self> {
        Self::on(Beats::Kept(beats), step)
    }

    /// The same for a track, without its beats being laid out first. There are a
    /// thousand to a record, and a window that says how many tracks have a cue
    /// off the grid asks it of every one of them, every time it is drawn.
    pub fn of(track: &'a Track, step: Step) -> Option<Self> {
        if !track.has_grid || track.bpm <= 0.0 || track.duration_secs <= 0.0 {
            return None;
        }
        if !track.beat_ms.is_empty() {
            return Self::new(&track.beat_ms, step);
        }
        let apart = 60_000.0 / track.bpm;
        let first = f64::from(crate::grid::first_beat(track)) % (apart * BEATS_PER_BAR as f64);
        let many = ((track.duration_secs * 1000.0 - first) / apart).floor().max(0.0) as usize;
        Self::on(Beats::Even { first, apart, many }, step)
    }

    fn on(beats: Beats<'a>, step: Step) -> Option<Self> {
        (beats.many() >= 2).then(|| Self { beats, to_a_beat: step.to_a_beat() })
    }

    /// The two beats a moment is between, by the place of the first. Before the
    /// first beat and after the last the grid carries on as it was going.
    fn between(&self, first: usize) -> (f64, f64) {
        (self.beats.at(first), self.beats.at(first + 1))
    }

    /// Where a moment is, counted in lines from the first: 3.25 is a quarter of
    /// the way from the fourth to the fifth.
    fn count(&self, ms: f64) -> f64 {
        let first = self.beats.last_by(ms).min(self.beats.many() - 2);
        let (from, to) = self.between(first);
        (first as f64 + (ms - from) / (to - from).max(1.0)) * self.to_a_beat
    }

    /// The other way round: the moment that is so many lines from the first.
    fn moment(&self, count: f64) -> f64 {
        let beat = count / self.to_a_beat;
        let first = (beat.max(0.0) as usize).min(self.beats.many() - 2);
        let (from, to) = self.between(first);
        from + (beat - first as f64) * (to - from)
    }

    /// The line nearest a moment.
    ///
    /// Always one that is in the track. The grid is carried on past both ends of
    /// itself, because it starts with a bar and a track need not, and there can
    /// be three good beats before that bar; but not past the start of the file,
    /// nor past its end, which a moment in it cannot be after.
    pub fn nearest(&self, ms: u32) -> u32 {
        let at = f64::from(ms);
        let mut line = self.count(at).round();
        if self.moment(line) < 0.0 {
            line += 1.0;
        }
        let last = self.beats.at(self.beats.many() - 1);
        if self.moment(line) > at.max(last) {
            line -= 1.0;
        }
        self.moment(line).round().max(0.0) as u32
    }

    /// Where something that is at `ms` belongs.
    pub fn belongs(&self, ms: u32) -> Belongs {
        let line = self.nearest(ms);
        let part = self.count(f64::from(ms)).rem_euclid(1.0);
        match line.abs_diff(ms) {
            // To the millisecond, which is as near as either is kept.
            0 | 1 => Belongs::Here,
            _ if NEITHER.contains(&part) => Belongs::Neither,
            _ => Belongs::At(line),
        }
    }

    /// When to jump to `to_ms`, asked for with the record played as far as
    /// `now_ms` and the last `unheard_ms` of that still to come out of the
    /// speaker.
    ///
    /// At the next moment that is the same way between two lines as the place
    /// it goes, so that the beat carries straight on. For a cue on a line that
    /// is the next line. For one put a little before a line, on a pickup, it is
    /// as much before the next one, and the line the pickup leads to comes when
    /// the record's own would have.
    ///
    /// A press that is only just late jumps at once, and as far past the place as
    /// it is late, which is in time all the same: see [`LATE_MS`]. Late is by the
    /// music as it was heard, because that is what was pressed along to. By the
    /// deck a press right on the beat is 41 to 52 ms past it on a laptop's own
    /// speakers, through nobody's fault.
    ///
    /// In a loop the next such moment can be past its end, where playback will
    /// never get to, so it is looked for again from the start. A loop too short
    /// to have one in it is left at its end, which is the only line it has.
    pub fn jump(
        &self,
        now_ms: f64,
        unheard_ms: f64,
        to_ms: f64,
        looping: Option<(f64, f64)>,
    ) -> Jump {
        let part = self.count(to_ms).rem_euclid(1.0);
        let next = |ms: f64| self.moment((self.count(ms) - part - ON_IT).ceil() + part);

        let step_ms = self.moment(self.count(now_ms) + 1.0) - now_ms;
        let from = next(now_ms - unheard_ms - LATE_MS.min(step_ms * LATE_OF_A_STEP));
        if from <= now_ms {
            return Jump { wait_ms: 0.0, to_ms: to_ms + (now_ms - from) };
        }
        let wait_ms = match looping.filter(|(start, end)| *start <= now_ms && *end <= from) {
            Some((start, end)) if now_ms < end => {
                let again = next(start);
                end - now_ms + if again < end { (again - start).max(0.0) } else { 0.0 }
            }
            _ => from - now_ms,
        };
        Jump { wait_ms, to_ms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 120 BPM from 1,000 ms: a beat every half second, a bar every two.
    fn beats() -> Vec<u32> {
        (0..64).map(|beat| 1_000 + beat * 500).collect()
    }

    fn lines(beats: &[u32], step: Step) -> Lines<'_> {
        Lines::new(beats, step).unwrap()
    }

    #[test]
    fn a_press_goes_to_the_nearest_line_of_the_step_asked_for() {
        let beats = beats();
        for (step, at) in [
            (Step::Bar, 5_000),
            (Step::Beat, 4_000),
            (Step::Half, 4_250),
            (Step::Quarter, 4_250),
            (Step::Eighth, 4_188),
        ] {
            assert_eq!(lines(&beats, step).nearest(4_200), at, "{step:?}");
        }
    }

    #[test]
    fn a_line_already_landed_on_is_landed_on_again() {
        // At 128 BPM no beat is a whole number of milliseconds, and pressing
        // where a cue was put must not walk it along the record.
        let beats: Vec<u32> =
            (0..400).map(|beat| (137.0 + f64::from(beat) * 468.75).round() as u32).collect();
        for step in Step::ALL {
            let lines = lines(&beats, step);
            for at in (0..150_000).step_by(97) {
                let line = lines.nearest(at);
                assert_eq!(lines.nearest(line), line, "{step:?} at {at}");
                assert_eq!(lines.belongs(line), Belongs::Here, "{step:?} at {at}");
            }
        }
    }

    #[test]
    fn the_beats_before_the_first_bar_are_lines_too_and_nothing_before_the_file_is() {
        let beats = beats();
        assert_eq!(lines(&beats, Step::Beat).nearest(520), 500);
        assert_eq!(lines(&beats, Step::Beat).nearest(30), 0);
        assert_eq!(
            lines(&beats, Step::Bar).nearest(30),
            1_000,
            "the bar before is not in the file"
        );
        let late: Vec<u32> = (0..64).map(|beat| 1_300 + beat * 500).collect();
        assert_eq!(lines(&late, Step::Beat).nearest(20), 300, "and nor is the beat at -200");
    }

    #[test]
    fn a_press_after_the_last_beat_is_not_sent_past_the_end_of_the_track() {
        let beats = beats();
        let last = *beats.last().unwrap();
        // The nearest is the beat after the last, which this cannot say is there.
        assert_eq!(lines(&beats, Step::Beat).nearest(last + 400), last);
        assert_eq!(lines(&beats, Step::Beat).nearest(last + 600), last + 500);
        assert_eq!(lines(&beats, Step::Half).nearest(last + 260), last + 250);
    }

    #[test]
    fn a_grid_that_bends_is_followed_where_it_goes() {
        // A record slowing down: every beat ten milliseconds longer.
        let mut at = 0;
        let beats: Vec<u32> = (0..40)
            .map(|beat| {
                let here = at;
                at += 400 + beat * 10;
                here
            })
            .collect();
        let half = lines(&beats, Step::Half);
        for pair in beats.windows(2) {
            assert_eq!(half.nearest(pair[0] + 9), pair[0]);
            let middle = (pair[0] + pair[1]) / 2;
            assert!(half.nearest(middle + 9).abs_diff(middle) <= 1, "between {pair:?}");
        }
    }

    #[test]
    fn a_track_with_no_grid_has_no_lines() {
        assert!(Lines::new(&[], Step::Beat).is_none());
        assert!(Lines::new(&[1_000], Step::Beat).is_none());
        assert!(Lines::of(&Track::placeholder(1), Step::Beat).is_none());
    }

    #[test]
    fn the_lines_of_a_track_are_the_same_whether_or_not_its_beats_are_laid_out() {
        let mut track = Track::placeholder(1);
        track.has_grid = true;
        track.duration_secs = 200.0;
        for (bpm, first) in [(128.0, 137), (174.03, 4_321), (99.97, 0)] {
            track.bpm = bpm;
            track.downbeat_ms = Some(first);
            let apart = 60_000.0 / bpm;
            let start = f64::from(first) % (apart * 4.0);
            let laid: Vec<u32> = (0..)
                .map(|beat| start + f64::from(beat) * apart)
                .take_while(|beat| *beat <= 200_000.0 - apart)
                .map(|beat| beat.round() as u32)
                .collect();
            for step in Step::ALL {
                let (of, new) = (Lines::of(&track, step).unwrap(), lines(&laid, step));
                for at in (0..200_000).step_by(37) {
                    assert_eq!(of.nearest(at), new.nearest(at), "{bpm} {step:?} at {at}");
                    assert_eq!(of.belongs(at), new.belongs(at), "{bpm} {step:?} at {at}");
                }
            }
        }
        // And one that bends has the beats it was given.
        track.beat_ms = vec![100, 600, 1_150];
        assert_eq!(Lines::of(&track, Step::Beat).unwrap().nearest(1_000), 1_150);
    }

    #[test]
    fn a_cue_goes_to_its_line_unless_it_is_half_way_between_two() {
        let beats = beats();
        let bar = lines(&beats, Step::Bar);
        assert_eq!(bar.belongs(5_000), Belongs::Here);
        assert_eq!(bar.belongs(5_001), Belongs::Here, "as near as either is kept");
        assert_eq!(bar.belongs(5_500), Belongs::At(5_000), "a beat late");
        assert_eq!(bar.belongs(6_500), Belongs::At(7_000), "a beat early");
        assert_eq!(bar.belongs(6_000), Belongs::Neither, "two of either");
        let beat = lines(&beats, Step::Beat);
        assert_eq!(beat.belongs(5_051), Belongs::At(5_000));
        assert_eq!(beat.belongs(5_249), Belongs::Neither);
    }

    #[test]
    fn a_jump_to_a_line_happens_on_the_next_one() {
        let beats = beats();
        let beat = lines(&beats, Step::Beat);
        assert_eq!(beat.jump(4_300.0, 0.0, 9_000.0, None), Jump { wait_ms: 200.0, to_ms: 9_000.0 });
        // And in a bar's time where bars are what is asked for.
        let bar = lines(&beats, Step::Bar);
        assert_eq!(bar.jump(4_300.0, 0.0, 9_000.0, None), Jump { wait_ms: 700.0, to_ms: 9_000.0 });
    }

    /// Where the beat is after a jump, against where it would have been without
    /// it: how far apart the two are, in milliseconds round the beat.
    fn slip(lines: Lines<'_>, now: f64, jump: Jump) -> f64 {
        let without = lines.count(now + jump.wait_ms) / lines.to_a_beat;
        let with = lines.count(jump.to_ms) / lines.to_a_beat;
        let apart = (with - without).rem_euclid(1.0);
        apart.min(1.0 - apart) * 500.0
    }

    #[test]
    fn the_beat_carries_on_through_a_jump_whenever_it_is_pressed_and_wherever_it_goes() {
        let beats = beats();
        for step in [Step::Bar, Step::Beat] {
            let lines = lines(&beats, step);
            // On a line, a pickup before one, and just behind one.
            for to in [9_000.0, 8_955.0, 9_030.0, 8_750.0] {
                for now in (3_000..5_000).step_by(7) {
                    let now = f64::from(now);
                    let jump = lines.jump(now, 0.0, to, None);
                    assert!(slip(lines, now, jump) < 1.0, "{step:?} {now} -> {to}: {jump:?}");
                    let longest = if step == Step::Bar { 2_000.0 } else { 500.0 };
                    assert!((0.0..=longest).contains(&jump.wait_ms), "{jump:?}");
                }
            }
        }
    }

    #[test]
    fn a_press_just_after_the_line_goes_at_once_and_is_still_in_time() {
        let beats = beats();
        let beat = lines(&beats, Step::Beat);
        assert_eq!(beat.jump(4_030.0, 0.0, 9_000.0, None), Jump { wait_ms: 0.0, to_ms: 9_030.0 });
        assert_eq!(beat.jump(4_000.0, 0.0, 9_000.0, None), Jump { wait_ms: 0.0, to_ms: 9_000.0 });
        let missed = beat.jump(4_060.0, 0.0, 9_000.0, None);
        assert_eq!(missed, Jump { wait_ms: 440.0, to_ms: 9_000.0 }, "too late to be meant for it");
        // An eighth of a beat is 62.5 ms here, and 30 before one is not 30 late.
        let eighth = lines(&beats, Step::Eighth);
        assert_eq!(
            eighth.jump(4_032.5, 0.0, 9_000.0, None),
            Jump { wait_ms: 30.0, to_ms: 9_000.0 }
        );
    }

    #[test]
    fn late_is_by_what_was_heard_and_not_by_how_far_the_deck_had_got() {
        let beats = beats();
        let beat = lines(&beats, Step::Beat);
        // Right on the beat at 4,000 as it is heard, and 41, 52 and 240 ms past
        // it as the deck has it: a laptop at its best and worst, and headphones.
        for unheard in [41.0, 52.0, 240.0] {
            let pressed = beat.jump(4_000.0 + unheard, unheard, 9_000.0, None);
            assert_eq!(pressed, Jump { wait_ms: 0.0, to_ms: 9_000.0 + unheard });
        }
        // A tenth of a second after it is still too late to have been meant for
        // it, and one that has not come yet is waited for.
        let missed = beat.jump(4_150.0, 50.0, 9_000.0, None);
        assert_eq!(missed, Jump { wait_ms: 350.0, to_ms: 9_000.0 });
        let early = beat.jump(4_480.0, 50.0, 9_000.0, None);
        assert_eq!(early, Jump { wait_ms: 20.0, to_ms: 9_000.0 });
    }

    #[test]
    fn a_jump_out_of_a_loop_is_waited_for_inside_it() {
        let beats = beats();
        let beat = lines(&beats, Step::Beat);
        // Four beats from 3,000, and in the last of them: its end is the line.
        let four = Some((3_000.0, 5_000.0));
        assert_eq!(beat.jump(4_700.0, 0.0, 9_000.0, four), Jump { wait_ms: 300.0, to_ms: 9_000.0 });
        // A pickup 100 ms before a line. The next such place is past the end of
        // the loop, and the one after its start is 400 ms in.
        let next = beat.jump(4_950.0, 0.0, 8_900.0, four);
        assert!((next.wait_ms - (50.0 + 400.0)).abs() < 1e-6, "{next:?}");
        // A loop of half a beat, with bars to be waited for: it has none in it.
        let bar = lines(&beats, Step::Bar);
        let short = Some((3_500.0, 3_750.0));
        assert_eq!(bar.jump(3_600.0, 0.0, 9_000.0, short), Jump { wait_ms: 150.0, to_ms: 9_000.0 });
        // Not in it yet, or past it: it has no say.
        let ahead = Some((4_500.0, 4_600.0));
        assert_eq!(beat.jump(4_300.0, 0.0, 9_000.0, ahead).wait_ms, 200.0);
        let behind = Some((3_000.0, 4_000.0));
        assert_eq!(beat.jump(4_300.0, 0.0, 9_000.0, behind).wait_ms, 200.0);
    }
}
