//! Whether what is written beside a file comes where its sound does on a
//! player, whatever kind of file carries it.
//!
//! A player counts an mp3 from a twentieth of a second before its sound: see
//! `audio::decode::lead_in`. One recording in a WAV and in an mp3 is therefore
//! two sets of numbers, and a drive that gives them the same one has every cue
//! on one of them off the beat.

use std::path::{Path, PathBuf};

use booth_cli::audio::encode::{write_file, Codec, EncodeOptions};
use booth_cli::audio::Audio;
use booth_cli::cli::ExportArgs;
use booth_cli::commands;
use booth_cli::compat::Player;
use booth_cli::export::{Cue, CueKind, Prep};
use booth_cli::rekordbox::anlz::{self, Analysis};
use booth_cli::report::Collected;

const RATE: u32 = 44_100;

/// What a player plays of an mp3 made here before its sound, to the
/// millisecond.
const LEAD_MS: u32 = 51;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("booth-starts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// A kick on every beat at 120, from half a second in.
    fn song(&self, name: &str) -> PathBuf {
        let mut plane = vec![0.0f32; RATE as usize * 24];
        for beat in 0..46 {
            let from = RATE as usize / 2 * (beat + 1);
            for (i, sample) in plane[from..].iter_mut().take(RATE as usize / 5).enumerate() {
                let t = i as f32 / RATE as f32;
                *sample += 0.8 * (-30.0 * t).exp() * (2.0 * std::f32::consts::PI * 55.0 * t).sin();
            }
        }
        let codec = if name.ends_with(".mp3") { Codec::Mp3 } else { Codec::Wav };
        let path = self.0.join(name);
        let audio = Audio::new(RATE, vec![plane.clone(), plane]).unwrap();
        write_file(&path, &audio, codec, &EncodeOptions::default()).unwrap();
        path
    }

    /// Write a drive and give back what is on it for each file, by its name.
    fn export(&self, args: ExportArgs) -> Vec<(String, Analysis, Vec<u8>)> {
        let drive = self.0.join("USB");
        let _ = std::fs::remove_dir_all(&drive);
        let args = ExportArgs { drive: Some(drive.clone()), no_onelibrary: true, ..args };
        commands::export(&args, &Collected::new()).expect("export failed");
        let mut found = Vec::new();
        analyses(&drive.join("PIONEER"), &mut found);
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn analyses(under: &Path, found: &mut Vec<(String, Analysis, Vec<u8>)>) {
    for entry in std::fs::read_dir(under).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            analyses(&path, found);
        } else if path.extension().is_some_and(|e| e == "DAT") {
            let ext = std::fs::read(path.with_extension("EXT")).unwrap();
            let read = anlz::read_files(&std::fs::read(&path).unwrap(), Some(&ext)).unwrap();
            let name = read.path.rsplit('/').next().unwrap().to_string();
            found.push((name, read, ext));
        }
    }
}

fn args(inputs: &[&PathBuf]) -> ExportArgs {
    let mut args = ExportArgs::defaults();
    args.input.inputs = inputs.iter().map(|path| path.to_path_buf()).collect();
    args
}

/// A hot cue and a loop on a grid whose first downbeat is 40 ms in.
fn prep() -> Prep {
    Prep {
        bpm: Some(120.0),
        downbeat_ms: Some(40),
        cues: vec![Cue::hot(1, 4_040), Cue::hot(2, 8_040).looping(10_040)],
        ..Prep::default()
    }
}

fn cues(analysis: &Analysis) -> Vec<(u32, Option<u32>)> {
    let end = |kind| match kind {
        CueKind::Loop { end_ms } => Some(end_ms),
        CueKind::Point => None,
    };
    analysis.cues.iter().map(|cue| (cue.time_ms, end(cue.kind))).collect()
}

/// The first column of the detailed waveform with anything in it: a hundred and
/// fifty to a second, five bits of height to a byte.
fn first_drawn(ext: &[u8]) -> usize {
    let at = ext.windows(4).position(|four| four == b"PWV3").unwrap();
    let word = |from: usize| u32::from_be_bytes(ext[from..from + 4].try_into().unwrap()) as usize;
    ext[at + word(at + 4)..at + word(at + 8)].iter().position(|column| column & 31 > 3).unwrap()
}

#[test]
fn a_file_copied_as_it_is_takes_its_cues_as_they_are() {
    let scratch = Scratch::new("copied");
    for name in ["a.wav", "a.mp3"] {
        let song = scratch.song(name);
        let drive =
            scratch.export(ExportArgs { prepared: vec![(song.clone(), prep())], ..args(&[&song]) });
        let (_, found, _) = &drive[0];
        assert_eq!(cues(found), [(4_040, None), (8_040, Some(10_040))], "{name}");
        assert_eq!(found.grid.beats[0].time_ms, 40, "{name}");
    }
}

#[test]
fn what_is_measured_for_a_drive_is_where_the_player_will_hear_it() {
    let scratch = Scratch::new("measured");
    let (wav, mp3) = (scratch.song("one.wav"), scratch.song("two.mp3"));
    let drive = scratch.export(args(&[&wav, &mp3]));
    let [(_, one, one_drawn), (_, two, two_drawn)] = drive.as_slice() else {
        panic!("{} files on the drive", drive.len())
    };
    // Both have a beat every 500 ms, so how far one is behind the other is
    // what is left over.
    let behind = (two.grid.beats[4].time_ms + 500 - one.grid.beats[4].time_ms % 500) % 500;
    assert!(behind.abs_diff(LEAD_MS) <= 6, "the beats are {behind} ms later in the mp3");
    let columns = first_drawn(two_drawn) - first_drawn(one_drawn);
    assert!((7..=9).contains(&columns), "the waveform is {columns} columns later in the mp3");
}

#[test]
fn a_file_made_into_an_mp3_for_an_older_player_has_its_cues_moved_with_its_sound() {
    let scratch = Scratch::new("made");
    let song = scratch.song("a.wav");
    // A nexus deck takes a WAV and no FLAC.
    let flac = song.with_extension("flac");
    let audio = booth_cli::audio::decode::decode_file(&song).unwrap();
    write_file(&flac, &audio, Codec::Flac, &EncodeOptions::default()).unwrap();
    let drive = scratch.export(ExportArgs {
        player: Player::Cdj2000Nexus,
        prepared: vec![(flac.clone(), prep())],
        ..args(&[&flac])
    });
    let (name, found, _) = &drive[0];
    assert_eq!(name, "a.mp3");
    let later = |ms: u32| ms + LEAD_MS;
    assert_eq!(
        cues(found),
        [(later(4_040), None), (later(8_040), Some(later(10_040)))],
        "in an mp3 they come where the sound does"
    );
    assert_eq!(found.grid.beats[0].time_ms, later(40));
}

#[test]
fn a_stem_has_its_records_cues_where_its_own_file_has_the_sound() {
    let scratch = Scratch::new("stem");
    let (record, stem) = (scratch.song("record.mp3"), scratch.song("record-vocals.wav"));
    let drive = scratch.export(ExportArgs {
        companions: vec![(stem.clone(), record.clone())],
        prepared: vec![(record.clone(), prep())],
        ..args(&[&record, &stem])
    });
    let of = |wanted: &str| &drive.iter().find(|(name, ..)| name == wanted).unwrap().1;
    assert_eq!(cues(of("record.mp3")), [(4_040, None), (8_040, Some(10_040))]);
    let sooner = |ms: u32| ms - LEAD_MS;
    assert_eq!(
        cues(of("record-vocals.wav")),
        [(sooner(4_040), None), (sooner(8_040), Some(sooner(10_040)))]
    );
    // Its first downbeat would come 11 ms before the file does, so the first
    // one it can have is a bar along.
    assert_eq!(of("record-vocals.wav").grid.beats[0].time_ms, 2_000 - 11);
}
