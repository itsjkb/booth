//! Import from Apple Music: choosing which of its playlists come in, bringing
//! them, and taking that back.
//!
//! Music's playlists are read twice over. The names first, which takes a
//! couple of seconds and is enough to choose from, and then only what is in
//! the ticked ones: somebody with ten years of playlists who wants last
//! week's should not wait for all of them.
//!
//! A playlist already here is added to and never cut down or put in Music's
//! order. It may have been worked on since, and a track taken out of it here
//! was taken out by somebody.

use std::time::{Duration, Instant};

use super::*;
use crate::apple_music::{Contained, Listed};

/// How long taking it back is offered. Longer than a removal's, because the
/// new files are read first and it waits for that.
const STANDS_FOR: Duration = Duration::from_secs(180);

/// What the sheet knows.
#[derive(Clone, Debug, Default)]
pub(super) struct AppleSheet {
    /// Music's playlists, or why it would not say. `None` while it is asked.
    lists: Option<Result<Vec<Listed>, String>>,
    /// The ticked ones, by Music's id.
    ticked: std::collections::HashSet<String>,
}

/// What an import changed, which is what taking it back undoes.
#[derive(Clone, Debug)]
pub(super) struct Brought {
    said: String,
    until: Instant,
    /// Each playlist it touched, whether it made it, and what it put in.
    lists: Vec<(String, bool, Vec<u32>)>,
    /// The tracks the collection did not have.
    tracks: Vec<u32>,
}

impl App {
    /// The item in **Add music**. Left out where there is no Music to ask.
    pub(super) fn apple_music_item(&mut self, ui: &mut Ui) {
        if crate::apple_music::here()
            && ui
                .button("Import from Apple Music\u{2026}")
                .on_hover_text(
                    "Choose playlists in the Music app to bring across. Opens Music if it is \
                     not running, and only reads from it.",
                )
                .clicked()
        {
            self.open_apple_music();
            ui.close();
        }
    }

    fn open_apple_music(&mut self) {
        self.apple_music = Some(AppleSheet::default());
        self.start(Job::AppleMusicLists);
    }

    /// Music has said what it has, or would not.
    pub(super) fn apple_music_listed(&mut self, lists: Result<Vec<Listed>, String>) {
        // Closed while it was being asked.
        let Some(sheet) = &mut self.apple_music else { return };
        if let Ok(lists) = &lists {
            // The new ones, which is what somebody comes back for.
            sheet.ticked = lists
                .iter()
                .filter(|list| list.total > 0)
                .filter(|list| !self.library.playlists.iter().any(|p| p.name == list.name))
                .map(|list| list.id.clone())
                .collect();
        }
        sheet.lists = Some(lists);
    }

    pub(super) fn apple_music_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut sheet) = self.apple_music.clone() else { return };
        let mut open = true;
        let mut go = false;
        let mut again = false;
        let mut cancel = false;
        let here: std::collections::HashMap<&str, usize> =
            self.library.playlists.iter().map(|p| (p.name.as_str(), p.tracks.len())).collect();

        choice::sheet(ctx, "apple-music", "Import from Apple Music")
            .open(&mut open)
            .resizable(false)
            .default_width(460.0)
            .frame(sheet_frame())
            .show(ctx, |ui| {
                let AppleSheet { lists, ticked } = &mut sheet;
                match lists {
                    None => {
                        ui.label("Asking Music for its playlists\u{2026}");
                        hint(
                            ui,
                            "The first time, macOS asks whether Booth may control Music. Booth \
                             only reads your playlists: it changes nothing in Music.",
                        );
                    }
                    Some(Err(said)) => {
                        ui.label(RichText::new(said.as_str()).color(theme::alert()));
                        ui.add_space(8.0);
                        again = ui
                            .button("Try again")
                            .on_hover_text("Ask Music for its playlists again.")
                            .clicked();
                    }
                    Some(Ok(lists)) if lists.is_empty() => {
                        ui.label("Music has no playlists of yours.");
                    }
                    Some(Ok(lists)) => {
                        let full = || lists.iter().filter(|list| list.total > 0);
                        ui.horizontal(|ui| {
                            if ui
                                .small_button("New ones")
                                .on_hover_text("Tick the playlists Booth does not have.")
                                .clicked()
                            {
                                *ticked = full()
                                    .filter(|list| !here.contains_key(list.name.as_str()))
                                    .map(|list| list.id.clone())
                                    .collect();
                            }
                            if ui
                                .small_button("All")
                                .on_hover_text("Tick every playlist with something in it.")
                                .clicked()
                            {
                                *ticked = full().map(|list| list.id.clone()).collect();
                            }
                            if ui
                                .small_button("None")
                                .on_hover_text("Take every tick away.")
                                .clicked()
                            {
                                ticked.clear();
                            }
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                            ui.set_min_width(430.0);
                            let mut folder = "";
                            for list in lists.iter() {
                                if list.folder != folder {
                                    folder = &list.folder;
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(folder).color(theme::dim()).strong());
                                }
                                apple_music_row(ui, list, here.get(list.name.as_str()), ticked);
                            }
                        });
                        ui.add_space(8.0);
                        hint(
                            ui,
                            "A playlist Booth already has gets the tracks it is missing, at the \
                             end; nothing is taken out of it. Your files stay as they are.",
                        );
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if let Some(Ok(_)) = lists {
                        go = ui
                            .add_enabled(
                                !ticked.is_empty(),
                                egui::Button::new(format!(
                                    "Import {}",
                                    plural(ticked.len(), "playlist")
                                )),
                            )
                            .on_hover_text("Bring the ticked playlists across.")
                            .clicked();
                    }
                    cancel = ui
                        .button("Cancel")
                        .on_hover_text("Close this and import nothing.")
                        .clicked();
                });
            });

        if again {
            self.open_apple_music();
        } else if go {
            self.apple_music = None;
            let Some(Ok(lists)) = sheet.lists else { return };
            let wanted: Vec<Listed> =
                lists.into_iter().filter(|list| sheet.ticked.contains(&list.id)).collect();
            crate::info!("Apple Music: reading {}", plural(wanted.len(), "playlist"));
            let known = self.own_files().map(|(path, _)| path.clone()).collect();
            self.start(Job::AppleMusic { wanted, known });
        } else if cancel || !open {
            self.apple_music = None;
        } else {
            self.apple_music = Some(sheet);
        }
    }

    /// Every track that is a file of its own. A stem carries its track's path.
    fn own_files(&self) -> impl Iterator<Item = (&PathBuf, u32)> {
        self.library.tracks.iter().filter(|t| t.parent.is_none()).map(|t| (&t.path, t.id))
    }

    /// Put what was read into the collection, and read the files that are new.
    pub(super) fn merge_apple_music(&mut self, read: Vec<Contained>) {
        let mut by_path: std::collections::HashMap<PathBuf, u32> =
            self.own_files().map(|(path, id)| (path.clone(), id)).collect();
        let mut brought = Brought {
            said: String::new(),
            until: Instant::now() + STANDS_FOR,
            lists: Vec::new(),
            tracks: Vec::new(),
        };
        let mut new_files = Vec::new();
        let without: usize = read.iter().map(|list| list.without).sum();

        for list in read {
            let ids: Vec<u32> = list
                .files
                .into_iter()
                .map(|path| {
                    *by_path.entry(path).or_insert_with_key(|path| {
                        let id = self.library.add(path);
                        new_files.push(path.clone());
                        brought.tracks.push(id);
                        id
                    })
                })
                .collect();
            if ids.is_empty() {
                continue;
            }
            // By name and not by folder: a name is what a playlist is known by
            // here, and one filed somewhere else since is still that playlist.
            let playlists = &mut self.library.playlists;
            match playlists.iter_mut().find(|p| p.name == list.name) {
                Some(ours) => {
                    let new: Vec<u32> =
                        ids.into_iter().filter(|id| !ours.tracks.contains(id)).collect();
                    ours.tracks.extend(&new);
                    if !new.is_empty() {
                        brought.lists.push((list.name, false, new));
                    }
                }
                None => {
                    playlists.push(Playlist {
                        name: list.name.clone(),
                        folder: list.folder,
                        tracks: ids.clone(),
                    });
                    brought.lists.push((list.name, true, ids));
                }
            }
        }

        let made = brought.lists.iter().filter(|(_, made, _)| *made).count();
        let grown = brought.lists.len() - made;
        let mut parts = Vec::new();
        if made > 0 {
            parts.push(format!("{} added", plural(made, "playlist")));
        }
        if grown > 0 {
            parts.push(format!("{} added to", plural(grown, "playlist")));
        }
        if !brought.tracks.is_empty() {
            parts.push(format!("{} new to Booth", plural(brought.tracks.len(), "track")));
        }
        if parts.is_empty() {
            parts.push("nothing new".into());
        }
        if without > 0 {
            parts.push(format!("{} left out, with no music file here", plural(without, "track")));
        }
        brought.said = format!("Apple Music: {}", parts.join(" \u{b7} "));
        self.note(brought.said.clone(), theme::go());
        if !brought.lists.is_empty() {
            self.brought = Some(brought);
        }
        // Their names, lengths and tags, read as for any file that is added.
        if !new_files.is_empty() {
            self.import(new_files);
        }
        self.save();
        self.replan();
        self.pending_rebuild = true;
    }

    /// Take the last import back out.
    fn undo_apple_music(&mut self) {
        let Some(brought) = self.brought.take() else { return };
        for (name, made, ids) in &brought.lists {
            let Some(list) = self.library.playlists.iter_mut().find(|p| p.name == *name) else {
                continue;
            };
            list.tracks.retain(|id| !ids.contains(id));
            // Unless something else has been put in it since.
            if *made && list.tracks.is_empty() {
                self.library.remove_playlist(name);
                if self.playlist == *name {
                    self.view = View::All;
                    self.playlist.clear();
                }
            }
        }
        // And unless somebody has put one of the new tracks somewhere else.
        for id in brought.tracks {
            if !self.library.playlists.iter().any(|list| list.tracks.contains(&id)) {
                self.library.remove(id);
            }
        }
        self.note("took back the import from Apple Music", theme::text());
        self.save();
        self.replan();
        self.rebuild();
    }

    /// The offer to, over the list, while it stands.
    pub(super) fn brought_line(&mut self, ui: &mut Ui) {
        let Some(brought) = &self.brought else { return };
        let left = brought.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.brought = None;
            return;
        }
        ui.ctx().request_repaint_after(left);
        let mut undo = false;
        // Not while files are being read: each would be put back as it landed.
        let idle = !self.running();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&brought.said).color(theme::text()));
            undo = ui
                .add_enabled(idle, egui::Button::new(RichText::new("Undo import").strong()))
                .on_hover_text(
                    "Takes the playlists and new tracks back out of Booth. The files stay where \
                     they are.",
                )
                .on_disabled_hover_text("Waits for the job that is running.")
                .clicked();
        });
        ui.add_space(2.0);
        if undo {
            self.undo_apple_music();
        }
    }
}

/// One playlist, with what importing it would do beside it.
fn apple_music_row(
    ui: &mut Ui,
    list: &Listed,
    here: Option<&usize>,
    ticked: &mut std::collections::HashSet<String>,
) {
    ui.horizontal(|ui| {
        let mut on = ticked.contains(&list.id);
        let tick = ui
            .add_enabled(list.total > 0, egui::Checkbox::new(&mut on, list.name.as_str()))
            .on_hover_text("Bring this playlist across.")
            .on_disabled_hover_text("There is nothing in this one.");
        if tick.changed() {
            match on {
                true => ticked.insert(list.id.clone()),
                false => ticked.remove(&list.id),
            };
        }
        let said = match (list.total, here) {
            (0, _) => "empty".to_string(),
            (n, None) => plural(n, "track"),
            (n, Some(ours)) => format!("{} \u{b7} {ours} in Booth", plural(n, "track")),
        };
        ui.label(RichText::new(said).color(theme::dim()).size(theme::SMALL));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("booth-apple-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        App::assemble(
            Library::new(),
            dir.join("library.json"),
            Config::default(),
            dir.join("config.json"),
            String::new(),
        )
    }

    fn list(name: &str, files: &[&str]) -> Contained {
        Contained {
            name: name.into(),
            folder: "Batches".into(),
            files: files.iter().map(PathBuf::from).collect(),
            without: 0,
        }
    }

    fn listed(id: &str, name: &str, total: usize) -> Listed {
        Listed { id: id.into(), name: name.into(), folder: "Batches".into(), total }
    }

    #[test]
    fn a_new_playlist_comes_in_with_its_folder_and_its_order() {
        let mut app = app("new");
        let b = app.library.add(Path::new("/nowhere/b.mp3"));
        app.merge_apple_music(vec![list("2026-12-24", &["/nowhere/c.mp3", "/nowhere/b.mp3"])]);
        let ours = &app.library.playlists[0];
        assert_eq!((ours.name.as_str(), ours.folder.as_str()), ("2026-12-24", "Batches"));
        assert_eq!(ours.tracks.len(), 2);
        assert_eq!(ours.tracks[1], b, "a track already here was added again");
        assert_eq!(app.library.tracks.len(), 2);
    }

    #[test]
    fn a_playlist_already_here_is_added_to_wherever_it_is_filed_and_nothing_is_taken_out() {
        let mut app = app("grown");
        let [a, z] = ["a", "z"].map(|n| app.library.add(Path::new(&format!("/nowhere/{n}.mp3"))));
        app.library.add_playlist("Peak", "Mine").unwrap();
        app.library.playlists[0].tracks = vec![z, a];
        let theirs = list("Peak", &["/nowhere/a.mp3", "/nowhere/n.mp3"]);
        app.merge_apple_music(vec![theirs.clone()]);
        assert_eq!(app.library.playlists.len(), 1);
        assert_eq!(app.library.playlists[0].folder, "Mine");
        assert_eq!(app.library.playlists[0].tracks[..2], [z, a], "the order here was changed");
        assert_eq!(app.library.playlists[0].tracks.len(), 3);

        let before = app.library.playlists.clone();
        app.merge_apple_music(vec![theirs]);
        assert_eq!(app.library.playlists, before, "a second import changed something");
    }

    #[test]
    fn taking_it_back_leaves_the_collection_as_it_was() {
        let mut app = app("undo");
        let a = app.library.add(Path::new("/nowhere/a.mp3"));
        app.library.add_playlist("Peak", "").unwrap();
        app.library.playlists[0].tracks = vec![a];
        let before = app.library.playlists.clone();
        app.merge_apple_music(vec![
            list("Peak", &["/nowhere/a.mp3", "/nowhere/n.mp3"]),
            list("New", &["/nowhere/n.mp3", "/nowhere/a.mp3"]),
        ]);
        assert_eq!(app.library.tracks.len(), 2);
        app.undo_apple_music();
        assert_eq!(app.library.playlists, before);
        assert_eq!(app.library.tracks.iter().map(|t| t.id).collect::<Vec<_>>(), [a]);
    }

    #[test]
    fn taking_it_back_keeps_what_was_put_to_use_since() {
        let mut app = app("undo-kept");
        app.merge_apple_music(vec![list("New", &["/nowhere/n.mp3"])]);
        let n = app.library.tracks[0].id;
        app.library.add_playlist("Mine", "").unwrap();
        app.library.playlists[1].tracks = vec![n];
        app.undo_apple_music();
        assert!(app.library.get(n).is_some(), "a track in somebody's own playlist went");
        let names: Vec<_> = app.library.playlists.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Mine"]);
    }

    #[test]
    fn the_sheet_opens_with_the_new_playlists_ticked_and_says_what_is_here() {
        use egui_kittest::kittest::Queryable;
        let mut app = app("sheet");
        let a = app.library.add(Path::new("/nowhere/a.mp3"));
        app.library.add_playlist("2016-05", "Batches").unwrap();
        app.library.playlists[0].tracks = vec![a];
        app.apple_music = Some(AppleSheet::default());
        app.apple_music_listed(Ok(vec![
            listed("1", "2016-05", 9),
            listed("2", "2026-12-24", 154),
            listed("3", "CNFTCON", 0),
        ]));
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app: &mut App| app.apple_music_sheet(ctx), app);
        harness.run();
        harness.get_by_label("Import 1 playlist");
        harness.get_by_label("9 tracks \u{b7} 1 in Booth");
        harness.get_by_label("empty");

        harness.get_by_label("2016-05").click();
        harness.run();
        harness.get_by_label("Import 2 playlists");
        harness.get_by_label("All").click();
        harness.run();
        harness.get_by_label("Import 2 playlists");
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.state().apple_music.is_none());
        assert!(!harness.state().running(), "cancelling starts nothing");
    }

    #[test]
    fn a_refusal_is_shown_in_the_sheet_with_a_way_to_try_again() {
        use egui_kittest::kittest::Queryable;
        let mut app = app("refused");
        app.apple_music = Some(AppleSheet::default());
        app.apple_music_listed(Err("macOS has not allowed it".into()));
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_state(|ctx, app: &mut App| app.apple_music_sheet(ctx), app);
        harness.run();
        harness.get_by_label("macOS has not allowed it");
        harness.get_by_label("Try again");
    }
}
