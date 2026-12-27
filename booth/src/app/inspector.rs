// Modified by itsjkb on 27 December 2026. Changed from jwilkins/booth; see the git history.

//! The selected track. Keep the name, tabs and actions in view when the
//! contents scroll, including in a detached inspector.

use super::*;
use egui::{vec2, Align, Button, Label, Layout, Response, ScrollArea};
use theme::icon;
use workspace::{Inks, Quiet};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    Details,
    Cues,
    Stems,
    Lyrics,
}

impl Tab {
    fn bar(&mut self, ui: &mut Ui) {
        let tabs = [
            (Self::Details, "Details"),
            (Self::Cues, "Cues"),
            (Self::Stems, "Stems"),
            (Self::Lyrics, "Lyrics"),
        ];
        let width = ui.available_width();
        let font = theme::medium((width / 14.5).min(theme::BODY));
        let widths = tabs.map(|(_, name)| {
            ui.painter().layout_no_wrap(name.into(), font.clone(), theme::text()).size().x.ceil()
        });
        let gap = (width - widths.iter().sum::<f32>()) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap.max(0.0);
            ui.spacing_mut().button_padding.x = 0.0;
            let y = ui.cursor().top() + 34.0;
            ui.painter().hline(ui.available_rect_before_wrap().x_range(), y, (1.0, theme::rule()));
            for ((tab, label), wide) in tabs.into_iter().zip(widths) {
                let active = *self == tab;
                let color = if active { theme::text() } else { theme::soft() };
                let title = RichText::new(label).font(font.clone()).color(color);
                let response = ui.add(Button::new(title).frame(false).min_size(vec2(wide, 34.0)));
                if active || response.hovered() {
                    let ink = if active { theme::amber() } else { theme::dim() };
                    ui.painter().hline(response.rect.x_range(), y, (2.0, ink));
                }
                if response.clicked() {
                    *self = tab;
                }
            }
        });
    }
}

fn detail(ui: &mut Ui, label: &str, value: &str) -> Response {
    ui.horizontal(|ui| {
        ui.set_height(ui.spacing().interact_size.y);
        ui.label(RichText::new(label).color(theme::soft()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = if value.is_empty() {
                RichText::new("—").color(theme::dim())
            } else {
                RichText::new(value).color(theme::text())
            };
            ui.add(Label::new(text).truncate())
        })
        .inner
    })
    .inner
}

fn divider(ui: &mut Ui) {
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
}

impl App {
    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        // At minimum height only 250 points remain under the deck. Keep all
        // four main details in view without shrinking the type.
        let compact = ui.available_height() < 310.0;
        if compact {
            ui.spacing_mut().item_spacing.y = 1.0;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Inspector").font(theme::medium(16.0)));
            if !self.config.classic_layout && !self.is_out(Pane::Inspector) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = Quiet::icon(icon::SIDEBAR_SIMPLE, "Hide inspector")
                        .turned()
                        .tall(26.0)
                        .inks(Inks::window());
                    if ui.add(close).on_hover_text("Hide inspector").clicked() {
                        self.config.show_inspector = false;
                        self.layout_moved = true;
                    }
                });
            }
        });
        if !compact {
            ui.add_space(8.0);
        }
        let Some(track) = self.selected_track().cloned() else {
            ui.label(RichText::new("Select a track to see its details.").color(theme::soft()));
            self.editing = None;
            return;
        };

        // A lookup may have filled in the names since the form was opened.
        // Refresh untouched fields together, never write a stale copy back.
        if let Some(mut edit) = self.editing.take() {
            if edit.id == track.id {
                if edit.untouched() {
                    edit = Edit::of(&track);
                }
                self.edit_details(ui, &track, &mut edit);
                self.editing = Some(edit);
                return;
            } else if !edit.untouched() {
                self.apply_edit(edit);
            }
        }

        let title = format!("{}{}", track.browser_title(), track.role.suffix());
        let title = if title.trim().is_empty() { "Untitled" } else { &title };
        let artist = if track.artist.is_empty() { "Unknown artist" } else { &track.artist };
        ui.add(Label::new(RichText::new(title).font(theme::medium(18.0))).truncate());
        ui.add(Label::new(RichText::new(artist).size(14.0).color(theme::soft())).truncate());
        if !compact {
            ui.add_space(6.0);
        }
        self.inspector_tab.bar(ui);
        ui.add_space(if compact { 3.0 } else { 6.0 });

        if !compact {
            ui.spacing_mut().interact_size.y = 23.0;
        }
        // A long lyric must not leave Details scrolled halfway down the file.
        ScrollArea::vertical()
            .id_salt(("inspector", track.id, self.inspector_tab))
            .auto_shrink([false, false])
            .min_scrolled_height(0.0)
            .max_height((ui.available_height() - 60.0).max(0.0))
            .show(ui, |ui| match self.inspector_tab {
                Tab::Details => self.inspector_details(ui, &track),
                Tab::Cues => self.inspector_cues(ui, &track),
                Tab::Stems => self.inspector_stems(ui, &track),
                Tab::Lyrics => self.inspector_lyrics(ui, &track),
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let wide = ui.available_width() - 36.0 - ui.spacing().item_spacing.x;
            let label = RichText::new("Edit details").font(theme::medium(theme::BODY));
            let edit = if wide > 120.0 {
                Button::new((RichText::new(icon::PENCIL_SIMPLE).font(theme::icons(16.0)), label))
            } else {
                Button::new(label)
            }
            .min_size(vec2(wide, 34.0))
            .corner_radius(6);
            let edit = ui.add(edit);
            edit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Edit details")
            });
            if edit.clicked() {
                self.editing = Some(Edit::of(&track));
            }
            let more = ui.add(
                Button::new(RichText::new(icon::DOTS_THREE).font(theme::icons(18.0)))
                    .min_size(vec2(36.0, 34.0))
                    .corner_radius(6),
            );
            more.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Track actions")
            });
            egui::Popup::menu(&more).show(|ui| {
                self.track_jobs(ui, &track, TrackJobs::Menu);
            });
            more.on_hover_text("Track actions");
        });
    }

    fn edit_details(&mut self, ui: &mut Ui, track: &Track, edit: &mut Edit) {
        ui.label(RichText::new("Edit details").font(theme::medium(18.0)));
        ui.add_space(6.0);
        ScrollArea::vertical()
            .id_salt(("edit-details", track.id))
            .auto_shrink([false, false])
            .min_scrolled_height(0.0)
            .max_height((ui.available_height() - 60.0).max(0.0))
            .show(ui, |ui| {
                for (name, value) in [
                    ("Title", &mut edit.names.title),
                    ("Artist", &mut edit.names.artist),
                    ("Album", &mut edit.names.album),
                    ("Year", &mut edit.names.year),
                ] {
                    let caption = ui.label(RichText::new(name).color(theme::soft()));
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .desired_width(f32::INFINITY)
                            .font(theme::sans(theme::BODY)),
                    )
                    .on_hover_text(format!(
                        "Change the track’s {} in the collection",
                        name.to_lowercase()
                    ))
                    .labelled_by(caption.id);
                    ui.add_space(6.0);
                }
                // Writing to the file is a separate act from editing the record,
                // and it is spelled out rather than implied, because it changes
                // somebody's files.
                let taggable =
                    booth_cli::tag::tag_kind(&track.path).is_some_and(|kind| kind.writable());
                if self.config.write_tags != crate::config::WriteTags::Never {
                    ui.label(
                        RichText::new(if !taggable {
                            "The file's own format carries no tags; only the collection changes."
                        } else if self.config.write_tags == crate::config::WriteTags::Fill {
                            "Saving also writes these into the file, where it has nothing."
                        } else {
                            "Saving also overwrites the tags in the file."
                        })
                        .color(theme::dim())
                        .size(theme::SMALL),
                    );
                } else if taggable
                    && ui
                        .button("Write these into the file")
                        .on_hover_text("Rewrites the tag block. The audio is untouched.")
                        .clicked()
                {
                    self.pending.push(Pending::WriteTags(track.id));
                }
            });

        ui.add_space(8.0);
        let changed = edit.differs_from(track);
        ui.horizontal(|ui| {
            let size = vec2((ui.available_width() - ui.spacing().item_spacing.x) * 0.5, 34.0);
            let cancel = if changed { "Revert" } else { "Cancel" };
            if ui.add(Button::new(cancel).min_size(size)).clicked() {
                self.pending.push(Pending::CancelEdit);
            }
            if ui.add_enabled(changed, Button::new("Save").min_size(size)).clicked() {
                self.pending.push(Pending::CommitEdit);
            }
        });
    }

    fn inspector_details(&mut self, ui: &mut Ui, track: &Track) {
        detail(ui, "Album", &track.album);
        detail(ui, "Year", &track.year.map(|year| year.to_string()).unwrap_or_default());
        let tempo = if track.bpm > 0.0 { format!("{:.2} BPM", track.bpm) } else { String::new() };
        detail(ui, "Tempo", &tempo);
        let key = detail(ui, "Key", &track.key);
        if track.key_confidence > 0.0 {
            key.on_hover_text(format!("Key confidence {:.2}", track.key_confidence));
        }

        divider(ui);
        let mut format = track.format.to_uppercase();
        if track.sample_rate > 0 {
            if !format.is_empty() {
                format.push_str(" · ");
            }
            format.push_str(&format!("{} kHz", track.sample_rate as f64 / 1000.0));
        }
        detail(ui, "Format", &format);
        if track.bitrate_kbps > 0 {
            detail(
                ui,
                "Bitrate",
                &format!("{} kbps", workspace::counted(track.bitrate_kbps as usize)),
            );
        }
        if let Some(lufs) = track.loudness_lufs {
            let row = detail(ui, "Loudness", &format!("{lufs:.1} LUFS"));
            if let Some(peak) = track.peak_dbtp {
                row.on_hover_text(format!("True peak {peak:.1} dBTP"));
            }
        }
        if track.bytes > 0 {
            detail(ui, "File size", &sync::bytes(track.bytes));
        }
        if track.duration_secs > 0.0 {
            detail(ui, "Length", &track.duration_text());
        }
        detail(ui, "Folder", &folder_of(&track.path))
            .on_hover_text(track.path.display().to_string());
        self.file_status(ui, track);

        divider(ui);
        let genre = detail(ui, "Genre", &track.genre);
        if track.genre_confidence > 0.0 {
            genre.on_hover_text(format!("Genre confidence {:.2}", track.genre_confidence));
        } else if !track.genre.is_empty() {
            genre.on_hover_text("From the file’s tags");
        }
        let scale = self.config.columns.energy_scale;
        let energy =
            scale.rating(track).map(|n| format!("{n}/{}", scale.steps())).unwrap_or_default();
        detail(ui, "Energy", &energy).on_hover_text(scale.describe(track));
        detail(ui, "Grid", &grid_text(track, self.config.length));
        detail(ui, "Phrases", &track.phrases.len().to_string());
        detail(ui, "Cue points", &track.cues.len().to_string());

        divider(ui);
        ui.collapsing("Tags", |ui| self.collection_tags(ui, track));
        ui.collapsing("Tags in the file", |ui| self.file_tags_section(ui, track));
        ui.collapsing("Harmonic neighbours", |ui| self.neighbours(ui, track));
    }

    fn inspector_cues(&mut self, ui: &mut Ui, track: &Track) {
        if track.cues.is_empty() {
            ui.label(RichText::new("No cues yet.").color(theme::soft()));
        }
        let mut cues: Vec<_> = track.cues.iter().collect();
        cues.sort_by_key(|cue| cue.time_ms);
        for cue in cues {
            let [r, g, b] = cue.color;
            let color = Color32::from_rgb(r, g, b);
            let name = match cue.letter {
                1..=8 => ((b'A' + cue.letter - 1) as char).to_string(),
                _ => "M".to_string(),
            };
            let label = match (cue.label.is_empty(), cue.letter) {
                (true, 0) => "Memory cue",
                (true, _) => "Hot cue",
                _ => &cue.label,
            };
            ui.horizontal(|ui| {
                let badge = Button::new(
                    RichText::new(name).font(theme::medium(14.0)).color(theme::ink_on(color)),
                )
                .fill(color)
                .stroke(egui::Stroke::NONE)
                .min_size(vec2(27.0, 24.0));
                let mark = ui.add(badge);
                let time = time_text(cue.time_ms);
                let go =
                    ui.add(Button::new(RichText::new(time).font(theme::mono(12.0))).frame(false));
                let text = if cue.loop_end_ms.is_some() {
                    format!("{} {label}", theme::LOOP)
                } else {
                    label.to_owned()
                };
                let named = ui.add(Label::new(text).truncate().sense(egui::Sense::click()));
                let hint = match cue.loop_end_ms {
                    Some(end) if cue.letter != 0 && end > cue.time_ms => {
                        format!("Play loop to {}", time_text(end))
                    }
                    _ => "Go to cue".to_owned(),
                };
                if (mark | go | named).on_hover_text(hint).clicked() {
                    self.pending.push(jump_to_cue(track.id, cue));
                }
            });
        }
        divider(ui);
        ui.horizontal_wrapped(|ui| self.track_jobs(ui, track, TrackJobs::Cues));
    }

    fn inspector_stems(&mut self, ui: &mut Ui, track: &Track) {
        for (name, path) in track.stems.each() {
            let status = if path.is_some() { "Ready" } else { "Not rendered" };
            let row = detail(ui, &theme::label_text(name), status);
            if let Some(path) = path {
                row.on_hover_text(path.display().to_string());
            }
        }
        divider(ui);
        self.track_jobs(ui, track, TrackJobs::Stems);
    }
    fn file_status(&mut self, ui: &mut Ui, track: &Track) {
        if let Some(problem) = track.needs_attention() {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{} {problem}", theme::WARN))
                    .color(theme::alert())
                    .size(theme::SMALL),
            );
        }

        // A file that has been moved or deleted since it was scanned. The
        // record can be forgotten; nothing on disk is touched either way,
        // which is why this is the one removal offered without asking.
        // Taken as there, and as in the library, until the probe says.
        let fact = self.probe.fact(&track.path, &self.config);
        if fact.is_some_and(|fact| !fact.exists) {
            ui.add_space(6.0);
            let (said, color) = match track.path.to_str().is_some_and(crate::missing::is_stream) {
                true => ("only ever streamed, so there is no file".to_string(), theme::dim()),
                false => (format!("{} the file is not where it was", theme::WARN), theme::alert()),
            };
            ui.label(RichText::new(said).color(color).size(theme::SMALL));
            if ui
        .button("Remove from collection")
        .on_hover_text("Take it out of the collection and out of every playlist. The file is not touched.")
        .clicked()
    {
        self.pending.push(Pending::Forget(track.id));
    }
        } else if fact.is_some_and(|fact| !fact.in_library) {
            // Outside the library folder. Under the default policy this
            // will already have been copied; this is for the tracks added
            // before the setting was changed, and for the ones left behind
            // deliberately.
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{} no local copy", theme::WARN))
                    .color(theme::amber())
                    .size(theme::SMALL),
            );
            if ui
                .button("Copy into the library")
                .on_hover_text("The original is left where it is.")
                .clicked()
            {
                self.pending.push(Pending::Adopt(track.id));
            }
        }
    }

    fn inspector_lyrics(&mut self, ui: &mut Ui, track: &Track) {
        // The heading opens the lyric sheet out where there is one, and is
        // a plain heading over the button and the "not read" line where
        // there is not, since there is nothing yet to open out.
        let lyrics_height = match track.lyrics.is_empty() {
            true => {
                pane_label(ui, "Transcript");
                None
            }
            false => Some(expandable_pane_label(
                ui,
                "Transcript",
                &mut self.words_expanded,
                &theme::sans(theme::SMALL),
            )),
        };
        // Here rather than only on the strip under the waveform, because
        // this is the panel the words are read in: somebody looking at
        // "the words have not been read" should be able to do something
        // about it without going looking for the button that does.
        ui.horizontal_wrapped(|ui| {
            if ui.button(lyrics_verb(track)).on_hover_text(FIND_LYRICS).clicked() {
                self.pending.push(Pending::FindWords(track.id));
            }
            if track.lyrics.is_empty() {
                return;
            }
            if ui.button("Copy lyrics").on_hover_text("Put the lyrics on the clipboard").clicked() {
                self.pending.push(Pending::CopyWords { id: track.id, times: false });
            }
            // Words a server had only as text have no times to copy, and
            // a column of zeroes would say they all start at once.
            let timed = track.lyrics.iter().any(|line| line.start_ms > 0);
            if ui
                .add_enabled(timed, egui::Button::new("Copy with times"))
                .on_hover_text(
                    "Put the lyrics on the clipboard with the time of each line, as a \
             lyric file has them: [01:04.20] and the line",
                )
                .on_disabled_hover_text("These words have no times on them")
                .clicked()
            {
                self.pending.push(Pending::CopyWords { id: track.id, times: true });
            }
        });
        ui.add_space(4.0);
        // The line the room sings is what a DJ recognises a record by
        // months later, long after the file name and the artwork have gone
        // out of their head. It is already measured — the cues are placed
        // off it — and it was only ever shown one line at a time on a
        // marker.
        match (track.lyrics.is_empty(), track.refrains.is_empty()) {
            (true, _) => ui.label(
                RichText::new("the words have not been read")
                    .color(theme::dim())
                    .size(theme::SMALL),
            ),
            (false, true) => ui.label(
                RichText::new(format!(
                    "{} \u{2014} no line comes round twice",
                    plural(track.lyrics.len(), "line")
                ))
                .color(theme::dim())
                .size(theme::SMALL),
            ),
            (false, false) => ui.label(
                RichText::new(plural(track.lyrics.len(), "line"))
                    .color(theme::dim())
                    .size(theme::SMALL),
            ),
        };
        // Which it is decides how far to trust a cue that reads oddly: a
        // recogniser's words are a machine's guess at a vocal and go wrong
        // in ways that still read like lyrics, where a server's are what
        // somebody wrote down.
        if !track.lyrics.is_empty() && !track.words_from.label().is_empty() {
            ui.label(
                RichText::new(track.words_from.label()).color(theme::dim()).size(theme::SMALL),
            )
            .on_hover_text(match track.words_from {
                crate::library::WordsFrom::Recogniser => {
                    "Read off this track's own vocal stem by the recogniser."
                }
                crate::library::WordsFrom::Server => {
                    "Looked up on a lyrics server under this track's artist and title, and \
             placed against its stem."
                }
                crate::library::WordsFrom::Beside => {
                    "Read out of a lyric file sitting next to the track."
                }
                crate::library::WordsFrom::ByHand => {
                    "Typed or corrected here, which nothing overwrites on its own."
                }
                crate::library::WordsFrom::Unsaid => "",
            });
        }
        // What the recogniser thought of its own answer. Shown only when
        // it is poor, because the useful case is the one where the words
        // read like a lyric and are not one: a transcript nobody doubts
        // places cues exactly as confidently as a transcript that is
        // right, and until now there was nothing on screen to tell them
        // apart.
        if let Some(sure) = track.heard_surely.filter(|sure| *sure < POORLY_HEARD) {
            ui.label(
                RichText::new(format!(
                    "heard poorly \u{2014} {:.0}% sure, so these words may not be the words",
                    sure * 100.0
                ))
                .color(theme::amber())
                .size(theme::SMALL),
            )
            .on_hover_text(
                "What the recogniser made of its own answer. A low score usually means it \
         wrote plausible words it did not hear, which read like a lyric and cue \
         like one.",
            );
        }
        // The words themselves, which until now were kept and never
        // shown: a line count, a provenance and four repeated lines, and
        // the lyric they were all drawn from nowhere on screen. What
        // reaches a player is a comment shortened to fit a four-kilobyte
        // row, so the collection is the only place the whole thing is.
        if let Some(height) = lyrics_height {
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("the-words")
                .max_height(height)
                // As tall as it says whatever room is left: in this egui a
                // scroll area inside the inspector's own is otherwise cut
                // to what is left of the window below it, which on a
                // track low in the inspector made opening it out do
                // nothing at all. It still shrinks to a short lyric.
                .min_scrolled_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for line in &track.lyrics {
                        let said = line.text.trim();
                        if said.is_empty() {
                            continue;
                        }
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            // The time is the control, not the line: a
                            // lyric sheet whose every line is a button is
                            // a lyric sheet nobody can select text in.
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(time_text(line.start_ms))
                                            .font(theme::mono(9.5))
                                            .color(theme::dim()),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_text("Go to this line")
                                .clicked()
                            {
                                self.pending
                                    .push(Pending::GoTo { id: track.id, time_ms: line.start_ms });
                            }
                            ui.label(RichText::new(said).color(theme::text()).size(theme::SMALL));
                        });
                    }
                });
        }

        // And why the cues are where they are. The pass that places them
        // says all this as it goes and used to say it only to the log,
        // which is a record that lasts until the next thing is logged.
        if !track.words_decided.is_empty() {
            ui.add_space(14.0);
            let height = expandable_pane_label(
                ui,
                "Cue Analysis",
                &mut self.decided_expanded,
                &theme::mono(9.5),
            );
            egui::ScrollArea::vertical()
                .id_salt("what-the-words-decided")
                .max_height(height)
                // See the lyric sheet's.
                .min_scrolled_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for line in &track.words_decided {
                        ui.label(
                            RichText::new(line)
                                .font(theme::mono(9.5))
                                // The indented lines are the ranking under
                                // a heading; the rest are what it did.
                                .color(match line.starts_with("  ") {
                                    true => theme::dim(),
                                    false => theme::text(),
                                }),
                        );
                    }
                });
        }

        if !track.refrains.is_empty() {
            // Every line it comes back to, scrolled rather than the first four,
            // most often first so the lines worth seeing are the ones in view
            // without scrolling. Below the account of the cues rather than
            // above it: the lyric sheet is what is read first, and why the cues
            // are where they are is what is read next.
            ui.add_space(14.0);
            pane_label(ui, "Lyric Frequencies");
            egui::ScrollArea::vertical()
                .id_salt("what-it-keeps-saying")
                .max_height(WORDS_HEIGHT)
                // See the lyric sheet's.
                .min_scrolled_height(WORDS_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for refrain in &track.refrains {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{}\u{d7}", refrain.times()))
                                    .font(theme::mono(10.0))
                                    .color(theme::amber()),
                            );
                            // Clickable, because the use for a line you recognise is
                            // getting to where it lands.
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(&refrain.text)
                                            .color(theme::text())
                                            .size(theme::SMALL),
                                    )
                                    .wrap()
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_text("Go to where this line first lands")
                                .clicked()
                            {
                                // Takes the deck with it, the same as clicking a cue:
                                // a line you half remember is one an ear settles
                                // faster than an eye.
                                if let Some(&at) = refrain.at.first() {
                                    self.pending.push(Pending::GoTo { id: track.id, time_ms: at });
                                }
                            }
                        });
                        ui.label(
                            RichText::new(
                                refrain
                                    .at
                                    .iter()
                                    .map(|at| time_text(*at))
                                    .collect::<Vec<_>>()
                                    .join(" \u{b7} "),
                            )
                            .font(theme::mono(9.5))
                            .color(theme::dim()),
                        );
                    }
                });
        }
    }

    fn collection_tags(&mut self, ui: &mut Ui, track: &Track) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for tag in &track.tags {
                // The chip is the remove control: a separate × per tag
                // doubles the number of things in a crowded panel, and a
                // tag put back is one click either way.
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tag).size(theme::SMALL).color(theme::text()),
                        )
                        .fill(theme::booth_2()),
                    )
                    .on_hover_text("Remove")
                    .clicked()
                {
                    self.pending.push(Pending::RemoveTag(track.id, tag.clone()));
                }
            }
        });
        ui.horizontal(|ui| {
            let room = ui.available_width() - room_beside(ui, "Add");
            let entry = ui.add(
                egui::TextEdit::singleline(&mut self.tag_entry)
                    .desired_width(room)
                    .font(theme::sans(theme::BODY))
                    .hint_text(RichText::new("add a tag").color(theme::dim())),
            );
            let entered = entry.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let added = ui
                .button("Add")
                .on_hover_text("Put this tag on the track. Enter does the same.")
                .clicked();
            if (entered || added) && !self.tag_entry.trim().is_empty() {
                self.pending.push(Pending::AddTag(track.id, self.tag_entry.trim().to_string()));
            }
        });
        // The tags already in use, as one click each: a vocabulary that
        // drifts into `peak`, `Peak` and `peaktime` is a vocabulary that
        // cannot be queried.
        let known = self.known_tags();
        let unused: Vec<&String> =
            known.iter().filter(|tag| !track.tags.contains(tag)).take(8).collect();
        if !unused.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for tag in unused {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(tag).size(theme::SMALL).color(theme::dim()),
                            )
                            .fill(theme::booth()),
                        )
                        .clicked()
                    {
                        self.pending.push(Pending::AddTag(track.id, tag.clone()));
                    }
                }
            });
        }
    }

    fn neighbours(&mut self, ui: &mut Ui, track: &Track) {
        let neighbours: Vec<(u32, String)> = self
            .library
            .tracks
            .iter()
            .filter(|other| {
                other.id != track.id
                    && !track.key.is_empty()
                    && query::mixes_with(&track.key, &other.key)
                    && (other.bpm - track.bpm).abs() < 6.0
            })
            .take(5)
            .map(|other| (other.id, format!("{} — {}", other.artist, other.title)))
            .collect();
        if neighbours.is_empty() {
            ui.label(
                RichText::new("none in key and in range").color(theme::dim()).size(theme::SMALL),
            );
        }
        for (id, name) in neighbours {
            if ui
                .add(
                    egui::Label::new(RichText::new(name).color(theme::text()).size(theme::SMALL))
                        .sense(egui::Sense::click()),
                )
                .clicked()
            {
                self.pending.push(Pending::Select(id));
            }
        }
    }
}
