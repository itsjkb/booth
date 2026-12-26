//! Sending a file to the trash.
//!
//! In one place because of how a Mac does it. Left to itself, the `trash`
//! crate asks Finder over AppleScript, and macOS lets one program drive
//! another only with permission: an app that was refused it, or that never
//! declared why it wants it and so cannot be asked about, has every file
//! refused. The system's own call needs no permission, makes no sound, and on
//! macOS 26 still records where the file came from, so Finder offers
//! **Put Back** for it.

use std::path::Path;

/// Move `path` to the trash, or say why it would not go.
#[cfg(not(test))]
pub fn send(path: &Path) -> Result<(), String> {
    system(path)
}

/// The tests that throw a file away do it to a folder of their own: run
/// against the real trash, every run left its files in somebody's.
#[cfg(test)]
pub fn send(path: &Path) -> Result<(), String> {
    static NTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let nth = NTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let bin = std::env::temp_dir().join(format!("booth-test-trash-{}-{nth}", std::process::id()));
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let went = std::fs::rename(path, bin.join("file")).map_err(|e| e.to_string());
    let _ = std::fs::remove_dir_all(&bin);
    went
}

#[cfg_attr(test, allow(dead_code))]
fn system(path: &Path) -> Result<(), String> {
    #[allow(unused_mut)]
    let mut how = trash::TrashContext::new();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        how.set_delete_method(DeleteMethod::NsFileManager);
    }
    how.delete(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "puts a file in the real trash: run on purpose"]
    fn the_systems_own_trash_takes_a_file_without_asking_finder() {
        let path =
            std::env::temp_dir().join(format!("booth-real-trash-{}.txt", std::process::id()));
        std::fs::write(&path, b"from Booth's tests").unwrap();
        system(&path).unwrap();
        assert!(!path.exists(), "it said the file went, and it is still there");
        assert!(system(&path).is_err(), "a file that is not there cannot have gone");
    }
}
