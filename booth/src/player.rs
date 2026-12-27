// Modified by itsjkb on 27 December 2026. Changed from jwilkins/booth; see the git history.
//! Auditioning: one deck, enough to hear what is being prepped.
//!
//! This is not a performance player and is not trying to become one. It exists
//! because setting a cue by looking at a waveform is guesswork — the ear is the
//! instrument that says whether a cue is on the right beat — and because a
//! crate cannot be dug through in silence.
//!
//! The mixing is [`fill`], which is a pure function of a buffer, a sound and a
//! position. Everything about it that could be wrong — the resampling, the
//! channel mapping, running off the end — is tested without opening a device,
//! because a test that needs a sound card is a test that does not run.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use booth_cli::audio::Audio;

/// Decoded audio, interleaved, ready to be fed to a device.
///
/// Interleaved rather than planar because that is what an output buffer wants,
/// and the conversion is done once here rather than per callback.
pub struct Sound {
    pub samples: Vec<f32>,
    pub channels: usize,
    pub rate: u32,
}

impl Sound {
    pub fn from_audio(audio: &Audio) -> Self {
        let channels = audio.channels();
        let frames = audio.frames();
        let mut samples = Vec::with_capacity(frames * channels);
        for frame in 0..frames {
            for plane in &audio.planes {
                samples.push(plane[frame]);
            }
        }
        Self { samples, channels, rate: audio.sample_rate }
    }

    pub fn frames(&self) -> usize {
        match self.channels {
            0 => 0,
            channels => self.samples.len() / channels,
        }
    }

    pub fn duration_secs(&self) -> f64 {
        match self.rate {
            0 => 0.0,
            rate => self.frames() as f64 / rate as f64,
        }
    }
}

/// A stretch of a sound that plays over and over, in source frames.
///
/// What a hot loop is once it has been pressed: a saved loop on a cue is a
/// time and an end in milliseconds, and this is the same two numbers in the
/// unit the callback counts in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

impl Span {
    fn len(&self) -> f64 {
        self.end - self.start
    }

    fn holds(&self, frames: f64) -> bool {
        (self.start..self.end).contains(&frames)
    }
}

/// Where a position past a loop's end lands once it is brought back into the
/// loop by whole loops: the same distance into the loop as it was into the
/// pass it had run on to.
pub fn wrap_into(span: Span, at: f64) -> f64 {
    match span.len() > 0.0 && at >= span.end {
        true => span.start + (at - span.start) % span.len(),
        false => at,
    }
}

/// Fill an output buffer from a sound, and say where playback got to.
///
/// `position` and the return value are in source frames, fractional because the
/// device's rate is rarely the file's: `step` is how far to advance per output
/// frame. Between frames it interpolates linearly, which is not a resampler
/// anyone would master through and is inaudible for auditioning.
///
/// Anything past the end is silence, and the position stops at the end rather
/// than running away — a player that keeps counting after a track finishes
/// reports a position that means nothing.
///
/// With a loop, playback that runs into the loop's end goes back by the loop's
/// length, keeping whatever part of a frame it had overshot by, so a loop
/// played for a minute is still on the beat it started on. Only running *into*
/// the end does that: a position already past it plays on, because a loop that
/// grabbed the playhead from anywhere later in the track would be one a seek
/// could never leave.
pub fn fill(
    out: &mut [f32],
    out_channels: usize,
    sound: &Sound,
    position: f64,
    step: f64,
    gain: f32,
    looping: Option<Span>,
) -> f64 {
    out.fill(0.0);
    if out_channels == 0 || sound.channels == 0 || sound.frames() == 0 {
        return position;
    }

    let frames = sound.frames();
    let mut at = position;
    for frame in out.chunks_mut(out_channels) {
        if at >= frames as f64 {
            at = frames as f64;
            break;
        }
        let index = at.floor() as usize;
        let fraction = (at - index as f64) as f32;

        for (channel, sample) in frame.iter_mut().enumerate() {
            // A mono file plays out of both; anything wider than the device is
            // taken from its first channels rather than folded down, because a
            // fold-down of a track that is not stereo is a guess about what it
            // is.
            let source = channel.min(sound.channels - 1);
            let here = sound.samples[index * sound.channels + source];
            let next = match index + 1 < frames {
                true => sound.samples[(index + 1) * sound.channels + source],
                false => here,
            };
            *sample = (here + (next - here) * fraction) * gain;
        }
        let next = at + step;
        at = match looping {
            Some(span) if span.len() > 0.0 && at < span.end && next >= span.end => {
                next - span.len()
            }
            _ => next,
        };
    }
    at.min(frames as f64)
}

/// A jump that is waiting for its moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leap {
    /// Source frames still to be played before it. Under nought where the moment
    /// went by before the callback heard of it, which is by a buffer at most.
    after: f64,
    /// Where it goes.
    to: f64,
    /// The loop there is once it has gone, if any.
    looping: Option<Span>,
}

impl Leap {
    /// A jump at `from`, as the callback has it with playback at `position`.
    ///
    /// Playback can have gone round a loop between the window reading where it
    /// was and this. The wait is then a whole loop too long, which shows, because
    /// no jump is asked for further off than the loop is long.
    fn waiting(position: f64, now: Option<Span>, end: f64, leap: &Asked) -> Self {
        let mut after = leap.from - position;
        match now.filter(|span| span.holds(position)) {
            Some(span) if after > span.len() => after -= span.len(),
            Some(_) => {}
            // The record runs out first: go then, rather than never.
            None => after = after.min(end - position),
        }
        Self { after, to: leap.to, looping: leap.looping }
    }
}

/// [`fill`], with a jump in it if one is waiting and its moment is in this
/// buffer. Whether it is or not, `leap` is left as it is for the next buffer.
///
/// The jump is on the frame it was asked for, not at the edge of a buffer: a
/// buffer is ten milliseconds or so, and a kick ten milliseconds out is heard.
/// It keeps the part of a frame it overshot by, as a loop does.
#[allow(clippy::too_many_arguments)] // `fill`'s own, and what a jump changes
pub fn fill_to(
    out: &mut [f32],
    out_channels: usize,
    sound: &Sound,
    position: f64,
    step: f64,
    gain: f32,
    looping: &mut Option<Span>,
    leap: &mut Option<Leap>,
) -> f64 {
    let Some(waiting) = leap else {
        return fill(out, out_channels, sound, position, step, gain, *looping);
    };
    let frames = out.len() / out_channels.max(1);
    let before = match step > 0.0 {
        true => (waiting.after / step).ceil().max(0.0) as usize,
        false => 0,
    };
    if before >= frames {
        waiting.after -= frames as f64 * step;
        return fill(out, out_channels, sound, position, step, gain, *looping);
    }
    let (played, after) = out.split_at_mut(before * out_channels);
    fill(played, out_channels, sound, position, step, gain, *looping);
    let to = waiting.to + before as f64 * step - waiting.after;
    *looping = waiting.looping;
    *leap = None;
    fill(after, out_channels, sound, to, step, gain, *looping)
}

/// A jump as the window asks for it, in source frames.
struct Asked {
    /// Where playback will be when it goes, had it played straight on.
    from: f64,
    to: f64,
    looping: Option<Span>,
    /// Which jump this is, for the window to be told that it went.
    number: u64,
}

/// What the window tells the audio callback.
enum Command {
    Load(Arc<Sound>),
    /// Jump to a source frame.
    Seek(f64),
    /// Start playing a stretch over and over, or stop.
    Loop(Option<Span>),
    /// Jump when playback gets somewhere, or forget the jump that is waiting.
    Leap(Option<Asked>),
}

/// The handful of numbers both threads read.
struct Shared {
    playing: AtomicBool,
    /// The position, in source frames, as `f64` bits.
    position: AtomicU64,
    /// The gain, as `f32` bits.
    gain: AtomicU32,
    /// Set when playback reached the end, so the window can show a stopped
    /// transport rather than a playing one that is silent.
    ended: AtomicBool,
    /// The number of the last jump that waited and went.
    landed: AtomicU64,
}

impl Shared {
    fn position(&self) -> f64 {
        f64::from_bits(self.position.load(Ordering::Relaxed))
    }

    fn set_position(&self, frames: f64) {
        self.position.store(frames.to_bits(), Ordering::Relaxed);
    }
}

/// One deck.
pub struct Player {
    shared: Arc<Shared>,
    commands: Sender<Command>,
    /// Held because dropping it closes the device.
    _stream: cpal::Stream,
    /// The device's rate, which decides the resampling step.
    out_rate: u32,
    /// Which track is loaded, and how long it is.
    loaded: Option<u32>,
    sound_rate: u32,
    duration_secs: f64,
    /// The loop last pressed on this track, kept after it is left so that it
    /// can be gone back into, the way a player's reloop button does.
    region: Cell<Option<Span>>,
    /// Whether that loop is playing. The audio thread has its own copy, sent
    /// it through the channel; this one is the window's, for drawing.
    engaged: Cell<bool>,
    /// The jump that is waiting for its moment, and where the loop will be once
    /// it has gone, for `region` and `engaged` to be brought round to.
    waiting: Cell<Option<Waiting>>,
    /// How many jumps have been asked for, which is what each is numbered by.
    asked: Cell<u64>,
}

/// The window's own note of a jump it has asked for.
#[derive(Clone, Copy)]
struct Waiting {
    number: u64,
    to: f64,
    looping: Option<Span>,
}

impl Player {
    /// Open the default output device.
    ///
    /// Fails rather than panicking when there is no device — over SSH, in CI,
    /// on a machine with no sound card — because a library tool that will not
    /// start without speakers is worse than one that cannot audition.
    pub fn open() -> Result<Self> {
        let host = cpal::default_host();
        let device = host.default_output_device().context("no audio output device")?;
        let config = device.default_output_config().context("no usable output config")?;
        let out_rate = config.sample_rate();
        let out_channels = config.channels() as usize;

        let shared = Arc::new(Shared {
            playing: AtomicBool::new(false),
            position: AtomicU64::new(0.0f64.to_bits()),
            gain: AtomicU32::new(0.8f32.to_bits()),
            ended: AtomicBool::new(false),
            landed: AtomicU64::new(0),
        });
        let (commands, inbox) = channel();

        let stream = build(&device, &config, Arc::clone(&shared), inbox, out_channels)?;
        stream.play().context("starting the audio stream")?;

        Ok(Self {
            shared,
            commands,
            _stream: stream,
            out_rate,
            loaded: None,
            sound_rate: out_rate,
            duration_secs: 0.0,
            region: Cell::new(None),
            engaged: Cell::new(false),
            waiting: Cell::new(None),
            asked: Cell::new(0),
        })
    }

    /// Hand it a decoded track, and start at the beginning.
    pub fn load(&mut self, id: u32, sound: Arc<Sound>) {
        self.sound_rate = sound.rate;
        self.duration_secs = sound.duration_secs();
        self.loaded = Some(id);
        self.shared.set_position(0.0);
        self.shared.ended.store(false, Ordering::Relaxed);
        // A loop is a place in one record, and means nothing in the next. Nor
        // does a jump to somewhere in it.
        self.stay();
        self.region.set(None);
        self.engaged.set(false);
        let _ = self.commands.send(Command::Loop(None));
        let _ = self.commands.send(Command::Load(sound));
    }

    /// Which track is loaded, if any.
    pub fn loaded(&self) -> Option<u32> {
        self.loaded
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed) && !self.shared.ended.load(Ordering::Relaxed)
    }

    pub fn play(&self) {
        if self.loaded.is_none() {
            return;
        }
        // Playing after the end starts again, rather than doing nothing and
        // looking broken.
        if self.shared.ended.load(Ordering::Relaxed) {
            self.seek_secs(0.0);
        }
        self.shared.playing.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.stay();
        self.shared.playing.store(false, Ordering::Relaxed);
    }

    pub fn toggle(&self) {
        match self.is_playing() {
            true => self.pause(),
            false => self.play(),
        }
    }

    /// Where playback is, in seconds.
    pub fn position_secs(&self) -> f64 {
        match self.sound_rate {
            0 => 0.0,
            rate => self.shared.position() / rate as f64,
        }
    }

    pub fn duration_secs(&self) -> f64 {
        self.duration_secs
    }

    /// Move playback. A jump out of a playing loop leaves it, as clicking a
    /// waveform elsewhere is asking to be elsewhere; a jump inside one stays
    /// in it.
    pub fn seek_secs(&self, secs: f64) {
        self.stay();
        let frames = (secs.max(0.0) * self.sound_rate as f64).min(self.frames());
        self.shared.set_position(frames);
        self.shared.ended.store(false, Ordering::Relaxed);
        let _ = self.commands.send(Command::Seek(frames));
        if self.engaged.get() && !self.region.get().is_some_and(|span| span.holds(frames)) {
            self.exit_loop();
        }
    }

    /// Jump to `to_secs` once `wait_secs` more have been played, counted from
    /// `now_secs`, which is where playback was when the wait was worked out. Into
    /// a loop there, with `looping`; without, a loop that is playing goes on if
    /// the jump stays inside it and is left if it does not, as for
    /// [`Player::seek_secs`].
    ///
    /// One at a time: a jump asked for while another waits takes its place. So
    /// does anything else that says where playback is to be, and stopping it.
    pub fn leap_secs(
        &self,
        now_secs: f64,
        wait_secs: f64,
        to_secs: f64,
        looping: Option<(f64, f64)>,
    ) {
        if wait_secs <= 0.0 || !self.is_playing() {
            match looping {
                Some((start, end)) => {
                    self.enter_loop(start, end);
                    // Late, and so as far into the loop as it is late.
                    if to_secs > start {
                        self.seek_secs(to_secs);
                    }
                }
                None => self.seek_secs(to_secs),
            }
            return;
        }
        self.stay();
        let rate = self.sound_rate as f64;
        let to = (to_secs.max(0.0) * rate).min(self.frames());
        let looping = match looping {
            Some((start, end)) => self.span(start, end),
            None => self.region.get().filter(|span| self.engaged.get() && span.holds(to)),
        };
        let number = self.asked.get() + 1;
        self.asked.set(number);
        self.waiting.set(Some(Waiting { number, to, looping }));
        let from = (now_secs + wait_secs) * rate;
        let _ = self.commands.send(Command::Leap(Some(Asked { from, to, looping, number })));
    }

    /// Where the jump that is waiting goes, in seconds, if one is.
    pub fn leaping(&self) -> Option<f64> {
        self.settle();
        let waiting = self.waiting.get()?;
        (self.sound_rate > 0).then_some(waiting.to / self.sound_rate as f64)
    }

    /// Bring the window's note of the loop round to a jump that has gone.
    fn settle(&self) {
        let Some(waiting) = self.waiting.get() else { return };
        if self.shared.landed.load(Ordering::Acquire) != waiting.number {
            return;
        }
        self.waiting.set(None);
        if waiting.looping.is_some() {
            self.region.set(waiting.looping);
        }
        self.engaged.set(waiting.looping.is_some());
    }

    /// Forget the jump that is waiting, because something else was asked for.
    fn stay(&self) {
        self.settle();
        if self.waiting.take().is_some() {
            let _ = self.commands.send(Command::Leap(None));
            // It can go in the moment before the callback hears that it is not
            // to, and take its loop with it.
            let looping = self.region.get().filter(|_| self.engaged.get());
            let _ = self.commands.send(Command::Loop(looping));
        }
    }

    /// A stretch of the track loaded, or `None` where there is nothing in it.
    fn span(&self, start_secs: f64, end_secs: f64) -> Option<Span> {
        let rate = self.sound_rate as f64;
        let span = Span {
            start: (start_secs.max(0.0) * rate).min(self.frames()),
            end: (end_secs * rate).min(self.frames()),
        };
        (self.loaded.is_some() && span.end > span.start).then_some(span)
    }

    /// Jump to the start of a loop and play it until told otherwise: what
    /// pressing a hot cue that is a saved loop does on a player.
    ///
    /// An end at or before the start is no loop, and is refused rather than
    /// played as a jump, so that a cue that only looks like a loop is not a
    /// button that silently does something else. Returns whether it took.
    pub fn enter_loop(&self, start_secs: f64, end_secs: f64) -> bool {
        if !self.hold_loop(start_secs, end_secs) {
            return false;
        }
        self.seek_secs(start_secs);
        true
    }

    /// Loop a stretch from wherever playback is, without jumping to its
    /// start: what a beat-loop button does, and what changing a running
    /// loop's length does.
    ///
    /// Playback before the stretch runs into it and is caught. Playback past
    /// its end, as when a loop is halved while in its second half, is brought
    /// back by whole loops, so it carries on at the same place in the bar
    /// rather than at the start of the loop, which would put it off the beat.
    /// Refused, as [`Player::enter_loop`] is, for an end not after the start.
    pub fn hold_loop(&self, start_secs: f64, end_secs: f64) -> bool {
        let Some(span) = self.span(start_secs, end_secs) else { return false };
        self.stay();
        self.region.set(Some(span));
        self.engaged.set(true);
        let _ = self.commands.send(Command::Loop(Some(span)));
        let at = self.shared.position();
        if at >= span.end {
            let back = wrap_into(span, at);
            self.shared.set_position(back);
            let _ = self.commands.send(Command::Seek(back));
        }
        true
    }

    /// Stop looping and play on from wherever the loop had got to.
    pub fn exit_loop(&self) {
        self.stay();
        self.engaged.set(false);
        let _ = self.commands.send(Command::Loop(None));
    }

    /// The loop playing, in seconds, if one is.
    pub fn looping(&self) -> Option<(f64, f64)> {
        self.settle();
        self.engaged.get().then(|| self.region_secs()).flatten()
    }

    /// The loop last pressed, playing or not, in seconds.
    pub fn region_secs(&self) -> Option<(f64, f64)> {
        self.settle();
        let rate = self.sound_rate as f64;
        match (self.region.get(), rate > 0.0) {
            (Some(span), true) => Some((span.start / rate, span.end / rate)),
            _ => None,
        }
    }

    fn frames(&self) -> f64 {
        self.duration_secs * self.sound_rate as f64
    }

    pub fn gain(&self) -> f32 {
        f32::from_bits(self.shared.gain.load(Ordering::Relaxed))
    }

    pub fn set_gain(&self, gain: f32) {
        self.shared.gain.store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// The device's rate, for reporting.
    pub fn out_rate(&self) -> u32 {
        self.out_rate
    }
}

/// Build the output stream for whatever sample format the device wants.
fn build(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    shared: Arc<Shared>,
    inbox: Receiver<Command>,
    out_channels: usize,
) -> Result<cpal::Stream> {
    let out_rate = config.sample_rate();
    let stream_config: cpal::StreamConfig = config.config();
    let on_error = |e| eprintln!("audio stream error: {e}");

    // The callback's own state: nothing here is shared, so nothing here needs a
    // lock. New tracks arrive through the channel instead, which is what keeps
    // the audio thread from ever waiting on the window.
    let mut current: Option<Arc<Sound>> = None;
    let mut looping: Option<Span> = None;
    let mut leap: Option<Leap> = None;
    let mut number = 0;

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(
            stream_config,
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                while let Ok(command) = inbox.try_recv() {
                    match command {
                        Command::Load(sound) => current = Some(sound),
                        Command::Seek(frames) => shared.set_position(frames),
                        Command::Loop(span) => looping = span,
                        Command::Leap(None) => leap = None,
                        Command::Leap(Some(asked)) => {
                            let end = current.as_ref().map_or(0.0, |sound| sound.frames() as f64);
                            number = asked.number;
                            leap = Some(Leap::waiting(shared.position(), looping, end, &asked));
                        }
                    }
                }

                let Some(sound) = &current else {
                    out.fill(0.0);
                    return;
                };
                if !shared.playing.load(Ordering::Relaxed) {
                    out.fill(0.0);
                    return;
                }

                let step = sound.rate as f64 / out_rate as f64;
                let gain = f32::from_bits(shared.gain.load(Ordering::Relaxed));
                let was = shared.position();
                let waited = leap.is_some();
                let now =
                    fill_to(out, out_channels, sound, was, step, gain, &mut looping, &mut leap);
                shared.set_position(now);
                if waited && leap.is_none() {
                    shared.landed.store(number, Ordering::Release);
                }
                // One that goes from the very end is still to go.
                if now >= sound.frames() as f64 && leap.is_none() {
                    shared.ended.store(true, Ordering::Relaxed);
                }
            },
            on_error,
            None,
        ),
        // Anything else is asked for as f32 anyway: every host cpal supports
        // will give one, and carrying three copies of the callback for formats
        // that do not turn up is worse than saying so.
        other => anyhow::bail!("this device wants {other:?} samples, which is not supported yet"),
    }
    .context("building the audio stream")?;

    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound whose samples say which frame and channel they are, so a
    /// mis-mapping shows up as a number rather than as a wrong noise.
    fn ramp(frames: usize, channels: usize, rate: u32) -> Sound {
        let mut samples = Vec::new();
        for frame in 0..frames {
            for channel in 0..channels {
                samples.push(frame as f32 + channel as f32 / 10.0);
            }
        }
        Sound { samples, channels, rate }
    }

    #[test]
    fn a_sound_is_interleaved_from_the_planes() {
        let audio = Audio::new(44_100, vec![vec![1.0, 2.0, 3.0], vec![-1.0, -2.0, -3.0]]).unwrap();
        let sound = Sound::from_audio(&audio);
        assert_eq!(sound.samples, vec![1.0, -1.0, 2.0, -2.0, 3.0, -3.0]);
        assert_eq!(sound.channels, 2);
        assert_eq!(sound.frames(), 3);
    }

    #[test]
    fn at_matching_rates_the_samples_come_out_as_they_went_in() {
        let sound = ramp(4, 2, 44_100);
        let mut out = vec![0.0; 8];
        let end = fill(&mut out, 2, &sound, 0.0, 1.0, 1.0, None);

        assert_eq!(out, vec![0.0, 0.1, 1.0, 1.1, 2.0, 2.1, 3.0, 3.1]);
        assert_eq!(end, 4.0);
    }

    #[test]
    fn a_mono_file_plays_out_of_both_speakers() {
        let sound = ramp(3, 1, 44_100);
        let mut out = vec![0.0; 6];
        fill(&mut out, 2, &sound, 0.0, 1.0, 1.0, None);
        assert_eq!(out, vec![0.0, 0.0, 1.0, 1.0, 2.0, 2.0]);
    }

    #[test]
    fn a_device_with_one_channel_takes_the_first() {
        let sound = ramp(3, 2, 44_100);
        let mut out = vec![0.0; 3];
        fill(&mut out, 1, &sound, 0.0, 1.0, 1.0, None);
        assert_eq!(out, vec![0.0, 1.0, 2.0]);
    }

    #[test]
    fn a_44_1k_file_on_a_48k_device_is_resampled() {
        // Half the step means each source frame lasts two output frames, with
        // the value between them interpolated.
        let sound = ramp(4, 1, 24_000);
        let mut out = vec![0.0; 4];
        let end = fill(&mut out, 1, &sound, 0.0, 0.5, 1.0, None);

        assert_eq!(out, vec![0.0, 0.5, 1.0, 1.5]);
        assert_eq!(end, 2.0, "four output frames at half speed is two source frames");
    }

    #[test]
    fn playback_stops_at_the_end_rather_than_running_away() {
        let sound = ramp(3, 1, 44_100);
        let mut out = vec![9.9; 6];
        let end = fill(&mut out, 1, &sound, 0.0, 1.0, 1.0, None);

        assert_eq!(end, 3.0, "the position must stop at the end of the track");
        assert_eq!(&out[..3], &[0.0, 1.0, 2.0]);
        assert_eq!(&out[3..], &[0.0, 0.0, 0.0], "past the end is silence, not the last sample");
    }

    #[test]
    fn starting_past_the_end_is_silence() {
        let sound = ramp(3, 1, 44_100);
        let mut out = vec![9.9; 4];
        let end = fill(&mut out, 1, &sound, 99.0, 1.0, 1.0, None);
        assert_eq!(out, vec![0.0; 4]);
        assert_eq!(end, 3.0);
    }

    #[test]
    fn seeking_into_the_middle_plays_from_there() {
        let sound = ramp(8, 1, 44_100);
        let mut out = vec![0.0; 3];
        let end = fill(&mut out, 1, &sound, 4.0, 1.0, 1.0, None);
        assert_eq!(out, vec![4.0, 5.0, 6.0]);
        assert_eq!(end, 7.0);
    }

    #[test]
    fn the_gain_is_applied_to_every_sample() {
        let sound = ramp(3, 2, 44_100);
        let mut out = vec![0.0; 6];
        fill(&mut out, 2, &sound, 0.0, 1.0, 0.5, None);
        assert_eq!(out, vec![0.0, 0.05, 0.5, 0.55, 1.0, 1.05]);
    }

    #[test]
    fn an_empty_sound_plays_silence_rather_than_panicking() {
        let sound = Sound { samples: Vec::new(), channels: 2, rate: 44_100 };
        let mut out = vec![9.9; 4];
        assert_eq!(fill(&mut out, 2, &sound, 0.0, 1.0, 1.0, None), 0.0);
        assert_eq!(out, vec![0.0; 4]);

        // And a sound that claims no channels at all, which no decoder should
        // produce but which must not be an index out of bounds if one does.
        let broken = Sound { samples: vec![1.0], channels: 0, rate: 44_100 };
        let mut out = vec![9.9; 4];
        assert_eq!(fill(&mut out, 2, &broken, 0.0, 1.0, 1.0, None), 0.0);
        assert_eq!(out, vec![0.0; 4]);
    }

    #[test]
    fn a_loop_goes_back_to_its_start_when_playback_runs_into_its_end() {
        let sound = ramp(10, 1, 44_100);
        let mut out = vec![0.0; 7];
        let looping = Some(Span { start: 2.0, end: 5.0 });
        let end = fill(&mut out, 1, &sound, 3.0, 1.0, 1.0, looping);
        assert_eq!(out, vec![3.0, 4.0, 2.0, 3.0, 4.0, 2.0, 3.0]);
        assert_eq!(end, 4.0);
    }

    #[test]
    fn a_loop_keeps_the_part_of_a_frame_it_overshot_by_so_it_does_not_drift() {
        // 0.75 of a frame per step: 4.25 + 0.75 = 5.0 is on the end and goes
        // back to 2.0, and 4.5 + 0.75 = 5.25 would go back to 2.25. Snapping
        // to the start instead would shorten every pass by the overshoot,
        // which over a minute of a two-bar loop is a loop off the beat.
        let sound = ramp(10, 1, 44_100);
        let mut out = vec![0.0; 1];
        let looping = Some(Span { start: 2.0, end: 5.0 });
        assert_eq!(fill(&mut out, 1, &sound, 4.25, 0.75, 1.0, looping), 2.0);
        assert_eq!(fill(&mut out, 1, &sound, 4.5, 0.75, 1.0, looping), 2.25);
    }

    #[test]
    fn playback_already_past_a_loop_plays_on_rather_than_being_pulled_back() {
        let sound = ramp(10, 1, 44_100);
        let mut out = vec![0.0; 3];
        let looping = Some(Span { start: 2.0, end: 5.0 });
        let end = fill(&mut out, 1, &sound, 6.0, 1.0, 1.0, looping);
        assert_eq!(out, vec![6.0, 7.0, 8.0]);
        assert_eq!(end, 9.0);
    }

    #[test]
    fn playback_before_a_loop_is_caught_by_it() {
        // What a player does with a loop that is set ahead of the playhead:
        // the track plays into it and stays there.
        let sound = ramp(10, 1, 44_100);
        let mut out = vec![0.0; 5];
        let looping = Some(Span { start: 2.0, end: 4.0 });
        fill(&mut out, 1, &sound, 0.0, 1.0, 1.0, looping);
        assert_eq!(out, vec![0.0, 1.0, 2.0, 3.0, 2.0]);
    }

    #[test]
    fn a_loop_that_ends_at_the_end_of_the_track_never_runs_off_it() {
        let sound = ramp(4, 1, 44_100);
        let mut out = vec![0.0; 6];
        let looping = Some(Span { start: 2.0, end: 4.0 });
        let end = fill(&mut out, 1, &sound, 2.0, 1.0, 1.0, looping);
        assert_eq!(out, vec![2.0, 3.0, 2.0, 3.0, 2.0, 3.0]);
        assert!(end < 4.0, "a looping track must not be reported as ended");
    }

    #[test]
    fn halving_a_loop_while_in_its_second_half_keeps_the_place_in_the_bar() {
        // Eight frames of loop from 100, halved to four while at 106: two
        // frames into the second half is two frames into the new loop.
        let halved = Span { start: 100.0, end: 104.0 };
        assert_eq!(wrap_into(halved, 106.0), 102.0);
        assert_eq!(wrap_into(halved, 103.0), 103.0, "already inside, left alone");
        assert_eq!(wrap_into(halved, 113.5), 101.5, "more than one loop over");
    }

    #[test]
    fn a_position_survives_the_trip_through_the_atomic() {
        let shared = Shared {
            playing: AtomicBool::new(false),
            position: AtomicU64::new(0.0f64.to_bits()),
            gain: AtomicU32::new(1.0f32.to_bits()),
            ended: AtomicBool::new(false),
            landed: AtomicU64::new(0),
        };
        shared.set_position(123_456.75);
        assert_eq!(shared.position(), 123_456.75);
    }

    /// Fill a buffer with a jump waiting, and say what was played, where it got
    /// to, and what is left waiting.
    fn leapt(
        out: usize,
        position: f64,
        step: f64,
        mut looping: Option<Span>,
        leap: Leap,
    ) -> (Vec<f32>, f64, Option<Span>, Option<Leap>) {
        let sound = ramp(100, 1, 44_100);
        let mut played = vec![0.0; out];
        let mut leap = Some(leap);
        let end = fill_to(&mut played, 1, &sound, position, step, 1.0, &mut looping, &mut leap);
        (played, end, looping, leap)
    }

    #[test]
    fn a_jump_waits_for_its_moment_and_goes_on_the_frame_it_was_asked_for() {
        let leap = Leap { after: 5.0, to: 50.0, looping: None };
        let (played, end, _, left) = leapt(3, 10.0, 1.0, None, leap);
        assert_eq!(played, [10.0, 11.0, 12.0], "not in this buffer");
        let (played, end, _, left) = leapt(5, end, 1.0, None, left.unwrap());
        assert_eq!(played, [13.0, 14.0, 50.0, 51.0, 52.0], "in the middle of this one");
        assert_eq!((end, left), (53.0, None));
        // On the edge between two it goes at the start of the second.
        let leap = Leap { after: 3.0, to: 50.0, looping: None };
        let (_, end, _, left) = leapt(3, 10.0, 1.0, None, leap);
        let (played, ..) = leapt(2, end, 1.0, None, left.unwrap());
        assert_eq!(played, [50.0, 51.0]);
    }

    #[test]
    fn a_jump_between_two_frames_keeps_the_part_it_overshot_by() {
        // Three quarters of a frame a step: 10.0, 10.75, 11.5, and the moment is
        // 11.0. The third is half a frame past it, and so it is past where the
        // jump goes.
        let leap = Leap { after: 1.0, to: 50.0, looping: None };
        let (played, end, ..) = leapt(4, 10.0, 0.75, None, leap);
        assert_eq!(played, [10.0, 10.75, 50.5, 51.25]);
        assert_eq!(end, 52.0);
        // One whose moment went by before it was heard of is that far on.
        let late = Leap { after: -2.0, to: 50.0, looping: None };
        assert_eq!(leapt(2, 10.0, 1.0, None, late).0, [52.0, 53.0]);
    }

    #[test]
    fn a_jump_leaves_one_loop_and_starts_another() {
        let four = Span { start: 10.0, end: 14.0 };
        let there = Span { start: 50.0, end: 52.0 };
        // Two frames short of the loop's end, and three frames from now: round
        // the loop once, and out of it a frame after its start.
        let leap = Leap { after: 3.0, to: 50.0, looping: Some(there) };
        let (played, _, looping, _) = leapt(7, 12.0, 1.0, Some(four), leap);
        assert_eq!(played, [12.0, 13.0, 10.0, 50.0, 51.0, 50.0, 51.0]);
        assert_eq!(looping, Some(there));
        let leap = Leap { after: 1.0, to: 50.0, looping: None };
        let (played, _, looping, _) = leapt(4, 12.0, 1.0, Some(four), leap);
        assert_eq!(played, [12.0, 50.0, 51.0, 52.0]);
        assert_eq!(looping, None);
    }

    #[test]
    fn the_wait_is_counted_from_where_playback_is_when_it_is_heard_of() {
        let asked = |from: f64| Asked { from, to: 0.0, looping: None, number: 1 };
        assert_eq!(Leap::waiting(10.0, None, 100.0, &asked(15.0)).after, 5.0);
        // Asked for from the last frame of a loop, for two frames on, and round
        // the loop before it was heard of.
        let four = Some(Span { start: 10.0, end: 14.0 });
        assert_eq!(Leap::waiting(13.0, four, 100.0, &asked(15.0)).after, 2.0);
        assert_eq!(Leap::waiting(10.0, four, 100.0, &asked(15.0)).after, 1.0);
        // The end of the record is as long as anything waits.
        assert_eq!(Leap::waiting(98.0, None, 100.0, &asked(105.0)).after, 2.0);
    }
}
