//! Reading playlists out of Apple's Music app.
//!
//! The app is asked, over the scripting interface it has for this. The other
//! ways were tried first. The library on disk is encrypted. Apple's
//! `iTunesLibrary` framework reads it, and refuses a program without a
//! signature it likes: on macOS 26.6 an unsigned one and an ad-hoc signed one
//! were both turned away with `NSCocoaErrorDomain` 4097, which is every copy
//! of Booth somebody builds for themselves. And the XML file Music can export
//! has to be exported again by hand after every change.
//!
//! macOS asks the user once whether Booth may control Music. Booth only reads:
//! see `apple_music.js`, which is all that is ever sent.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use serde::Deserialize;

const SCRIPT: &str = include_str!("apple_music.js");

/// A playlist Music has, before anything in it has been read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    /// Music's own id for it, which a rename does not change.
    pub id: String,
    /// What it is called in Booth: see [`listed`].
    pub name: String,
    /// The folders above it, joined with `/`, as rekordbox's are. Empty at the
    /// top level.
    pub folder: String,
    /// How many tracks, streamed ones included.
    pub total: usize,
}

/// A playlist and the files in it, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contained {
    pub name: String,
    pub folder: String,
    pub files: Vec<PathBuf>,
    /// How many of its tracks have no file here that Booth can take: a
    /// streamed track, a video, a file that has gone.
    pub without: usize,
}

/// Whether there is a Music app to ask.
pub fn here() -> bool {
    cfg!(target_os = "macos")
}

/// Every playlist somebody made, in Music's order. The built-in ones (the
/// whole library, purchases, Genius) and Apple's own are left out.
pub fn list(stop: &dyn Fn() -> bool) -> Result<Vec<Listed>, String> {
    let mut rows = Vec::new();
    ask(&[], stop, &mut |line| {
        rows.push(line);
    })?;
    Ok(listed(rows))
}

/// The files in each of these, `progress` being told after each playlist.
///
/// `known` is where the collection's files are. A file that is one of those
/// comes back as the collection writes it: see [`as_known`].
pub fn read(
    wanted: &[Listed],
    known: &[PathBuf],
    stop: &dyn Fn() -> bool,
    progress: &dyn Fn(usize),
) -> Result<Vec<Contained>, String> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = wanted.iter().map(|list| list.id.as_str()).collect();
    let mut rows: HashMap<String, Contents> = HashMap::new();
    ask(&ids, stop, &mut |line: Contents| {
        rows.insert(line.id.clone(), line);
        progress(rows.len());
    })?;
    let mut lists: Vec<Contained> = wanted
        .iter()
        .filter_map(|list| Some((list, rows.remove(&list.id)?)))
        .map(|(list, found)| {
            // Music lists a track once for each time it was added, and a
            // playlist here holds a track once.
            let mut seen = HashSet::new();
            let taken: Vec<PathBuf> =
                found.files.into_iter().filter(|p| booth_cli::discover::is_library(p)).collect();
            Contained {
                name: list.name.clone(),
                folder: list.folder.clone(),
                without: found.total.saturating_sub(taken.len()),
                files: taken.into_iter().filter(|path| seen.insert(path.clone())).collect(),
            }
        })
        .collect();
    as_known(lists.iter_mut().flat_map(|list| &mut list.files), known);
    Ok(lists)
}

/// A line about a playlist or a folder.
#[derive(Debug, Deserialize)]
struct Row {
    id: String,
    name: String,
    folder: bool,
    parent: String,
    total: usize,
}

/// A line about what is in one.
#[derive(Debug, Deserialize)]
struct Contents {
    id: String,
    total: usize,
    files: Vec<PathBuf>,
}

/// The playlists among these, each with the path to its folder and a name of
/// its own.
///
/// Booth knows a playlist by its name, a drive carries it by its name, and
/// Music lets two have the same one. The second is given its folder's as well,
/// worked out over the whole list rather than the ticked part of it so that it
/// is called the same thing however few are imported.
fn listed(rows: Vec<Row>) -> Vec<Listed> {
    let folders: HashMap<&str, &Row> =
        rows.iter().filter(|row| row.folder).map(|row| (row.id.as_str(), row)).collect();
    let mut names: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for row in rows.iter().filter(|row| !row.folder) {
        let mut path: Vec<&str> = Vec::new();
        let mut above = row.parent.as_str();
        // Counted, so that a tree that loops, which none should, ends.
        while let Some(folder) = folders.get(above).filter(|_| path.len() < folders.len()) {
            path.push(folder.name.trim());
            above = &folder.parent;
        }
        path.reverse();
        let folder = path.join("/");
        let plain = match row.name.trim() {
            "" => "Untitled playlist",
            name => name,
        };
        let mut name = plain.to_string();
        if names.contains(&name) && !folder.is_empty() {
            name = format!("{plain} ({folder})");
        }
        let mut nth = 2;
        while names.contains(&name) {
            name = format!("{plain} {nth}");
            nth += 1;
        }
        names.insert(name.clone());
        out.push(Listed { id: row.id.clone(), name, folder, total: row.total });
    }
    out
}

/// Write each of `files` the way `known` does, where it is one of them.
///
/// The same file has more than one path. An accent is one character or two
/// (`é`, or `e` and a mark), and the two programs kept different ones for 116
/// of the 7,943 tracks this was first tried on: compared as text, each would
/// have come in as a second copy of a track already here. So a path that is
/// not known is asked about by which file on the disk it is.
fn as_known<'a>(files: impl Iterator<Item = &'a mut PathBuf>, known: &[PathBuf]) {
    let exact: HashSet<&Path> = known.iter().map(PathBuf::as_path).collect();
    let mut strange: Vec<&mut PathBuf> =
        files.filter(|path| !exact.contains(path.as_path())).collect();
    if strange.is_empty() {
        return;
    }
    let mut by_file: HashMap<(u64, u64), &PathBuf> = HashMap::new();
    for path in known {
        if let Some(file) = which_file(path) {
            by_file.entry(file).or_insert(path);
        }
    }
    for path in &mut strange {
        if let Some(same) = which_file(path).and_then(|file| by_file.get(&file)) {
            path.clone_from(same);
        }
    }
}

/// The disk a file is on and its number there.
#[cfg(unix)]
fn which_file(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn which_file(_: &Path) -> Option<(u64, u64)> {
    None
}

/// Run the script, handing over each line as it comes.
fn ask<T: for<'de> Deserialize<'de> + Send + 'static>(
    ids: &[&str],
    stop: &dyn Fn() -> bool,
    each: &mut dyn FnMut(T),
) -> Result<(), String> {
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-l", "JavaScript", "-e", SCRIPT]).args(ids);
    lines(command, stop, each)
}

/// The rest of [`ask`], for any program that answers in lines of JSON.
///
/// Read on a thread of its own, because the first time Music is asked macOS
/// puts up a question of its own and nothing arrives until it is answered, and
/// a Cancel has to work while it waits.
fn lines<T: for<'de> Deserialize<'de> + Send + 'static>(
    mut command: Command,
    stop: &dyn Fn() -> bool,
    each: &mut dyn FnMut(T),
) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Music could not be asked for its playlists: {e}"))?;
    let stdout = child.stdout.take().expect("piped above");
    let mut stderr = child.stderr.take().expect("piped above");
    let complaint = std::thread::spawn(move || {
        let mut said = String::new();
        let _ = stderr.read_to_string(&mut said);
        said
    });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            // osascript ends with an empty line of its own.
            if !line.trim().is_empty() && tx.send(serde_json::from_str::<T>(&line)).is_err() {
                break;
            }
        }
    });
    let mut unread = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(line)) => each(line),
            Ok(Err(e)) => unread = Some(e),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if stop() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".into());
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let said = complaint.join().unwrap_or_default();
    if !status.success() {
        return Err(why(&said));
    }
    match unread {
        Some(e) => Err(format!("Music's answer could not be read: {e}")),
        None => Ok(()),
    }
}

/// What osascript's complaint means, said so that somebody can act on it.
fn why(said: &str) -> String {
    // errAEEventNotPermitted.
    if said.contains("-1743") {
        return "macOS has not allowed Booth to read from Music. Turn on Music under Booth in \
                System Settings, Privacy & Security, Automation, then try again. If Booth was \
                started from a terminal, look under the terminal's name instead."
            .into();
    }
    match said.trim() {
        "" => "Music did not answer".into(),
        said => format!("Music did not answer: {said}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, name: &str, folder: bool, parent: &str) -> Row {
        Row { id: id.into(), name: name.into(), folder, parent: parent.into(), total: 1 }
    }

    #[test]
    fn a_playlist_is_given_the_path_of_folders_above_it() {
        let found = listed(vec![
            row("1", "Batches", true, ""),
            row("2", "2026", true, "1"),
            row("3", "December", false, "2"),
            row("4", "Loose", false, ""),
        ]);
        let said: Vec<_> = found.iter().map(|l| (l.name.as_str(), l.folder.as_str())).collect();
        assert_eq!(said, [("December", "Batches/2026"), ("Loose", "")]);
    }

    #[test]
    fn two_playlists_of_one_name_are_told_apart() {
        let found = listed(vec![
            row("1", "Berlin", true, ""),
            row("2", "Warm up", false, ""),
            row("3", "Warm up", false, "1"),
            row("4", "Warm up", false, ""),
        ]);
        let names: Vec<_> = found.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Warm up", "Warm up (Berlin)", "Warm up 2"]);
    }

    #[test]
    fn folders_that_contain_each_other_do_not_hang() {
        let found = listed(vec![
            row("1", "a", true, "2"),
            row("2", "b", true, "1"),
            row("3", "list", false, "1"),
        ]);
        assert_eq!(found.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_reached_by_another_path_is_the_one_the_collection_has() {
        let dir = std::env::temp_dir().join(format!("booth-apple-known-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ours = dir.join("ours.mp3");
        std::fs::write(&ours, b"a").unwrap();
        // A second name for one file, which is what the two ways of writing an
        // accent come to on a Mac's disk and not on every other.
        let theirs = dir.join("theirs.mp3");
        std::fs::hard_link(&ours, &theirs).unwrap();
        let new = dir.join("new.mp3");
        std::fs::write(&new, b"b").unwrap();

        let mut files = vec![new.clone(), theirs, dir.join("gone.mp3")];
        as_known(files.iter_mut(), std::slice::from_ref(&ours));
        assert_eq!(files, [new, ours, dir.join("gone.mp3")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[cfg(unix)]
    #[test]
    fn a_refusal_from_macos_says_where_to_allow_it() {
        let refused = shell("echo 'execution error: Not authorized. (-1743)' >&2; exit 1");
        let said = lines::<Contents>(refused, &|| false, &mut |_| {}).unwrap_err();
        assert!(said.contains("Automation"), "{said}");
    }

    #[cfg(unix)]
    #[test]
    fn an_answer_cut_short_is_an_error_and_not_a_short_playlist() {
        let broken = shell(r#"echo '{"id":"1","total":2,"files":["/a.mp3"'"#);
        assert!(lines::<Contents>(broken, &|| false, &mut |_| {}).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn stopping_does_not_wait_for_an_answer() {
        let started = std::time::Instant::now();
        let slow = shell("exec sleep 20");
        assert!(lines::<Contents>(slow, &|| true, &mut |_| {}).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    #[ignore = "asks the Music app on this Mac: run on purpose with --nocapture"]
    fn the_music_app_lists_its_playlists_and_says_where_their_files_are() {
        let started = std::time::Instant::now();
        let lists = list(&|| false).unwrap();
        eprintln!("{} playlists in {:?}", lists.len(), started.elapsed());
        let started = std::time::Instant::now();
        let read = read(&lists, &[], &|| false, &|_| {}).unwrap();
        let files: usize = read.iter().map(|list| list.files.len()).sum();
        let there = read.iter().flat_map(|l| &l.files).filter(|path| path.exists()).count();
        let without: usize = read.iter().map(|list| list.without).sum();
        eprintln!(
            "{files} files, {there} of them there, {without} without, in {:?}",
            started.elapsed()
        );
        assert_eq!(read.len(), lists.len());
        assert_eq!(there, files);
    }
}
