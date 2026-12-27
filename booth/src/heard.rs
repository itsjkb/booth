//! What is heard, which is not what the deck has got to.
//!
//! Music is handed to the sound device a buffer at a time, and comes out of the
//! speaker a while after: 41 to 52 ms on a MacBook's own, and a fifth of a second
//! on some wireless headphones. A playhead that shows how far the handing over
//! has got crosses each line of the grid that long before the kick on it is
//! heard, and a cue put down by ear lands that long after the beat it was meant
//! for.
//!
//! So the callback leaves a [`Note`] of every buffer that says when the last of
//! it goes out, and what is heard is worked back from there.

use std::time::Duration;

use cpal::{OutputStreamTimestamp, StreamInstant};

use crate::player::Span;

/// A stretch played without a break, up to where playback has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// Where it started, in source frames.
    from: f64,
    before: Before,
}

/// What was played right before a run.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Before {
    /// Nothing that goes on into it: silence, or whatever was playing when
    /// somebody put playback here.
    Apart,
    /// The same track, up to here, with a jump from there that waited for its
    /// moment.
    UpTo(f64),
    /// The end of the loop that the run is another time round.
    Round(Span),
}

impl Run {
    /// Playback put somewhere, or started from where it stood.
    pub fn put(at: f64) -> Self {
        Self { from: at, before: Before::Apart }
    }

    /// A jump that waited, from where it left to where it landed.
    pub fn leapt(from: f64, to: f64) -> Self {
        Self { from: to, before: Before::UpTo(from) }
    }

    /// The run playback is in after `played` more frames, which took it from
    /// `was` to `now`: another one, if that was round the end of a loop.
    pub fn after(self, was: f64, played: f64, now: f64, looping: Option<Span>) -> Self {
        match looping {
            // Half a frame is more than all the steps can have been rounded by.
            Some(span) if was < span.end && now < was + played - 0.5 => {
                Self { from: span.start, before: Before::Round(span) }
            }
            _ => self,
        }
    }

    /// Where playback was `back` frames before it got to `position`, and
    /// whether it had set off from where it was put. A `back` under nought is
    /// after it got there, and it is taken to have gone straight on.
    fn earlier(self, position: f64, back: f64) -> (f64, bool) {
        let over = back - (position - self.from);
        if over <= 0.0 {
            return (position - back, true);
        }
        match self.before {
            // Where it was put, from the moment it is asked for: a playhead
            // that goes on for a while after a press looks like a missed press.
            Before::Apart => (self.from, false),
            Before::UpTo(end) => ((end - over).max(0.0), true),
            // As many times round as it takes. Half a beat is less than some
            // headphones are behind.
            Before::Round(span) => (span.end - over % (span.end - span.start), true),
        }
    }
}

/// What the callback leaves of the last buffer it filled.
#[derive(Clone, Copy, Debug)]
pub struct Note {
    /// Where playback got to with it, in source frames.
    pub position: f64,
    pub run: Run,
    /// When the last of it goes out, by the stream's clock. `None` until there
    /// has been one.
    pub gone_by: Option<StreamInstant>,
    /// How late cpal says the device is. Not used for how late it is, for which
    /// see [`goes_out`]: it changes when the sound goes to another device, which
    /// is when to ask [`on_its_way`] again.
    pub told: Duration,
}

impl Note {
    /// Playback put somewhere, with nothing of it handed over yet.
    pub fn put(at: f64) -> Self {
        Self { position: at, run: Run::put(at), gone_by: None, told: Duration::ZERO }
    }

    /// How much has been handed over and is still to be heard, in seconds, with
    /// each frame `on_its_way` for so long after it goes out.
    pub fn unheard(&self, now: StreamInstant, on_its_way: Duration) -> f64 {
        self.gone_by
            .map_or(0.0, |gone| (gone + on_its_way).saturating_duration_since(now).as_secs_f64())
    }

    /// What will be heard after `later` more source frames, with `unheard` of
    /// them on their way. Beside it, whether the sound of it will have begun:
    /// until then it stands where it was put.
    pub fn heard(&self, unheard: f64, later: f64) -> (f64, bool) {
        match unheard > 0.0 {
            true => self.run.earlier(self.position, unheard - later),
            // All of it has come out, or the device does not say when it does.
            false => (self.position, true),
        }
    }

    /// Where a deck that is stopped now is to stand: where it is heard, but not
    /// on the far side of a jump that has gone. Back there it would be out of the
    /// loop it was sent into, and the press that sent it would have been for
    /// nothing.
    pub fn stops(&self, unheard: f64) -> f64 {
        match self.run.before {
            Before::UpTo(_) => (self.position - unheard).max(self.run.from),
            Before::Apart | Before::Round(_) => self.heard(unheard, 0.0).0,
        }
    }
}

/// When the first frame of a buffer goes out.
///
/// On a Mac that is the time the buffer is stamped with, which cpal passes on as
/// the time of the callback. Its own figure for when the buffer is heard is not
/// used: it adds the buffer and the device's safety margin to a stamp that has
/// both in it already. Measured with buffers of 512 frames and a margin of 48,
/// which is 12.70 ms at 44.1 kHz, the stamp was 12.65 ms after the callback.
#[cfg(target_os = "macos")]
pub fn goes_out(stamp: OutputStreamTimestamp) -> StreamInstant {
    stamp.callback
}

/// When the first frame of a buffer goes out. Everywhere but on a Mac cpal asks
/// the device how late it is, and this is when the frame is heard.
#[cfg(not(target_os = "macos"))]
pub fn goes_out(stamp: OutputStreamTimestamp) -> StreamInstant {
    stamp.playback
}

/// How long a frame is on its way once it has gone out: what the device the
/// sound goes to says that it and its stream add.
///
/// The stream's is the one that counts on a MacBook's own speakers. They hold
/// everything back 27 ms to work on it, and cpal does not ask.
#[cfg(target_os = "macos")]
pub fn on_its_way() -> Duration {
    use objc2_core_audio::{
        kAudioDevicePropertyLatency, kAudioDevicePropertyNominalSampleRate,
        kAudioDevicePropertyStreams, kAudioHardwarePropertyDefaultOutputDevice,
        kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
        kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, kAudioStreamPropertyLatency,
        AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress,
    };
    use std::ptr::{null, NonNull};

    /// One thing the sound system says of one of its objects. Of a list, as
    /// much of it as fits.
    fn said<T: Copy + Default>(of: AudioObjectID, what: u32, scope: u32) -> Option<T> {
        let address = AudioObjectPropertyAddress {
            mSelector: what,
            mScope: scope,
            mElement: kAudioObjectPropertyElementMain,
        };
        let mut value = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        // SAFETY: every pointer is to something here that outlives the call, and
        // `size` is how much room there is at the last of them.
        let status = unsafe {
            AudioObjectGetPropertyData(
                of,
                NonNull::from(&address),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut value).cast(),
            )
        };
        (status == 0 && size > 0).then_some(value)
    }

    let secs = || {
        let global = kAudioObjectPropertyScopeGlobal;
        let system = kAudioObjectSystemObject as AudioObjectID;
        let device = said(system, kAudioHardwarePropertyDefaultOutputDevice, global)?;
        let rate: f64 = said(device, kAudioDevicePropertyNominalSampleRate, global)?;
        let out = kAudioObjectPropertyScopeOutput;
        let by_device: u32 = said(device, kAudioDevicePropertyLatency, out).unwrap_or(0);
        let by_stream: u32 = said(device, kAudioDevicePropertyStreams, out)
            .and_then(|stream| said(stream, kAudioStreamPropertyLatency, global))
            .unwrap_or(0);
        (rate > 0.0).then(|| f64::from(by_device + by_stream) / rate)
    };
    // Two seconds is no speaker, and a device that says nonsense is one that
    // says nothing.
    Duration::from_secs_f64(secs().filter(|secs| *secs < 2.0).unwrap_or(0.0))
}

/// How long a frame is on its way once it has gone out, which [`goes_out`] has
/// in it already.
#[cfg(not(target_os = "macos"))]
pub fn on_its_way() -> Duration {
    Duration::ZERO
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two seconds from the tenth, at a thousand frames each.
    const LOOP: Span = Span { start: 10_000.0, end: 12_000.0 };

    #[test]
    fn what_is_heard_is_as_far_back_as_has_still_to_come_out() {
        let note = Note { position: 5_000.0, ..Note::put(1_000.0) };
        assert_eq!(note.heard(41.0, 0.0), (4_959.0, true));
        assert_eq!(note.heard(0.0, 0.0), (5_000.0, true), "all of it has come out");
    }

    #[test]
    fn what_will_be_heard_in_a_moment_is_as_much_further_on() {
        let note = Note { position: 5_000.0, ..Note::put(1_000.0) };
        assert_eq!(note.heard(41.0, 33.0), (4_992.0, true));
        assert_eq!(note.heard(20.0, 33.0), (5_013.0, true), "past what has been handed over");
        assert_eq!(note.heard(0.0, 33.0), (5_000.0, true), "with nothing more on its way");
    }

    #[test]
    fn a_playhead_that_was_put_somewhere_waits_there_for_the_sound() {
        let put = Note::put(1_000.0);
        assert_eq!(put.heard(50.0, 0.0), (1_000.0, false), "with the old still coming out");
        let begun = Note { position: 1_020.0, ..put };
        assert_eq!(begun.heard(50.0, 0.0), (1_000.0, false), "and with the first of the new");
        let heard = Note { position: 1_060.0, ..put };
        assert_eq!(heard.heard(50.0, 0.0), (1_010.0, true));
    }

    #[test]
    fn a_loop_is_heard_to_its_end_before_it_is_heard_from_its_start() {
        let before = Run::put(9_000.0);
        assert_eq!(before.after(11_900.0, 90.0, 11_990.0, Some(LOOP)), before, "not yet round");
        let round = before.after(11_990.0, 30.0, 10_020.0, Some(LOOP));
        let note = Note { position: 10_020.0, run: round, ..Note::put(0.0) };
        assert_eq!(note.heard(50.0, 0.0), (11_970.0, true));
        assert_eq!(note.heard(15.0, 0.0), (10_005.0, true));
    }

    #[test]
    fn a_loop_shorter_than_the_sound_is_late_goes_round_as_often_as_it_takes() {
        let short = Span { start: 1_000.0, end: 1_060.0 };
        let run = Run::put(1_000.0).after(1_050.0, 30.0, 1_020.0, Some(short));
        let note = Note { position: 1_020.0, run, ..Note::put(0.0) };
        // A hundred back is the twenty of this time round, all sixty of the one
        // before, and twenty of the one before that.
        assert_eq!(note.heard(100.0, 0.0), (1_040.0, true));
    }

    #[test]
    fn the_end_of_a_track_is_not_the_end_of_a_loop() {
        let run = Run::put(0.0);
        // Stopped short by the end of the track, past a loop and with none.
        assert_eq!(run.after(12_500.0, 100.0, 12_520.0, Some(LOOP)), run);
        assert_eq!(run.after(12_500.0, 100.0, 12_520.0, None), run);
    }

    #[test]
    fn a_jump_that_waited_is_heard_going_when_it_goes() {
        let note =
            Note { position: 30_020.0, run: Run::leapt(8_000.0, 30_000.0), ..Note::put(0.0) };
        assert_eq!(note.heard(50.0, 0.0), (7_970.0, true), "still in the bar it leaves");
        assert_eq!(note.heard(20.0, 0.0), (30_000.0, true));
        assert_eq!(note.heard(5.0, 0.0), (30_015.0, true));
    }

    #[test]
    fn a_deck_stops_where_it_is_heard_but_never_back_past_a_jump() {
        let jumped = Run::leapt(8_000.0, 30_000.0);
        let note = Note { position: 30_020.0, run: jumped, ..Note::put(0.0) };
        assert_eq!(note.stops(50.0), 30_000.0, "gone, and not to be heard there yet");
        assert_eq!(note.stops(5.0), 30_015.0);
        // Round a loop there is no jump to undo: the end of it is in it as well.
        let round = Run::put(9_000.0).after(11_990.0, 30.0, 10_020.0, Some(LOOP));
        let note = Note { position: 10_020.0, run: round, ..Note::put(0.0) };
        assert_eq!(note.stops(50.0), 11_970.0);
        assert_eq!(Note::put(1_000.0).stops(50.0), 1_000.0);
    }

    #[test]
    fn nothing_is_still_to_be_heard_once_it_has_had_the_time() {
        let at = StreamInstant::from_millis;
        let late = Duration::from_millis(28);
        let note = Note { gone_by: Some(at(1_000)), ..Note::put(0.0) };
        assert!((note.unheard(at(980), late) - 0.048).abs() < 1e-9);
        assert_eq!(note.unheard(at(1_028), late), 0.0);
        assert_eq!(note.unheard(at(9_000), late), 0.0);
        assert_eq!(Note::put(0.0).unheard(at(5), late), 0.0, "nothing was handed over");
    }
}
