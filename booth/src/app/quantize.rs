//! The grid while a track is worked on: what Snap and Quantize make of a press,
//! and putting the cues a track already has on its lines.
//!
//! Where a line is and when a jump goes are [`crate::snap`]'s to say. This is
//! the window's side of it.

use std::time::{Duration, Instant};

use super::*;
use crate::library::{CueMark, Phrase, PhraseEdit};
use crate::snap::{Belongs, Jump, Lines, Step};

/// What the cues a track already has are put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum To {
    Beat,
    Bar,
}

impl To {
    fn named(self) -> &'static str {
        match self {
            Self::Beat => "beat",
            Self::Bar => "bar line",
        }
    }
}

/// How long the way back is offered for. Longer than for a removal: what was
/// removed is missed at once, and cues have to be listened to.
const STANDS_FOR: Duration = Duration::from_secs(180);

/// Cues that were put on the grid, or placed again by a ruleset, and how they
/// were.
pub(super) struct Quantized {
    pub(super) said: String,
    pub(super) until: Instant,
    tracks: Vec<Was>,
}

/// One track's cues and sections before and after.
struct Was {
    id: u32,
    before: (Vec<CueMark>, Vec<Phrase>),
    after: (Vec<CueMark>, Vec<Phrase>),
}

/// Whether a cue is where the sound stops, which is nobody's beat.
fn is_the_end(cue: &CueMark) -> bool {
    cue.letter == 0 && !cue.yours && cue.label == "End"
}

/// Whether a cue is for something sung, which starts where it is sung and not
/// where the bar does.
///
/// By its name if somebody set it. One that Booth placed is for the words
/// unless it is for a section or for where the record starts, because those are
/// all it places.
fn is_sung(cue: &CueMark, track: &Track) -> bool {
    let label = cue.label.trim();
    if marks_a_section(label) || label == "Start" {
        return false;
    }
    let said = verse_numbered(label).map_or(label, |(_, said)| said);
    !cue.yours
        || REASONS.contains(&said)
        || track.lyrics.iter().any(|line| ends_with_words(&line.text, said))
}

/// The lines each cue of a track goes to. `None` without a grid.
struct Goes<'a> {
    track: &'a Track,
    beat: Lines<'a>,
    /// The bars, if that is what was asked for.
    bar: Option<Lines<'a>>,
}

impl<'a> Goes<'a> {
    fn new(track: &'a Track, to: To) -> Option<Self> {
        Some(Self {
            track,
            beat: Lines::of(track, Step::Beat)?,
            bar: Lines::of(track, Step::Bar).filter(|_| to == To::Bar),
        })
    }

    fn cue(&self, cue: &CueMark) -> Belongs {
        match &self.bar {
            _ if is_the_end(cue) => Belongs::Here,
            Some(bar) if !is_sung(cue, self.track) => bar.belongs(cue.time_ms),
            _ => self.beat.belongs(cue.time_ms),
        }
    }

    /// Where a section starts, for one whose start is Booth's to say. The ones
    /// rekordbox found are on its grid already, and are what a player shows.
    fn section(&self, phrase: &Phrase) -> Belongs {
        match &self.bar {
            Some(bar) if !self.track.from_rekordbox.phrases => bar.belongs(phrase.start_ms),
            _ => Belongs::Here,
        }
    }
}

/// Whether a track has anything that would be moved. Asked of every track that
/// is showing whenever the number of them is drawn.
pub(super) fn is_off(track: &Track, to: To) -> bool {
    let moves = |belongs| matches!(belongs, Belongs::At(_));
    if track.cues.is_empty() && track.phrases.is_empty() {
        return false;
    }
    Goes::new(track, to).is_some_and(|goes| {
        track.cues.iter().any(|cue| moves(goes.cue(cue)))
            // The first section starts where the record does, and stays.
            || track.phrases.iter().skip(1).any(|phrase| moves(goes.section(phrase)))
    })
}

/// A track's cues and sections once they are on the grid, how many cues moved,
/// and how many were too near half way between two lines to say which they were
/// meant for, and stay.
fn on_the_grid(track: &Track, to: To) -> Option<(Vec<CueMark>, Vec<Phrase>, usize, usize)> {
    let goes = Goes::new(track, to)?;
    let (mut cues, mut phrases) = (track.cues.clone(), track.phrases.clone());
    let (mut moved, mut between) = (0, 0);
    for cue in &mut cues {
        match goes.cue(cue) {
            Belongs::Here => {}
            Belongs::At(time_ms) => {
                cue.move_to(time_ms);
                moved += 1;
            }
            Belongs::Neither => between += 1,
        }
    }
    for (at, phrase) in track.phrases.iter().enumerate().skip(1) {
        if let Belongs::At(time_ms) = goes.section(phrase) {
            crate::library::edit_phrases(&mut phrases, &PhraseEdit::Move { at, time_ms });
        }
    }
    if phrases != track.phrases {
        let beats = beat_times(track);
        phrases.iter().for_each(|phrase| recount_bars(&mut cues, phrase, &beats));
    }
    // Only where one moved. Put in another order, a track is not one that was
    // changed, and has nothing to undo.
    if moved > 0 {
        cues.sort_by_key(|cue| (cue.letter, cue.time_ms));
    }
    Some((cues, phrases, moved, between))
}

/// Say where a track's bars are counted from, where nothing does yet.
///
/// An old track's are counted from its first cue. That was as good while a cue
/// could only go to a bar line; now that one can go anywhere, the whole grid
/// would go with it.
pub(super) fn pin_the_one(track: &mut Track) {
    if track.has_grid && track.beat_ms.is_empty() && track.downbeat_ms.is_none() {
        track.downbeat_ms = Some(crate::grid::first_beat(track));
    }
}

impl App {
    /// Whether what is put down goes to the grid just now: as Snap says, or the
    /// other way for as long as ⌘ is held.
    pub(super) fn snapping(&self) -> bool {
        self.config.snap != self.other_way
    }

    /// Change what Snap and Quantize go by, and remember it.
    pub(super) fn set_grid(&mut self, change: impl FnOnce(&mut crate::config::Config)) {
        change(&mut self.config);
        if let Err(e) = self.config.save(&self.config_path) {
            crate::warn!("could not save the settings: {e:#}");
        }
    }

    /// Said as well as shown: a key turns it round too, and the button can be
    /// out of sight.
    pub(super) fn flip_snap(&mut self) {
        self.set_grid(|config| config.snap = !config.snap);
        let said = match self.config.snap {
            true => format!(
                "Snap is on: what you put down goes to the nearest {}.",
                self.config.grid_step.named()
            ),
            false => "Snap is off: what you put down stays where you put it.".to_string(),
        };
        self.note(said, theme::text());
    }

    pub(super) fn flip_quantize(&mut self) {
        self.set_grid(|config| config.quantize = !config.quantize);
        let said = match self.config.quantize {
            true => "Quantize is on: while a track plays, jumps wait for the beat.",
            false => "Quantize is off: jumps happen at once.",
        };
        self.note(said, theme::text());
    }

    /// Where something put down on a track at a moment goes.
    fn snapped(&self, track: &Track, step: Step, time_ms: u32) -> u32 {
        let lines = Lines::of(track, step).filter(|_| self.snapping());
        lines.map_or(time_ms, |lines| lines.nearest(time_ms))
    }

    /// The same for a cue, by its letter.
    ///
    /// A memory cue goes to a bar line however fine the lines are, because it
    /// marks a section. With Snap off it goes where it is put, like any other.
    pub(super) fn cue_goes(&self, track: &Track, letter: u8, time_ms: u32) -> u32 {
        let step = if letter == 0 { Step::Bar } else { self.config.grid_step };
        self.snapped(track, step, time_ms)
    }

    /// What a waveform draws its lines for.
    ///
    /// Nothing while the grid is being put right. A press is then how somebody
    /// says where a kick is, and a line that is in the wrong place is the last
    /// thing it should go to.
    pub(super) fn drawn_step(&self) -> Option<Step> {
        (self.snapping() && !self.editing_grid).then_some(self.config.grid_step)
    }

    /// A place on a waveform was pressed.
    pub(super) fn press_wave(&mut self, track: &Track, time_ms: u32) {
        let time_ms = match self.drawn_step() {
            Some(step) => self.snapped(track, step, time_ms),
            None => time_ms,
        };
        self.pending.push(Pending::GoTo { id: track.id, time_ms });
    }

    /// The playhead was let go of after being pulled along: stopped, it goes to
    /// the line it was let go nearest, as a press does. While the track plays it
    /// is not still to be put anywhere.
    pub(super) fn let_go_of_playhead(&mut self, track: &Track) {
        let playing = self
            .player
            .as_ref()
            .is_some_and(|player| player.loaded() == Some(track.id) && player.is_playing());
        let Some(ms) = self.playhead_ms.filter(|_| !playing) else { return };
        let Some(step) = self.drawn_step() else { return };
        let time_ms = self.snapped(track, step, ms);
        if time_ms != ms {
            self.playhead_ms = Some(time_ms);
            self.pending.push(Pending::SeekDeck { id: track.id, time_ms });
        }
    }

    /// Go to a place in a track, in seconds, and into a loop there if there is
    /// one.
    ///
    /// With Quantize on and the track playing that is when it will be in time,
    /// and until then the music and the playhead go on as they were. While the
    /// grid is being put right nothing waits for it.
    pub(super) fn go_to(&mut self, id: u32, to_secs: f64, looping: Option<(f64, f64)>) {
        // A jump anywhere is a change of mind about a loop that was waiting for
        // the track to land.
        self.armed_loop = None;
        let Some(player) = self.player.as_ref().filter(|player| player.loaded() == Some(id)) else {
            // Not on the deck: it is where the track will start.
            self.playhead_ms = Some((to_secs * 1000.0).round() as u32);
            self.armed_loop = looping.map(loop_ms).map(|(start, end)| (id, start, end));
            return;
        };
        let now = player.position_secs();
        let in_time = self.config.quantize && !self.editing_grid && player.is_playing();
        let track = self.library.row(id).filter(|_| in_time);
        let lines = track.as_ref().and_then(|track| Lines::of(track, self.config.grid_step));
        let ms = |secs: f64| secs * 1000.0;
        let jump = match lines {
            Some(lines) => {
                let running = player.looping().map(|(start, end)| (ms(start), ms(end)));
                lines.jump(ms(now), ms(player.unheard_secs()), ms(to_secs), running)
            }
            None => Jump { wait_ms: 0.0, to_ms: ms(to_secs) },
        };
        player.leap_secs(now, jump.wait_ms / 1000.0, jump.to_ms / 1000.0, looping);
        if jump.wait_ms <= 0.0 {
            self.playhead_ms = Some(jump.to_ms.round() as u32);
        }
    }

    /// Where the jump that is waiting for its beat is going, if one is on this
    /// track.
    pub(super) fn going_to(&self, id: u32) -> Option<u32> {
        let player = self.player.as_ref().filter(|player| player.loaded() == Some(id))?;
        player.leaping().map(|secs| (secs * 1000.0).round() as u32)
    }

    /// Put the cues of these tracks on the grid. Only ever on being asked to,
    /// and [`Self::unquantize`] undoes it.
    pub(super) fn quantize_cues(&mut self, ids: &[u32], to: To) {
        // A stem's cues are its track's.
        let mut ids: Vec<u32> = ids.iter().map(|id| crate::library::family(*id)).collect();
        ids.sort_unstable();
        ids.dedup();

        let (mut moved, mut between) = (0, 0);
        let mut tracks = Vec::new();
        for id in ids {
            let Some(track) = self.library.get_mut(id) else { continue };
            let Some((cues, phrases, gone, stayed)) = on_the_grid(track, to) else { continue };
            between += stayed;
            if cues == track.cues && phrases == track.phrases {
                continue;
            }
            moved += gone;
            pin_the_one(track);
            let after = (cues.clone(), phrases.clone());
            let before = (
                std::mem::replace(&mut track.cues, cues),
                std::mem::replace(&mut track.phrases, phrases),
            );
            tracks.push(Was { id, before, after });
            self.prep_changed(id);
        }

        let line = to.named();
        let stay = match between {
            0 => String::new(),
            1 => format!(" 1 is half way between two {line}s, and stays."),
            n => format!(" {n} are half way between two {line}s, and stay."),
        };
        if tracks.is_empty() {
            self.note(format!("Nothing to move: every cue is on its {line}.{stay}"), theme::dim());
            return;
        }
        // What **Put hot cues back** would put back is not what went last.
        if self.replaced_cues.as_ref().is_some_and(|(of, ..)| tracks.iter().any(|t| t.id == *of)) {
            self.replaced_cues = None;
        }
        let on = match tracks.len() {
            1 => String::new(),
            n => format!(" on {n} tracks"),
        };
        let said = format!("Moved {}{on} to the nearest {line}.{stay}", plural(moved, "cue"));
        self.note(said.clone(), theme::go());
        self.quantized = Some(Quantized { said, until: Instant::now() + STANDS_FOR, tracks });
        self.pending_save = true;
        self.pending_rebuild = true;
    }

    /// Put these cues on their tracks, and offer the way back, as after
    /// quantizing. For [`Self::place_hot_cues`].
    pub(super) fn swap_cues(&mut self, said: String, cues: Vec<(u32, Vec<CueMark>)>) {
        let mut tracks = Vec::new();
        for (id, cues) in cues {
            let Some(track) = self.library.get_mut(id) else { continue };
            pin_the_one(track);
            let phrases = track.phrases.clone();
            let after = (cues.clone(), phrases.clone());
            let before = (std::mem::replace(&mut track.cues, cues), phrases);
            tracks.push(Was { id, before, after });
            self.prep_changed(id);
        }
        if self.replaced_cues.as_ref().is_some_and(|(of, ..)| tracks.iter().any(|t| t.id == *of)) {
            self.replaced_cues = None;
        }
        self.note(said.clone(), theme::go());
        self.quantized = Some(Quantized { said, until: Instant::now() + STANDS_FOR, tracks });
        self.pending_save = true;
        self.pending_rebuild = true;
    }

    /// Undo [`Self::quantize_cues`] or [`Self::place_hot_cues`]. A track whose cues or sections were changed
    /// since keeps the change.
    pub(super) fn unquantize(&mut self) {
        let Some(quantized) = self.quantized.take() else { return };
        let mut kept = 0;
        for was in quantized.tracks {
            let Some(track) = self.library.get_mut(was.id) else { continue };
            if (&track.cues, &track.phrases) != (&was.after.0, &was.after.1) {
                kept += 1;
                continue;
            }
            (track.cues, track.phrases) = was.before;
            self.prep_changed(was.id);
        }
        self.note(
            match kept {
                0 => "The cues are back where they were.".to_string(),
                n => format!(
                    "The cues are back where they were, but for {} changed since.",
                    plural(n, "track")
                ),
            },
            theme::text(),
        );
        self.pending_save = true;
        self.pending_rebuild = true;
    }

    /// What Snap does, for the button and the menu.
    pub(super) fn snap_help(&self) -> String {
        format!(
            "Snap is {}. The playhead, cues and loops go to the nearest {} when you put them \
             down, and a memory cue to the nearest bar line. Hold \u{2318} for the other way \
             round. (S)",
            if self.config.snap { "on" } else { "off" },
            self.config.grid_step.named(),
        )
    }

    /// And Quantize.
    pub(super) fn quantize_help(&self) -> String {
        format!(
            "Quantize is {}. While a track plays, a hot cue or a press on the waveform waits \
             for the {}, so that the jump is in time. (Q)",
            if self.config.quantize { "on" } else { "off" },
            match self.config.grid_step {
                Step::Bar => "bar",
                step => step.named(),
            },
        )
    }

    /// How far apart the lines are, to choose from.
    pub(super) fn step_items(&mut self, ui: &mut Ui) {
        ui.set_min_width(130.0);
        for step in Step::ALL {
            let about = match step {
                Step::Bar => "Snap to bar lines, and jump on the first beat of a bar.",
                Step::Beat => "Snap to beats, and jump on the next one.",
                _ => "Snap to the lines between the beats as well, and wait less for a jump.",
            };
            let on = self.config.grid_step == step;
            if ui.radio(on, step.label()).on_hover_text(about).clicked() {
                self.pending.push(Pending::GridStep(step));
                ui.close();
            }
        }
    }

    /// Snap, Quantize and the lines they go by, as the classic layout has them:
    /// right to left, at the end of a row.
    pub(super) fn grid_switches(&mut self, ui: &mut Ui) {
        let mono = |text: &str, ink| RichText::new(text).font(theme::mono(10.0)).color(ink);
        let step = format!("{} \u{25be}", self.config.grid_step.short());
        ui.menu_button(mono(&step, theme::dim()), |ui| self.step_items(ui))
            .response
            .on_hover_text(STEP_HELP);
        for (name, on, help, want) in [
            ("Quantize", self.config.quantize, self.quantize_help(), Pending::FlipQuantize),
            ("Snap", self.config.snap, self.snap_help(), Pending::FlipSnap),
        ] {
            let (ink, fill) = match on {
                true => (theme::booth(), theme::amber()),
                false => (theme::dim(), theme::booth()),
            };
            if ui.add(egui::Button::new(mono(name, ink)).fill(fill)).on_hover_text(help).clicked() {
                self.pending.push(want);
            }
        }
    }

    /// Putting the cues of everything a batch acts on on their grids: a button
    /// with a menu on the strip, and a line for each way in a menu.
    ///
    /// Whether or not something else is running, because it is done at once and
    /// waits for nothing.
    pub(super) fn quantize_batch(&mut self, ui: &mut Ui, menu: bool) {
        let ways = [To::Beat, To::Bar];
        let off = ways.map(|to| self.acting_on(|track| is_off(track, to)));
        let asked = match menu {
            true => ways.into_iter().zip(&off).find_map(|(to, off)| {
                let name = match to {
                    To::Beat => "Quantize cues to the beat",
                    To::Bar => "Quantize cues to the bar",
                };
                let none = "There is no cue here that this would move.";
                menu_line(ui, name, off.len(), quantize_help(to), none).then_some(to)
            }),
            false => {
                let batch = Batch {
                    verbs: ["Quantize cues", "Quantize to the bar"],
                    counts: [off[0].len(), off[1].len()],
                    done: "All on the beat",
                    choices: ["To the beat", "To the bar"],
                    help: ways.map(quantize_help),
                };
                batch.show(ui, true).map(|bar| if bar { To::Bar } else { To::Beat })
            }
        };
        if let Some(to) = asked {
            let [beat, bar] = off;
            let ids = if to == To::Beat { beat } else { bar };
            self.pending.push(Pending::QuantizeCues(ids, to));
        }
    }

    /// Putting the cues of one track on its grid, as lines of a menu.
    pub(super) fn quantize_items(&mut self, ui: &mut Ui, track: &Track) {
        for (to, name) in
            [(To::Beat, "Quantize cues to the beat"), (To::Bar, "Quantize cues to the bar")]
        {
            if ui
                .add_enabled(is_off(track, to), egui::Button::new(name))
                .on_hover_text(quantize_help(to))
                .on_disabled_hover_text(match track.has_grid {
                    true => format!("Every cue is on its {} already.", to.named()),
                    false => NO_GRID.to_string(),
                })
                .clicked()
            {
                self.pending.push(Pending::QuantizeCues(vec![track.id], to));
                ui.close();
            }
        }
    }
}

/// One thing to do to however many tracks need it, as a line of the Prepare
/// menu: in line with the ones that have a second button at the end.
pub(super) fn menu_line(ui: &mut Ui, name: &str, count: usize, help: &str, none: &str) -> bool {
    let mut asked = false;
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 26.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            // Where the others have their second button, and the gap before it.
            ui.add_space(34.0);
            let count_said = if count == 0 { "none".to_string() } else { count.to_string() };
            let button = egui::Button::new(name)
                .right_text(RichText::new(count_said).size(theme::SMALL).color(theme::dim()))
                .min_size(egui::vec2(ui.available_width(), 26.0));
            asked = ui
                .add_enabled(count > 0, button)
                .on_hover_text(help)
                .on_disabled_hover_text(none)
                .clicked();
            if asked {
                ui.close();
            }
        },
    );
    asked
}

/// What the button for how far apart the lines are is for.
pub(super) const STEP_HELP: &str = "How far apart the lines are that Snap and Quantize go by.";

/// What putting the cues of a track on the grid does.
pub(super) fn quantize_help(to: To) -> &'static str {
    match to {
        To::Beat => {
            "Moves each cue to the beat it is nearest, the ones you set too. You can undo it."
        }
        To::Bar => {
            "Moves each cue to the bar line it is nearest, the ones you set too, and the \
             sections Booth found with them. A cue for something sung goes to its beat instead. \
             You can undo it."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    /// A window over one track at 120 BPM: a beat every half second from the
    /// first second on, and a bar line at every odd one.
    fn window(name: &str) -> (App, u32) {
        let dir =
            std::env::temp_dir().join(format!("booth-quantize-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut library = Library::new();
        let id = library.add(Path::new("/music/a.flac"));
        lay_a_grid(library.get_mut(id).unwrap());
        let mut app = App::assemble(
            library,
            dir.join("library.json"),
            Config::default(),
            dir.join("config.json"),
            String::new(),
        );
        app.selected = Some(id);
        (app, id)
    }

    fn lay_a_grid(track: &mut Track) {
        (track.has_grid, track.bpm, track.duration_secs) = (true, 120.0, 300.0);
        track.downbeat_ms = Some(1_000);
    }

    fn cue(letter: u8, time_ms: u32, label: &str) -> CueMark {
        CueMark {
            letter,
            time_ms,
            label: label.into(),
            color: [0; 3],
            loop_end_ms: None,
            yours: false,
        }
    }

    fn section(start_ms: u32, end_ms: u32, kind: &str) -> Phrase {
        Phrase { start_ms, end_ms, kind: kind.into() }
    }

    fn does(app: &mut App, want: Pending) {
        app.pending.push(want);
        app.apply_pending(&egui::Context::default());
    }

    fn times(app: &App, id: u32) -> Vec<(u8, u32)> {
        app.library.get(id).unwrap().cues.iter().map(|cue| (cue.letter, cue.time_ms)).collect()
    }

    #[test]
    fn a_cue_goes_to_the_grid_with_snap_on_and_where_it_is_put_with_it_off() {
        // A memory cue goes to a bar line however fine the lines are.
        for (snap, held, hot, memory) in [
            (true, false, 62_000, 63_000),
            (false, false, 62_180, 62_180),
            // ⌘ is the other way round for as long as it is held.
            (true, true, 62_180, 62_180),
            (false, true, 62_000, 63_000),
        ] {
            let of = format!("Snap {snap}, held {held}");
            let (mut app, id) = window("place");
            (app.config.snap, app.other_way) = (snap, held);
            does(&mut app, Pending::PlaceCue { id, letter: 2, time_ms: 62_180 });
            does(&mut app, Pending::PlaceCue { id, letter: 0, time_ms: 62_180 });
            let mut placed = times(&app, id);
            placed.sort_unstable();
            assert_eq!(placed, [(0, memory), (2, hot)], "put down, {of}");

            // And the same for one that is dragged there.
            app.library.get_mut(id).unwrap().cues = vec![cue(0, 9_000, ""), cue(2, 9_000, "")];
            does(&mut app, Pending::MoveCue { id, at: 1, time_ms: 62_180 });
            does(&mut app, Pending::MoveCue { id, at: 0, time_ms: 62_180 });
            let mut moved = times(&app, id);
            moved.sort_unstable();
            assert_eq!(moved, [(0, memory), (2, hot)], "moved, {of}");
        }
    }

    #[test]
    fn a_cue_goes_to_the_lines_between_the_beats_when_those_are_the_lines() {
        let (mut app, id) = window("step");
        for (step, at) in [(Step::Bar, 63_000), (Step::Beat, 62_000), (Step::Quarter, 62_125)] {
            does(&mut app, Pending::GridStep(step));
            app.library.get_mut(id).unwrap().cues.clear();
            does(&mut app, Pending::PlaceCue { id, letter: 2, time_ms: 62_140 });
            assert_eq!(times(&app, id), [(2, at)], "{step:?}");
        }
        assert_eq!(Config::load(&app.config_path).grid_step, Step::Quarter, "not remembered");
    }

    #[test]
    fn a_loop_starts_on_the_grid_with_snap_on_and_at_the_playhead_with_it_off() {
        for (snap, start) in [(true, 62_000), (false, 62_180)] {
            let (mut app, id) = window("loop");
            app.config.snap = snap;
            app.playhead_ms = Some(62_180);
            does(&mut app, Pending::BeatLoop { id, press: 4 });
            assert_eq!(app.armed_loop, Some((id, start, start + 2_000)), "Snap {snap}");
        }
    }

    #[test]
    fn a_press_on_the_waveform_goes_to_the_line_and_a_pull_goes_there_once_it_is_let_go() {
        let (mut app, id) = window("press");
        let track = app.library.get(id).unwrap().clone();
        let touch = |app: &mut App, touched| {
            app.touched_wave(&track, Some(touched));
            app.apply_pending(&egui::Context::default());
            app.playhead_ms.unwrap()
        };
        assert_eq!(touch(&mut app, wave::Touched::Pressed(62_180)), 62_000);
        // Under the hand it is where the hand is.
        assert_eq!(touch(&mut app, wave::Touched::Scrubbed(70_190)), 70_190);
        assert_eq!(touch(&mut app, wave::Touched::LetGo), 70_000);

        app.config.snap = false;
        assert_eq!(touch(&mut app, wave::Touched::Pressed(62_180)), 62_180);
        assert_eq!(touch(&mut app, wave::Touched::Scrubbed(70_190)), 70_190);
        assert_eq!(touch(&mut app, wave::Touched::LetGo), 70_190);
    }

    #[test]
    fn nothing_goes_to_a_grid_that_is_being_put_right() {
        // The press is how somebody says where a kick is, and the grid it would
        // go to is the one that is wrong.
        let (mut app, id) = window("editing");
        let track = app.library.get(id).unwrap().clone();
        app.editing_grid = true;
        app.touched_wave(&track, Some(wave::Touched::Pressed(62_180)));
        app.apply_pending(&egui::Context::default());
        assert_eq!(app.playhead_ms, Some(62_180));
        assert_eq!(app.drawn_step(), None);
    }

    #[test]
    fn a_jump_on_a_track_that_is_not_on_the_deck_is_where_it_will_start() {
        let (mut app, id) = window("jump");
        app.armed_loop = Some((id, 10_000, 12_000));
        does(&mut app, Pending::GoTo { id, time_ms: 62_180 });
        assert_eq!(app.playhead_ms, Some(62_180), "a cue is gone to where it is");
        assert_eq!(app.armed_loop, None, "the loop that was waiting is not where this goes");
    }

    #[test]
    fn q_and_s_turn_them_round_and_are_said_and_remembered() {
        let (app, _) = window("keys");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1240.0, 780.0))
            .build_state(|ctx, app: &mut App| app.frame(ctx), app);
        harness.run_steps(3);
        for (key, said) in [
            (egui::Key::S, "Snap is off"),
            (egui::Key::Q, "Quantize is off"),
            (egui::Key::S, "Snap is on"),
            (egui::Key::Q, "Quantize is on"),
        ] {
            harness.key_press(key);
            harness.run_steps(3);
            let app = harness.state();
            assert!(app.said.as_ref().unwrap().1.starts_with(said), "{:?}", app.said);
            let kept = Config::load(&app.config_path);
            let now = (app.config.snap, app.config.quantize);
            assert_eq!((kept.snap, kept.quantize), now, "not written down");
        }
    }

    /// The track Booth used to make: every section, and the cue on it, on the
    /// beat after its bar line.
    fn a_beat_late(track: &mut Track) {
        track.phrases = vec![
            section(0, 33_500, "intro"),
            section(33_500, 65_500, "drop"),
            section(65_500, 300_000, "outro"),
        ];
        track.lyrics = vec![crate::library::Lyric {
            start_ms: 48_190,
            end_ms: 50_000,
            text: "hold me closer now".into(),
        }];
        track.cues = vec![
            cue(0, 1_000, "Start"),
            cue(0, 33_500, "Drop 1 \u{b7} 15 bars"),
            cue(0, 65_508, "Outro 1"),
            cue(0, 299_300, "End"),
            // For the words, which start on the fourth beat of their bar.
            cue(1, 48_488, "hold me closer now"),
            cue(2, 33_500, "drop"),
            // The user's own, and a loop: 8 ms late, and as long as it was made.
            CueMark { loop_end_ms: Some(83_008), yours: true, ..cue(3, 79_008, "tension") },
            // Neither of the beats either side of it.
            cue(4, 90_250, "vocal"),
        ];
    }

    #[test]
    fn quantizing_to_the_bar_brings_sections_and_their_cues_back_to_their_bar_lines() {
        let (mut app, id) = window("bar");
        a_beat_late(app.library.get_mut(id).unwrap());
        assert!(is_off(app.library.get(id).unwrap(), To::Bar));
        does(&mut app, Pending::QuantizeCues(vec![id], To::Bar));

        let track = app.library.get(id).unwrap();
        let starts: Vec<u32> = track.phrases.iter().map(|phrase| phrase.start_ms).collect();
        assert_eq!(starts, [0, 33_000, 65_000]);
        assert!(track.phrases.windows(2).all(|two| two[0].end_ms == two[1].start_ms));
        assert_eq!(
            times(&app, id),
            [
                (0, 1_000),
                (0, 33_000),
                (0, 65_000),
                (0, 299_300),
                (1, 48_500),
                (2, 33_000),
                (3, 79_000),
                (4, 90_250),
            ]
        );
        assert_eq!(track.cues[6].loop_end_ms, Some(83_000), "a loop keeps its length");
        assert_eq!(track.cues[1].label, "Drop 1 \u{b7} 16 bars");
        let said = &app.quantized.as_ref().unwrap().said;
        assert!(said.starts_with("Moved 5 cues to the nearest bar line."), "{said}");
        assert!(said.contains("1 is half way between two"), "{said}");
        assert!(!is_off(track, To::Bar), "and there is nothing left to move");
    }

    #[test]
    fn quantizing_to_the_beat_moves_a_cue_by_less_than_a_beat_and_no_section() {
        let (mut app, id) = window("beat");
        a_beat_late(app.library.get_mut(id).unwrap());
        let before = app.library.get(id).unwrap().clone();
        does(&mut app, Pending::QuantizeCues(vec![id], To::Beat));
        let track = app.library.get(id).unwrap();
        assert_eq!(track.phrases, before.phrases);
        let moved: Vec<(u32, u32)> = before
            .cues
            .iter()
            .zip(&track.cues)
            .filter(|(was, is)| was.time_ms != is.time_ms)
            .map(|(was, is)| (was.time_ms, is.time_ms))
            .collect();
        assert_eq!(moved, [(65_508, 65_500), (48_488, 48_500), (79_008, 79_000)]);
    }

    #[test]
    fn the_sections_rekordbox_found_stay_where_rekordbox_has_them() {
        let (mut app, id) = window("rekordbox");
        let track = app.library.get_mut(id).unwrap();
        a_beat_late(track);
        track.from_rekordbox.phrases = true;
        let before = track.phrases.clone();
        does(&mut app, Pending::QuantizeCues(vec![id], To::Bar));
        let track = app.library.get(id).unwrap();
        assert_eq!(track.phrases, before);
        assert_eq!(track.cues[1].time_ms, 33_000, "a cue on one is Booth's all the same");
    }

    #[test]
    fn quantizing_is_undone_whole_and_a_track_changed_since_keeps_the_change() {
        let (mut app, first) = window("undo");
        let second = app.library.add(Path::new("/music/b.flac"));
        lay_a_grid(app.library.get_mut(second).unwrap());
        for id in [first, second] {
            a_beat_late(app.library.get_mut(id).unwrap());
        }
        let was = |app: &App, id| {
            let track = app.library.get(id).unwrap();
            (track.cues.clone(), track.phrases.clone())
        };
        let before = was(&app, first);
        does(&mut app, Pending::QuantizeCues(vec![first, second], To::Bar));
        assert!(app.quantized.as_ref().unwrap().said.contains(" on 2 tracks "));
        assert_ne!(was(&app, first), before);

        app.library.get_mut(second).unwrap().cues.remove(0);
        let changed = was(&app, second);
        app.unquantize();
        assert_eq!(was(&app, first), before);
        assert_eq!(was(&app, second), changed);
        assert!(app.said.as_ref().unwrap().1.contains("but for 1 track changed since"));
        assert!(app.quantized.is_none(), "it is offered once");
    }

    #[test]
    fn a_track_with_its_cues_on_the_grid_or_no_grid_is_not_offered_and_not_touched() {
        let (mut app, id) = window("nothing");
        let track = app.library.get_mut(id).unwrap();
        // A millisecond either way is as near as a cue is kept.
        track.cues = vec![cue(1, 33_001, ""), cue(2, 34_499, ""), cue(0, 299_300, "End")];
        assert!(!is_off(track, To::Beat));
        does(&mut app, Pending::QuantizeCues(vec![id], To::Beat));
        assert!(app.quantized.is_none(), "an undo of nothing was offered");
        assert!(app.said.as_ref().unwrap().1.starts_with("Nothing to move"));

        let track = app.library.get_mut(id).unwrap();
        track.has_grid = false;
        track.cues = vec![cue(1, 33_180, "")];
        assert!(!is_off(track, To::Beat) && !is_off(track, To::Bar));
    }

    #[test]
    fn a_track_whose_bars_were_counted_from_its_first_cue_keeps_its_grid_when_that_cue_moves() {
        let (mut app, id) = window("pinned");
        let track = app.library.get_mut(id).unwrap();
        track.downbeat_ms = None;
        track.cues = vec![cue(0, 1_000, "")];
        let before = beat_times(track);
        app.config.snap = false;
        does(&mut app, Pending::MoveCue { id, at: 0, time_ms: 1_180 });
        assert_eq!(times(&app, id), [(0, 1_180)]);
        assert_eq!(beat_times(app.library.get(id).unwrap()), before);
    }

    #[test]
    fn the_lines_things_go_to_are_the_ones_the_waveform_draws() {
        let (mut app, id) = window("lines");
        let track = app.library.get_mut(id).unwrap();
        let agree = |track: &Track| {
            let drawn = beat_times(track);
            assert!(drawn.len() > 100, "{} beats", drawn.len());
            let beats = Lines::of(track, Step::Beat).unwrap();
            let bars = Lines::of(track, Step::Bar).unwrap();
            for (at, beat) in drawn.iter().enumerate() {
                assert_eq!(beats.nearest(*beat), *beat);
                assert_eq!(beats.belongs(*beat), Belongs::Here);
                assert_eq!(bars.nearest(*beat) == *beat, at % 4 == 0, "beat {at} at {beat}");
            }
        };
        // Tempos that are no whole number of milliseconds a beat, as most are.
        for (bpm, one) in [(120.0, 1_000), (127.97, 437), (174.0, 12), (86.3, 1_999)] {
            (track.bpm, track.downbeat_ms) = (bpm, Some(one));
            agree(track);
        }
        // And one that bends, whose beats are kept one by one.
        track.beat_ms = (0..400u32).map(|beat| 640 + beat * 480 + beat * beat / 40).collect();
        agree(track);
    }
}
