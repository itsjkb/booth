// Modified by itsjkb on 26 December 2026. Changed from jwilkins/booth; see the git history.

//! Builds the collection the screenshots are taken of.
//!
//! The pictures in the READMEs have to be re-taken whenever the window changes,
//! and a screenshot of an empty window says nothing. So the collection in them
//! is made here rather than by hand: a fixed set of records, fixed tempos, keys
//! and cues, and a drive with something to do. Running it twice gives the same
//! window twice, which is what makes two screenshots comparable and what makes
//! "re-take the screenshots" a command rather than an afternoon.
//!
//! Nothing here is anybody's music. The audio files are a few seconds of tone
//! written on the spot, because the window needs a file to exist at the path a
//! row names — it checks, and a row pointing nowhere draws as a missing track.
//! Nor is any of it anybody's sleeve: those are circles and stripes, worked out
//! here, because the window is drawn round the sleeve of what is on the deck
//! and a picture of it without one is a picture of something else.
//!
//!     cargo run -p booth --example demo_library -- <dir>
//!
//! See `scripts/screenshots.sh`, which is what actually calls it.

use std::path::{Path, PathBuf};

use booth::config::Config;
use booth::library::{CueMark, Drive, Library, Lyric, Phrase, Track};
use booth_cli::audio::encode::{write_file, Codec, EncodeOptions};
use booth_cli::audio::Audio;
use booth_cli::tag::{coverart, write_tags, Metadata, OnExisting};

/// One record, and the three colours its sleeve is made of: the two the ground
/// runs between, and the one that is drawn on it.
struct Record {
    artist: &'static str,
    title: &'static str,
    album: &'static str,
    genre: &'static str,
    bpm: f64,
    key: &'static str,
    energy: u8,
    seconds: f64,
    inks: [u32; 3],
}

/// The records, in the order they go in the list.
#[rustfmt::skip]
const RECORDS: [Record; 9] = [
    Record { artist: "Peverelist", title: "Roll With The Punches", album: "Jarvik Mindstate", genre: "UK Techno",
             bpm: 130.0, key: "8A", energy: 3, seconds: 372.0, inks: [0x23307A, 0xF0532D, 0xF6E3C0] },
    Record { artist: "Batu", title: "Marrow", album: "False Reality", genre: "UK Techno",
             bpm: 133.0, key: "11A", energy: 4, seconds: 318.0, inks: [0x0E3B43, 0x2FA38B, 0xF2C14E] },
    Record { artist: "Bruce", title: "Not Stochastic", album: "Sonder Somatic", genre: "Techno",
             bpm: 128.0, key: "5A", energy: 3, seconds: 401.0, inks: [0xE9E4DA, 0xC9BFAE, 0x20222A] },
    Record { artist: "Objekt", title: "Ganzfeld", album: "Flatland", genre: "Electro",
             bpm: 124.0, key: "2B", energy: 5, seconds: 344.0, inks: [0x2A1036, 0xB0246B, 0x5FD6E8] },
    Record { artist: "Shanti Celeste", title: "Make Time", album: "Tangerine", genre: "House",
             bpm: 126.0, key: "9B", energy: 4, seconds: 389.0, inks: [0xF7A823, 0xE8542F, 0xFDF1D6] },
    Record { artist: "Lurka", title: "Beacon", album: "Beacon", genre: "Bass",
             bpm: 136.0, key: "12A", energy: 5, seconds: 297.0, inks: [0x101820, 0x27455C, 0xFFD23F] },
    Record { artist: "Bakongo", title: "Kabuki", album: "Kabuki", genre: "Bass",
             bpm: 138.0, key: "6A", energy: 5, seconds: 265.0, inks: [0xB3202A, 0x6C0F1F, 0xF3EFE6] },
    Record { artist: "Hodge", title: "Ghetto Gremlin", album: "Hot Sauce", genre: "Breaks",
             bpm: 132.0, key: "4A", energy: 4, seconds: 356.0, inks: [0x1F6F4A, 0x9CCB3B, 0x14231C] },
    Record { artist: "Lu.Re", title: "Hourglass", album: "Ohm Resistance", genre: "Dub Techno",
             bpm: 129.0, key: "1A", energy: 2, seconds: 412.0, inks: [0x6C7BC9, 0xD9A7C7, 0xFFFFFF] },
];

/// The sections every record is given, as fractions of its length, before they
/// are put on the nearest eight bars. Not measured — made up, and made up the
/// same way every time, so the phrase strip in a screenshot is the same strip
/// next time.
const ARRANGEMENT: [(f64, f64, &str); 7] = [
    (0.00, 0.10, "intro"),
    (0.10, 0.22, "build"),
    (0.22, 0.42, "drop"),
    (0.42, 0.54, "break"),
    (0.54, 0.64, "build"),
    (0.64, 0.88, "drop"),
    (0.88, 1.00, "outro"),
];

/// What the records sing, as fractions of their length. The hook lands on
/// each of the two drops, which is what makes it the hook — the panel that
/// shows what a track keeps saying has nothing to show without words, and a
/// screenshot of an empty section says the feature is broken.
const SUNG: [(f64, &str); 6] = [
    (0.14, "walking through the city at night"),
    (0.24, "hold me closer now"),
    (0.46, "nothing here but the lights and us"),
    (0.66, "hold me closer now"),
    (0.80, "hold me closer now"),
    (0.92, "nothing here but the lights and us"),
];

fn main() -> anyhow::Result<()> {
    let into = match std::env::args().nth(1) {
        Some(dir) => PathBuf::from(dir),
        None => {
            eprintln!("usage: demo_library <dir>");
            std::process::exit(2);
        }
    };
    // Everything below asks `data_dir()` where things go, so this is set before
    // anything else runs rather than threaded through.
    //
    // SAFETY: single-threaded, before any thread that might read the
    // environment has been started.
    unsafe { std::env::set_var("BOOTH_DATA_DIR", &into) };
    let audio_dir = into.join("music");
    std::fs::create_dir_all(&audio_dir)?;

    let mut library = Library::new();
    for (at, record) in RECORDS.iter().enumerate() {
        let path = audio_dir.join(format!("{} - {}.flac", record.artist, record.title));
        write_tone(&path, record, at)?;
        let id = library.add(&path);
        fill_in(library.get_mut(id).expect("just added"), record);
        let bands = picture(record);
        booth::library::cache_waveform(id, std::slice::from_ref(&path), &bands)?;
    }

    // Two lists and a folder, so the sidebar shows a tree rather than a column.
    library.add_playlist("Saturday", "").map_err(anyhow::Error::msg)?;
    library.add_playlist("Warm up", "Nights").map_err(anyhow::Error::msg)?;
    let all: Vec<u32> = library.tracks.iter().map(|t| t.id).collect();
    library.playlists[0].tracks = all.clone();
    library.playlists[1].tracks = all.iter().copied().take(4).collect();

    // A drive with something to do, because "8 to add" is the number the dock
    // exists for and a drive that is up to date shows none of it.
    let drive_path = into.join("TRANSCEND");
    std::fs::create_dir_all(drive_path.join("Contents"))?;
    library.drives.push(Drive {
        label: "TRANSCEND".into(),
        path: drive_path,
        playlists: vec!["Saturday".into()],
        ..Drive::default()
    });

    library.save(&Library::default_path())?;
    // The library folder is where the demo's own files are, so the inspector
    // reads as a collection somebody keeps rather than one pointed at a
    // stranger's disk — "no local copy" on every row is a true thing to say
    // about a fixture and a misleading thing to photograph.
    let config = Config { library_path: audio_dir, ..Config::default() };
    config.save(&Config::path())?;
    println!("{}", into.display());
    Ok(())
}

/// Where each section starts and ends, in milliseconds: on the line every
/// eight bars, which is where a record changes, and where the flags over the
/// waveform are seen to stand on the beat.
fn sections(record: &Record) -> Vec<(u32, u32, &'static str)> {
    let eight = 32.0 * 60_000.0 / record.bpm;
    let total = record.seconds * 1000.0;
    let line = |fraction: f64| match fraction {
        1.0 => total as u32,
        _ => ((total * fraction / eight).round() * eight) as u32,
    };
    ARRANGEMENT.iter().map(|(from, to, kind)| (line(*from), line(*to), *kind)).collect()
}

fn fill_in(track: &mut Track, record: &Record) {
    let (seconds, bpm) = (record.seconds, record.bpm);
    track.artist = record.artist.into();
    track.title = record.title.into();
    track.album = record.album.into();
    track.genre = record.genre.into();
    track.year = Some(2019);
    track.duration_secs = seconds;
    track.format = "flac".into();
    track.sample_rate = 44_100;
    track.channels = 2;
    track.bitrate_kbps = 1000;
    track.bytes = (seconds * 125_000.0) as u64;
    track.bpm = bpm;
    track.grid_confidence = 6.0;
    track.has_grid = true;
    track.downbeat_ms = Some(0);
    track.beats = (seconds * bpm / 60.0) as usize;
    track.key = record.key.into();
    track.key_confidence = 0.9;
    track.energy = record.energy;
    track.analyzed = true;
    track.loudness_lufs = Some(-8.4);
    track.peak_dbtp = Some(-0.9);
    track.added = 1_726_000_000;
    track.play_count = 3;

    let total = seconds * 1000.0;
    let sections = sections(record);
    track.phrases = sections
        .iter()
        .map(|&(start_ms, end_ms, kind)| Phrase { start_ms, end_ms, kind: kind.to_string() })
        .collect();

    // The shape a prepared record actually has: a named memory cue on every
    // section, and a button on each place somebody would press to get to. The
    // names are the ones the analyser writes — numbered within their own kind —
    // so the picture shows what a track off this program looks like rather than
    // something arranged for it.
    let cue = |letter: u8, time_ms: u32, label: &str| CueMark {
        letter,
        time_ms,
        label: label.to_string(),
        color: booth::job::cue_color(letter),
        loop_end_ms: None,
        yours: false,
    };
    track.cues.clear();
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for &(start_ms, _, kind) in &sections {
        let word = match kind {
            "intro" => "Intro",
            "build" => "Build",
            "break" => "Break",
            "drop" => "Drop",
            _ => "Outro",
        };
        let count = match seen.iter_mut().find(|(name, _)| *name == word) {
            Some((_, count)) => {
                *count += 1;
                *count
            }
            None => {
                seen.push((word, 1));
                1
            }
        };
        track.cues.push(match start_ms {
            0 => cue(0, 0, "Start"),
            _ => cue(0, start_ms, &format!("{word} {count}")),
        });
    }
    track.cues.push(cue(0, total as u32, "End"));

    // The eight, by the rules in docs/cue-rules.md: the hook, the break, the
    // line sung next most often, the main drop, the two builds, and a loop of
    // two bars on each of the last two sections.
    let sung = |at: usize| (total * SUNG[at].0) as u32;
    let starts = |at: usize| sections[at].0;
    track.cues.extend([
        cue(1, sung(1), SUNG[1].1),
        cue(2, starts(3), "Break"),
        cue(3, sung(2), SUNG[2].1),
        cue(4, starts(5), "Drop"),
        cue(5, starts(1), "Build"),
        cue(6, starts(4), "Build"),
    ]);
    let two_bars = (8.0 * 60_000.0 / bpm) as u32;
    for (letter, start_ms, name) in
        [(7, starts(5) + 8 * two_bars, "Drop loop"), (8, starts(6), "Outro loop")]
    {
        let looped = Some(start_ms + two_bars);
        track.cues.push(CueMark { loop_end_ms: looped, ..cue(letter, start_ms, name) });
    }
    track.cues.sort_by_key(|cue| (cue.letter, cue.time_ms));

    // And what a recogniser made of the vocal stem, with the analysis over it
    // worked out the way the window works it out rather than written in here.
    track.lyrics = SUNG
        .iter()
        .map(|(at, text)| Lyric {
            start_ms: (total * at) as u32,
            end_ms: (total * at) as u32 + 2_400,
            text: (*text).to_string(),
        })
        .collect();
    track.lyrics_aligned = true;
    track.refrains =
        booth::library::refrains_from(&track.lyrics, booth::library::WordsFrom::Recogniser);
}

/// A three-band picture with the shape of the arrangement above, at the hundred
/// and fifty columns a second a measured one has.
///
/// Made rather than measured: the point is a window that looks like a window,
/// and a real analysis of a sine tone draws a flat bar. The deck shows thirty-two
/// beats of it at a time, so it is made a beat at a time: a kick that falls
/// away, a bass line after it, a hat between, and a clap on the two and the
/// four.
fn picture(record: &Record) -> Vec<u8> {
    const COLUMNS_A_SECOND: f64 = 150.0;
    /// As loud as a measured one gets, of the 127 there are.
    const LOUDEST: f64 = 104.0;
    let sections = sections(record);
    // How far a sound has died away, this long after it was struck.
    let struck = |since: f64, dies: f64| if since < 0.0 { 0.0 } else { (-since * dies).exp() };

    let columns = (record.seconds * COLUMNS_A_SECOND) as usize;
    let mut bands = Vec::with_capacity(columns * 3);
    // The same noise every time: it is there so that no two beats are quite
    // the same, and so are not a pattern with a moire in it.
    let mut noise = 0x2545_F491_4F6C_DD1Du64;
    for column in 0..columns {
        let at_ms = column as f64 / COLUMNS_A_SECOND * 1000.0;
        let beats = at_ms * record.bpm / 60_000.0;
        let (beat, into) = (beats as u64, beats.fract());
        let (start, end, kind) = sections
            .iter()
            .copied()
            .find(|(start, end, _)| (*start as f64..*end as f64).contains(&at_ms))
            .unwrap_or((0, 1, "outro"));
        let through = (at_ms - start as f64) / f64::from(end - start).max(1.0);

        // How much of each there is: the kick, the bass, the hats, the chords.
        let (kick, bass, hats, chords) = match kind {
            "intro" => (0.75, 0.0, 0.35 + 0.35 * through, 0.10),
            "build" => (0.80, 0.45, 0.70, 0.20 + 0.45 * through),
            "drop" => (1.00, 0.90, 1.00, 0.45),
            "break" => (0.00, 0.15, 0.20, 0.75),
            _ => (0.80, 0.35, 0.60 * (1.0 - through), 0.10),
        };
        // The kick is left out of the last bar of a build, which is how a room
        // knows what is about to happen.
        let bars_left = f64::from(end) - at_ms;
        let kick = match kind == "build" && bars_left < 4.0 * 60_000.0 / record.bpm {
            true => 0.0,
            false => kick,
        };
        let clap = if beat % 2 == 1 { hats } else { 0.0 };
        let swell = 0.75 + 0.25 * (beats / 8.0 * std::f64::consts::TAU).sin();

        let low = kick * struck(into, 2.6)
            + bass * 0.55 * (struck(into - 0.25, 4.0) + struck(into - 0.5, 3.0)).min(1.0);
        let mid = 0.62 * kick * struck(into, 9.0)
            + 0.30 * hats * struck(into - 0.5, 7.0)
            + 0.55 * clap * struck(into, 6.0)
            + 0.42 * chords * swell;
        let high = 0.16 * kick * struck(into, 14.0)
            + 0.34 * hats * struck(into - 0.5, 9.0)
            + 0.16 * hats * (struck(into - 0.25, 12.0) + struck(into - 0.75, 12.0))
            + 0.26 * clap * struck(into, 10.0)
            + 0.10 * chords * swell;
        noise ^= noise << 13;
        noise ^= noise >> 7;
        noise ^= noise << 17;
        let grain = 0.90 + 0.10 * (noise % 1000) as f64 / 1000.0;
        for level in [low, mid, high] {
            bands.push((level * grain * LOUDEST).clamp(0.0, 126.0) as u8);
        }
    }
    bands
}

/// A sleeve: the ground running from one colour to another, and one of five
/// things drawn on it.
fn sleeve(record: &Record, which: usize) -> anyhow::Result<Vec<u8>> {
    const SIDE: u32 = 600;
    let ink = |hex: u32| [16, 8, 0].map(|shift| f64::from((hex >> shift) & 0xFF));
    let [from, to, on] = record.inks.map(ink);
    let mix = |a: [f64; 3], b: [f64; 3], much: f64| {
        let much = much.clamp(0.0, 1.0);
        [0, 1, 2].map(|part| a[part] + (b[part] - a[part]) * much)
    };
    // One inside, nothing outside, and about a pixel of each between them.
    let inside = |distance: f64| (0.5 - distance * f64::from(SIDE) / 2.0).clamp(0.0, 1.0);

    let art = image::RgbImage::from_fn(SIDE, SIDE, |x, y| {
        // From minus one to one, across and down.
        let [across, down] = [x, y].map(|at| (f64::from(at) + 0.5) / f64::from(SIDE) * 2.0 - 1.0);
        let ground = mix(from, to, (across * 0.45 + down + 1.45) / 2.9);
        let circle = |cx: f64, cy: f64, radius: f64| (across - cx).hypot(down - cy) - radius;
        let drawn = match which % 5 {
            // A disc with bars across the lower half of it, each wider than
            // the last.
            0 => {
                let cut = (down - 0.02) * 6.0;
                let gap = cut.fract() - 1.0 + (cut.floor() + 1.0) * 0.13;
                match cut > 0.0 {
                    true => inside(circle(0.0, -0.08, 0.62)) * inside(-(gap + 0.5) / 6.0),
                    false => inside(circle(0.0, -0.08, 0.62)),
                }
            }
            // Rings, off the middle.
            1 => {
                let out = circle(-0.35, 0.3, 0.0);
                inside(((out * 5.0).fract() - 0.5).abs() / 5.0 - 0.045) * inside(out - 1.3)
            }
            // Half of a disc against the other half, a step out of line.
            2 => match across < 0.0 {
                true => inside(circle(0.0, -0.14, 0.58)),
                false => inside(circle(0.0, 0.14, 0.58)),
            },
            // Lines that lean, and get wider from one side to the other.
            3 => {
                let lean = (across + down * 0.5 + 2.0) * 3.0;
                let wide = 0.08 + 0.10 * (across + 1.0);
                inside(((lean.fract() - 0.5).abs() - wide) / 3.0)
            }
            // Dots, growing toward the middle.
            _ => {
                let cell = |at: f64| (at * 4.5).rem_euclid(1.0) - 0.5;
                let near = 1.0 - (across.hypot(down) / 1.3).min(1.0);
                inside((cell(across).hypot(cell(down)) - 0.44 * near) / 4.5)
            }
        };
        image::Rgb(mix(ground, on, drawn).map(|part| part.round() as u8))
    });
    let mut out = Vec::new();
    let jpeg = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    art.write_with_encoder(jpeg)?;
    Ok(out)
}

/// A few seconds of quiet tone, so the row's file exists and can be opened,
/// with the record's names and its sleeve in it.
///
/// Short whatever the record's length says: nothing plays these, and seven
/// minutes a row is a lot of scratch for no picture at all.
fn write_tone(path: &Path, record: &Record, which: usize) -> anyhow::Result<()> {
    if path.exists() {
        return Ok(());
    }
    let rate = 44_100;
    let tone: Vec<f32> = (0..rate * 2)
        .map(|frame| (frame as f32 / rate as f32 * 220.0 * std::f32::consts::TAU).sin() * 0.12)
        .collect();
    let audio = Audio::new(rate, vec![tone.clone(), tone])?;
    write_file(path, &audio, Codec::Flac, &EncodeOptions::default())?;
    let said = Metadata {
        title: Some(record.title.into()),
        artist: Some(record.artist.into()),
        album: Some(record.album.into()),
        genre: Some(record.genre.into()),
        date: Some("2019".into()),
        ..Metadata::default()
    };
    let sleeve = coverart::identify(sleeve(record, which)?);
    write_tags(path, &said, OnExisting::Overwrite, sleeve.as_ref())?;
    Ok(())
}
