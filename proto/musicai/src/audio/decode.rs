// Modified by itsjkb on 27 December 2026. Changed from jwilkins/booth; see the git history.
//! Decoding a file into an [`Audio`] buffer: Symphonia for everything it can,
//! rusty-opus for the Opus inside an Ogg it demuxes, and ffmpeg for WMA.

use std::fs::File;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::FormatReader;
use symphonia::core::formats::TrackType;
use symphonia::core::io::MediaSourceStream;

use super::Audio;

/// Decode an entire audio file into memory.
///
/// The container is identified by content, with the file extension supplied
/// only as a hint, so a mislabelled file still decodes correctly.
pub fn decode_file(path: &Path) -> Result<Audio> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    if super::ffmpeg::needed_for(extension) {
        return super::ffmpeg::decode(path);
    }
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .with_context(|| format!("identifying audio format of {}", path.display()))?;

    // `default_track` borrows `format`, so pull out everything we need and let
    // the borrow end before we start pulling packets.
    let (track_id, audio_params, delay) = {
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| anyhow!("{} contains no audio track", path.display()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| {
                anyhow!("{} has an audio track with no codec parameters", path.display())
            })?
            .clone();
        (track.id, params, track.delay.unwrap_or(0))
    };

    if audio_params.codec == CODEC_ID_OPUS {
        return decode_opus(&mut format, track_id, &audio_params, delay, path);
    }

    let sample_rate = audio_params
        .sample_rate
        .ok_or_else(|| anyhow!("{} does not declare a sample rate", path.display()))?;

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())
        .with_context(|| format!("no decoder available for {}", path.display()))?;

    let mut planes: Vec<Vec<f32>> = Vec::new();
    let mut interleaved: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A truncated final frame is common in the wild; keep what we have.
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };

        if packet.track_id != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(buf) => {
                let channels = buf.spec().channels().count();
                if channels == 0 {
                    continue;
                }
                if planes.is_empty() {
                    planes = vec![Vec::new(); channels];
                } else if planes.len() != channels {
                    bail!(
                        "{} changes channel count mid-stream ({} then {})",
                        path.display(),
                        planes.len(),
                        channels
                    );
                }

                interleaved.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut interleaved);
                for (i, &sample) in interleaved.iter().enumerate() {
                    planes[i % channels].push(sample);
                }
            }
            // Decode errors are recoverable per the Symphonia contract: skip
            // the bad packet and carry on with the next one.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(e).with_context(|| format!("decoding {}", path.display())),
        }
    }

    if planes.is_empty() {
        bail!("{} decoded to zero channels", path.display());
    }

    // Guard against a partially written trailing frame leaving planes ragged.
    let frames = planes.iter().map(|p| p.len()).min().unwrap_or(0);
    for plane in &mut planes {
        plane.truncate(frames);
    }

    Audio::new(sample_rate, planes)
}

/// What a player plays of a file before the sound [`decode_file`] gives, at the
/// file's own rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lead {
    pub samples: u32,
    pub rate: u32,
}

impl Lead {
    pub fn ms(self) -> f64 {
        match self.rate {
            0 => 0.0,
            rate => f64::from(self.samples) * 1000.0 / f64::from(rate),
        }
    }

    /// The same length of time in samples at another rate.
    pub fn frames_at(self, rate: u32) -> usize {
        (self.ms() * f64::from(rate) / 1000.0).round() as usize
    }
}

/// What LAME puts in front of the sound it is given: 576 samples of its own,
/// and the 529 a decoder needs before anything comes out of it.
const LAME_PADDING: u32 = 576 + 529;

/// The [`Lead`] of an MP3 made here, which nothing has to be written to know.
pub fn lead_of_our_mp3(rate: u32) -> Lead {
    let frame = if rate >= 32_000 { 1152 } else { 576 };
    Lead { samples: frame + LAME_PADDING, rate }
}

/// How much of a file a player plays before the sound [`decode_file`] gives.
///
/// Every position a drive carries is counted from where the *player* starts,
/// and so is every one rekordbox has: a grid, a cue, a phrase, a column of a
/// waveform. For most formats that is where the sound starts. An MP3 has a
/// little over a thousand samples of nothing in front, which the encoder put
/// there, and one frame before that, which holds the encoder's header.
/// [`decode_file`] takes both off, which is right for the sound and for any
/// file made from it. The players do not, so a kick rekordbox has at 1,000 ms
/// is at 949 there, and a grid drawn over it is a twentieth of a second late.
///
/// How much is left on was measured, by laying the waveforms rekordbox had
/// stored for a collection over the sound of its files, in steps of 20 samples:
///
/// | header | files | rekordbox starts earlier by |
/// |---|---|---|
/// | LAME's, 3.97 to 3.100 | 34 | 2,257 samples, the frame and the padding |
/// | FFmpeg's, `Lavc57` to `Lavc61` | 54 | 1,105, the padding alone |
/// | none | 118 | nothing, on all but one of them |
///
/// It passes over FFmpeg's header frame and plays LAME's, and takes the
/// padding off neither. The players are taken to do the same: they play the
/// grids and cues rekordbox gives them, on the same files. A header under
/// another name was not in that collection and is left as it always was. So is
/// AAC, whose padding was not measured.
pub fn lead_in(path: &Path) -> Lead {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::SystemTime;
    use symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;

    // Asked about the same file again and again, by a list of everything a
    // drive is to carry as much as by the deck, and it only changes when the
    // file does.
    type Seen = (Option<SystemTime>, u64, Lead);
    static KNOWN: Mutex<Option<HashMap<PathBuf, Seen>>> = Mutex::new(None);

    let Ok(meta) = std::fs::metadata(path) else { return Lead::default() };
    let (at, bytes) = (meta.modified().ok(), meta.len());
    if let Some(seen) = KNOWN.lock().ok().and_then(|known| known.as_ref()?.get(path).copied()) {
        if (seen.0, seen.1) == (at, bytes) {
            return seen.2;
        }
    }

    let look = || {
        let stream = MediaSourceStream::new(Box::new(File::open(path).ok()?), Default::default());
        let mut hint = Hint::new();
        hint.with_extension(path.extension()?.to_str()?);
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .ok()?;
        let track = format.default_track(TrackType::Audio)?;
        let params = track.codec_params.as_ref()?.audio()?;
        if params.codec != CODEC_ID_MP3 {
            return None;
        }
        // What is taken off here is asked of what takes it off, so that the
        // two cannot come to disagree.
        let trimmed = track.delay.unwrap_or(0);
        let frame = super::mp3::lame_frame(&super::mp3::head(path).ok()?);
        Some(Lead { samples: trimmed + frame, rate: params.sample_rate? })
    };
    let lead = look().unwrap_or_default();
    if let Ok(mut known) = KNOWN.lock() {
        known.get_or_insert_with(HashMap::new).insert(path.to_path_buf(), (at, bytes, lead));
    }
    lead
}

/// Decode a file as a player plays it: [`decode_file`], with what comes before
/// the sound left on as the silence it is.
///
/// For anything that is measured, drawn or heard against a position. Not for
/// making a file from, which would put the silence in it and the encoder's own
/// in front of that.
pub fn as_played(path: &Path) -> Result<Audio> {
    on_clock_of(path, path)
}

/// Decode a part of a record, a stem of it, so that a position on the record is
/// the same position here.
///
/// A stem is cut from the sound of its record and starts where that does,
/// whatever it was written as. So it is the record's own [`Lead`] that goes in
/// front of it, and never the one its own file has.
pub fn on_clock_of(record: &Path, part: &Path) -> Result<Audio> {
    let mut audio = decode_file(part)?;
    audio.start_later(lead_in(record).frames_at(audio.sample_rate));
    Ok(audio)
}

/// How long a file says it is, from its headers and without decoding it, or
/// `None` where they do not say.
///
/// For comparing with a length already known, across more files than there is
/// time to decode: a millisecond or two each. Measured on 372.6 s of noise
/// from ffmpeg as WAV, FLAC, AIFF, Ogg, Opus, ALAC, AAC and MP3, it is within
/// 0.04 s of the truth, but for a VBR MP3 with no Xing header, which has to be
/// guessed at and came out 27 s short.
pub fn header_secs(path: &Path) -> Option<f64> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    if super::ffmpeg::needed_for(extension) {
        return None;
    }
    let stream = MediaSourceStream::new(Box::new(File::open(path).ok()?), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(extension);
    let format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let secs = match (track.duration, track.time_base) {
        (Some(ticks), Some(base)) => {
            ticks.get() as f64 * f64::from(base.numer.get()) / f64::from(base.denom.get())
        }
        _ => {
            let rate = track.codec_params.as_ref()?.audio()?.sample_rate?;
            track.num_frames? as f64 / f64::from(rate)
        }
    };
    (secs > 0.0).then_some(secs)
}

/// Whether a file's format keeps every sample it is given, from its headers.
///
/// An .m4a has to be opened to know, because it may hold AAC or ALAC. What
/// cannot be told is not lossless.
pub fn is_lossless(path: &Path) -> bool {
    use symphonia::core::codecs::audio::well_known::{CODEC_ID_ALAC, CODEC_ID_FLAC};

    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    match extension.as_str() {
        "wav" | "wave" | "aif" | "aiff" | "flac" => true,
        "m4a" | "m4b" | "mp4" | "ogg" | "oga" => (|| {
            let stream =
                MediaSourceStream::new(Box::new(File::open(path).ok()?), Default::default());
            let mut hint = Hint::new();
            hint.with_extension(&extension);
            let format = symphonia::default::get_probe()
                .probe(&hint, stream, Default::default(), Default::default())
                .ok()?;
            let codec =
                format.default_track(TrackType::Audio)?.codec_params.as_ref()?.audio()?.codec;
            Some(codec == CODEC_ID_ALAC || codec == CODEC_ID_FLAC)
        })()
        .unwrap_or(false),
        _ => false,
    }
}

/// The longest a single Opus packet decodes to: 120 ms at 48 kHz.
const OPUS_MAX_FRAMES: usize = 5_760;

/// Opus, which Symphonia demuxes and cannot decode.
///
/// Always 48 kHz, whatever rate the file was made from: that is the only rate
/// Opus decodes to at full bandwidth, and the header's "input sample rate" is a
/// note about the source rather than an instruction.
///
/// The encoder's delay comes off the front. The container names it in the
/// header as the pre-skip, 312 samples from libopus, and Symphonia hands the
/// first packet over without trimming it: decoded as it comes, every cue and
/// beat on an Opus file lands 6.5 ms late, measured against libopus on a CC
/// record. The padding at the end Symphonia trims itself.
fn decode_opus(
    format: &mut Box<dyn FormatReader>,
    track_id: u32,
    params: &AudioCodecParameters,
    delay: u32,
    path: &Path,
) -> Result<Audio> {
    let channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(0);
    if !(1..=2).contains(&channels) {
        bail!(
            "{} is Opus with {channels} channels, and only mono and stereo are decoded here",
            path.display()
        );
    }
    let mut decoder = rusty_opus::OpusDecoder::new(48_000, channels)
        .map_err(|e| anyhow!("starting an Opus decoder for {}: {e:?}", path.display()))?;
    let mut planes: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut pcm = vec![0f32; OPUS_MAX_FRAMES * channels];
    let mut trimmed = 0usize;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        if packet.track_id != track_id {
            continue;
        }
        // A packet that will not decode is skipped, as Symphonia's own
        // decoders do with theirs: one bad packet is 20 ms, not a lost track.
        let Ok(frames) = decoder.decode(&packet.data, OPUS_MAX_FRAMES, &mut pcm) else {
            continue;
        };
        let start = (packet.trim_start.get() as usize).min(frames);
        let end = frames.saturating_sub(packet.trim_end.get() as usize).max(start);
        trimmed += start;
        for frame in start..end {
            for (ch, plane) in planes.iter_mut().enumerate() {
                plane.push(pcm[frame * channels + ch]);
            }
        }
    }
    let skip = (delay as usize).saturating_sub(trimmed);
    for plane in &mut planes {
        plane.drain(..skip.min(plane.len()));
    }
    if planes[0].is_empty() {
        bail!("{} decoded to no audio", path.display());
    }
    Audio::new(48_000, planes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::encode::{write_file, Codec, EncodeOptions};

    /// Three clicks, half a second in and half a second apart.
    fn clicks() -> Audio {
        let mut plane = vec![0.0f32; 44_100 * 2];
        for click in 1..=3 {
            plane[click * 22_050..][..40].fill(0.9);
        }
        Audio::new(44_100, vec![plane.clone(), plane]).unwrap()
    }

    /// Where the first click is.
    fn first_click(audio: &Audio) -> usize {
        audio.planes[0].iter().position(|sample| *sample > 0.4).unwrap()
    }

    #[test]
    fn an_mp3_is_played_from_before_its_sound_and_nothing_else_is() {
        let dir = std::env::temp_dir().join(format!("booth-lead-{}", std::process::id()));
        let was = clicks();
        for (name, codec, vbr) in [
            ("a.wav", Codec::Wav, None),
            ("a.flac", Codec::Flac, None),
            ("fixed.mp3", Codec::Mp3, None),
            ("varied.mp3", Codec::Mp3, Some(2)),
        ] {
            let path = dir.join(name);
            let options = EncodeOptions { mp3_vbr: vbr, ..EncodeOptions::default() };
            write_file(&path, &was, codec, &options).unwrap();
            // The sound is where it was put, whatever it was put into.
            let sound = decode_file(&path).unwrap();
            assert!(first_click(&sound).abs_diff(22_050) < 30, "{name}: {}", first_click(&sound));

            let lead = lead_in(&path);
            let expected = if codec == Codec::Mp3 { 2_257 } else { 0 };
            assert_eq!(lead.samples, expected, "{name}");
            let played = as_played(&path).unwrap();
            assert_eq!(first_click(&played), first_click(&sound) + expected as usize, "{name}");
            assert_eq!(played.frames(), sound.frames() + expected as usize, "{name}");
            if codec == Codec::Mp3 {
                assert_eq!(lead, lead_of_our_mp3(44_100), "known without being written");
                assert!((lead.ms() - 51.18).abs() < 0.01, "{}", lead.ms());
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_mp3_from_ffmpeg_is_played_from_its_padding_and_not_its_header() {
        let dir = std::env::temp_dir().join(format!("booth-lavc-{}", std::process::id()));
        let path = dir.join("a.mp3");
        write_file(&path, &clicks(), Codec::Mp3, &EncodeOptions::default()).unwrap();
        // The same header under FFmpeg's name, which is all that differs in it.
        let mut bytes = std::fs::read(&path).unwrap();
        let at = bytes.windows(4).position(|four| four == b"LAME").unwrap();
        bytes[at..at + 9].copy_from_slice(b"Lavc61.19");
        std::fs::write(&path, &bytes).unwrap();
        let lead = lead_in(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lead, Lead { samples: 1_105, rate: 44_100 });
    }

    #[test]
    fn a_stem_starts_where_its_record_does_and_not_where_its_own_file_would() {
        let dir = std::env::temp_dir().join(format!("booth-stem-clock-{}", std::process::id()));
        let was = clicks();
        for (record, stem) in
            [("r.mp3", "s.wav"), ("r.mp3", "s.mp3"), ("r.wav", "s.mp3"), ("r.wav", "s.wav")]
        {
            let (record, stem) = (dir.join(record), dir.join(stem));
            for path in [&record, &stem] {
                let codec =
                    if path.extension().unwrap() == "mp3" { Codec::Mp3 } else { Codec::Wav };
                write_file(path, &was, codec, &EncodeOptions::default()).unwrap();
            }
            let played = first_click(&as_played(&record).unwrap());
            let beside = first_click(&on_clock_of(&record, &stem).unwrap());
            assert!(played.abs_diff(beside) < 30, "{record:?} {played}, {stem:?} {beside}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_header_gives_the_length_that_decoding_does() {
        let dir = std::env::temp_dir().join(format!("booth-header-{}", std::process::id()));
        let tone = (0..44_100 * 5 / 2).map(|i| (i as f32 * 0.05).sin() * 0.3).collect::<Vec<_>>();
        let audio = Audio::new(44_100, vec![tone.clone(), tone]).unwrap();
        for (name, codec) in [("a.wav", Codec::Wav), ("a.flac", Codec::Flac), ("a.mp3", Codec::Mp3)]
        {
            let path = dir.join(name);
            write_file(&path, &audio, codec, &EncodeOptions::default()).unwrap();
            let said = header_secs(&path).unwrap();
            let decoded = decode_file(&path).unwrap().duration_secs();
            assert!((said - decoded).abs() < 0.1, "{name}: {said} and {decoded}");
        }
        assert_eq!(header_secs(&dir.join("not there.mp3")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
