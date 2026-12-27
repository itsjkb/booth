//! The deck: the record that is on, across the top of the window.
//!
//! The classic layout has the same things in it, as a waveform under the list
//! and a row of small buttons under that. They are the same things here and go
//! through the same calls, so a cue placed on one is a cue placed on the other.
//! What differs is how much room they get: what is playing is the one thing in
//! the window that is looked at from further away than an arm's length.
//!
//! Its colours do not follow the scheme. Behind it is the record's own sleeve,
//! darkened until white reads on it, and a light scheme's ink on that would be
//! dark grey on dark brown.

use std::sync::Arc;

use egui::{pos2, vec2, Align, Align2, Layout, Mesh, Pos2, Rect, Response, Vec2};

use super::preview::GROUND;
use super::quantize::STEP_HELP;
use super::workspace::{Inks, Quiet};
use super::*;
use crate::config::{clock, Counting};
use crate::library::CueMark;
use crate::theme::icon;
use crate::wave::rolling;

/// The names and the readings.
const INK: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF3);
/// The play button, and what is drawn on it.
const PLAY: Color32 = Color32::from_rgb(0xF5, 0xA9, 0x3B);
const ON_PLAY: Color32 = Color32::from_rgb(0x17, 0x12, 0x0A);

/// What the deck keeps from one frame to the next.
pub(super) struct Deck {
    pub(super) art: preview::Previews,
    /// The last sleeve there was, which stays behind the deck until the next
    /// one has been read. Without it, going down a list of records blinks
    /// between every two of them.
    behind: Option<Arc<preview::Pictures>>,
    measured: Option<Measured>,
    pub(super) clock: Clock,
    /// Where the playhead was last put by the music, and where the pictures are
    /// to have it: see [`App::drawn_playhead`].
    pub(super) shown: Option<(u32, u32)>,
    /// How loud it was before it was silenced.
    loud: f32,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            art: preview::Previews::deck(),
            behind: None,
            measured: None,
            clock: Clock::default(),
            shown: None,
            loud: 1.0,
        }
    }
}

/// What reading the whole of a waveform comes to. Kept, because it is half a
/// million bytes and the deck is drawn sixty times a second.
struct Measured {
    of: (u32, usize, usize),
    ceiling: f32,
    levels: Vec<[f32; 3]>,
}

/// How many columns the picture of the whole record is drawn in: about one to
/// a pixel on the widest screen, and no wider than that is worth.
const COLUMNS: usize = 2000;

/// Where the music is in between the moments the sound card says so.
///
/// It says so once a buffer, which is every eleven to twenty-three
/// milliseconds, and how good its word is for the moments between is up to the
/// device. Where it is no good a window that draws every sixteen moves the
/// record by nothing, by one step or by two. On a playhead crossing a still
/// picture nobody would see it. On a picture crossing a still playhead it is a
/// judder from edge to edge.
#[derive(Default)]
pub(super) struct Clock {
    /// When it was last read, and what it said.
    last: Option<(f64, f64)>,
}

impl Clock {
    /// Further out than this and the music jumped rather than drifted: a cue
    /// was pressed, a loop went round. Wider than the longest buffer, and
    /// narrower than the shortest jump anybody makes on purpose.
    const JUMPED: f64 = 0.06;
    /// How long it takes to pull most of the way back to what is reported.
    const SETTLES: f64 = 0.25;

    pub(super) fn read(&mut self, now: f64, reported: f64) -> f64 {
        let position = match self.last {
            Some((then, position)) => {
                let gone = (now - then).max(0.0);
                let expected = position + gone;
                let out = reported - expected;
                match out.abs() > Self::JUMPED {
                    true => reported,
                    false => expected + out * (1.0 - (-gone / Self::SETTLES).exp()),
                }
            }
            None => reported,
        };
        self.last = Some((now, position));
        position
    }

    /// The music stopped, or something else is being looked at.
    pub(super) fn stop(&mut self) {
        self.last = None;
    }
}

/// Where everything on the deck goes, from the height of the window.
///
/// One sum rather than a layout left to find its own level, because the two
/// columns have to agree: the foot of the sleeve is the foot of the waveform,
/// the play button is level with the picture of the whole record, and the
/// volume is level with the pads.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) struct Places {
    height: f32,
    /// At either side, and between the columns.
    inset: f32,
    /// The strip the window's own buttons are in.
    top: f32,
    /// The sleeve, which is square.
    art: f32,
    /// How much of the sleeve's height the title beside it takes. The waveform
    /// has the rest.
    title: f32,
    gap: f32,
    /// The whole record, and its sections under it.
    overview: f32,
    pads: f32,
    foot: f32,
}

/// The same, on a screen.
struct Laid {
    top: Rect,
    sleeve: Rect,
    title: Rect,
    wave: Rect,
    overview: Rect,
    pads: Rect,
    transport: Rect,
    volume: Rect,
}

/// The sleeve and everything beside it when the deck is down to one line.
const LINE: f32 = 64.0;

/// Between the two rows of buttons beside the play button.
const ROWS_APART: f32 = 4.0;

/// How far a row of buttons may run past its column, which is the margin round
/// the word on the last of them.
const SPARE: f32 = 4.0;

impl Places {
    pub(super) fn new(window: f32) -> Self {
        let scale = (window / 1000.0).clamp(0.62, 1.0);
        let sized = |size: f32, least: f32| (size * scale).max(least).round();
        // Two fifths of a tall window and a little under half of a short one.
        // Any less and the waveform is a stripe; any more and there is no list.
        let height = (window * 0.29 + 100.0).clamp(250.0, 440.0).round();
        let (top, inset) = (sized(44.0, 34.0), sized(20.0, 14.0));
        let (gap, overview) = (sized(11.0, 7.0), sized(62.0, 48.0));
        let (pads, foot) = (sized(38.0, 30.0), sized(16.0, 10.0));
        let art = height - top - overview - pads - foot - 2.0 * gap;
        let title = (art * 72.0 / 208.0).clamp(40.0, 80.0).round();
        Self { height, inset, top, art, title, gap, overview, pads, foot }
    }

    /// How tall the deck is when it is down to one line.
    fn slim(&self) -> f32 {
        self.top + LINE + 14.0
    }

    /// As wide as the sleeve with its margins, so that the list starts where
    /// the waveform does.
    pub(super) fn sidebar(&self) -> f32 {
        (self.art + 2.0 * self.inset).clamp(190.0, 300.0)
    }

    fn laid(&self, deck: Rect) -> Laid {
        let left = deck.left() + self.inset;
        let beside = left + self.art + self.inset;
        let right = (deck.right() - self.inset).max(beside + 1.0);
        let down = |from: f32, tall: f32| deck.top() + from..=deck.top() + from + tall;
        let sleeve = self.top;
        let row = sleeve + self.art + self.gap;
        let pads = row + self.overview + self.gap;
        let strip = |x: std::ops::RangeInclusive<f32>, y| Rect::from_x_y_ranges(x, y);
        Laid {
            top: strip(left..=right, down(0.0, self.top)),
            sleeve: strip(left..=left + self.art, down(sleeve, self.art)),
            title: strip(beside..=right, down(sleeve, self.title)),
            wave: strip(beside..=right, down(sleeve + self.title, self.art - self.title)),
            overview: strip(beside..=right, down(row, self.overview)),
            transport: strip(left..=left + self.art, down(row, self.overview)),
            pads: strip(beside..=right, down(pads, self.pads)),
            volume: strip(left..=left + self.art, down(pads, self.pads)),
        }
    }
}

/// How much of a record is across the panel before anybody has turned the
/// wheel: thirty-two beats, sixteen either side of the playhead, which is the
/// phrase that is playing and the one that is coming.
const BEATS_ACROSS: f64 = 32.0;

fn thirty_two_beats(track: &Track) -> f32 {
    // Two beats a second where there is no tempo to go by.
    let beat = if track.bpm > 0.0 { 60.0 / track.bpm } else { 0.5 };
    (BEATS_ACROSS * beat / track.duration_secs.max(1.0)).clamp(0.001, 0.999) as f32
}

/// A child to draw in at a place already decided.
fn at(ui: &mut Ui, name: &'static str, place: Rect, layout: Layout) -> Ui {
    let mut inner =
        ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(place).layout(layout));
    inner.spacing_mut().item_spacing = Vec2::ZERO;
    inner
}

fn sideways() -> Layout {
    Layout::left_to_right(Align::Center)
}

/// The sleeve out of focus behind everything, darkening towards the list.
fn backdrop(ui: &Ui, deck: Rect, sleeve: Option<egui::TextureId>) {
    /// How far past the deck the picture runs on each side, in points: a blur
    /// that ended at the window's edge would show where it ended.
    const PAST: f32 = 160.0;
    /// How dark, by how far down. Least at the top, where there is nothing to
    /// read but the title, and nearly the list's own colour at the bottom.
    const SHADE: [(f32, f32); 4] = [(0.0, 0.35), (0.4, 0.5), (0.76, 0.72), (1.0, 0.9)];

    let painter = ui.painter();
    painter.rect_filled(deck, 0.0, GROUND);
    if let Some(id) = sleeve {
        // The width of the deck across a square picture, and from the middle
        // of it: what a sleeve is of is hardly ever in its corners.
        let side = deck.width() + 2.0 * PAST;
        let (from, half) = (PAST / side, deck.height() / side / 2.0);
        let shown = Rect::from_min_max(pos2(from, 0.5 - half), pos2(1.0 - from, 0.5 + half));
        painter.image(id, deck, shown, Color32::WHITE);
    }
    let mut shade = Mesh::default();
    for (down, dark) in SHADE {
        let y = deck.top() + deck.height() * down;
        let color = GROUND.gamma_multiply(dark);
        shade.colored_vertex(pos2(deck.left(), y), color);
        shade.colored_vertex(pos2(deck.right(), y), color);
    }
    for band in 0..SHADE.len() as u32 - 1 {
        let at = band * 2;
        shade.add_triangle(at, at + 1, at + 2);
        shade.add_triangle(at + 1, at + 2, at + 3);
    }
    painter.add(shade);
}

/// The sleeve, or a blank one where the file has no art in it.
fn sleeve(ui: &Ui, place: Rect, radius: u8, art: Option<egui::TextureId>, made: bool) {
    let painter = ui.painter();
    let shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 30,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    painter.add(shadow.as_shape(place, radius));
    match art {
        Some(id) => {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            let picture = egui::epaint::RectShape::filled(place, radius, Color32::WHITE);
            painter.add(picture.with_texture(id, whole));
        }
        None => {
            painter.rect_filled(place, radius, Color32::from_rgb(0x1E, 0x20, 0x24));
            // Only once it is known that there is none. While it is being
            // read, a record that turns into a sleeve is a flicker.
            if made {
                painter.text(
                    place.center(),
                    Align2::CENTER_CENTER,
                    icon::VINYL_RECORD,
                    theme::icons(place.height() * 0.42),
                    Color32::from_white_alpha(38),
                );
            }
        }
    }
}

/// Text cut off with an ellipsis where the room runs out.
fn cut(ui: &Ui, text: &str, font: egui::FontId, ink: Color32, room: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    ui.painter().layout_job(job)
}

/// The name of a track, and which version of it this is said more quietly.
fn name_of(ui: &Ui, track: &Track, size: f32, room: f32) -> Arc<egui::Galley> {
    let name = format!("{}{}", track.browser_title(), track.role.suffix());
    let (name, version) = rows::version_apart(&name);
    let font = theme::title(size);
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font.clone(), INK);
    job.append(version, 0.0, egui::TextFormat::simple(font, Color32::from_white_alpha(148)));
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    ui.painter().layout_job(job)
}

/// The name of whoever made it, or that nobody has said.
fn artist_of(track: &Track) -> &str {
    match track.artist.trim() {
        "" => "Unknown artist",
        artist => artist,
    }
}

/// The round button that starts and stops it.
fn play_button(ui: &mut Ui, place: Rect, playing: bool, waiting: bool, enabled: bool) -> Response {
    let name = if playing { "Pause" } else { "Play" };
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let response = ui.interact(place, ui.id().with("play"), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    let fill = match (enabled, response.hovered()) {
        (false, _) => Color32::from_white_alpha(46),
        (true, true) => Color32::from_rgb(0xFF, 0xBB, 0x58),
        (true, false) => PLAY,
    };
    let (middle, radius) = (place.center(), place.width() / 2.0);
    ui.painter().circle_filled(middle, radius, fill);
    if waiting {
        let place = Rect::from_center_size(middle, Vec2::splat(radius * 0.8));
        egui::Spinner::new().color(ON_PLAY).paint_at(ui, place);
        return response;
    }
    // Drawn rather than set in type: at this size the mark is looked at as a
    // shape, and one from a font sits where the font's line happens to be.
    let ink = if enabled { ON_PLAY } else { Color32::from_white_alpha(120) };
    let tall = radius * 0.7;
    if playing {
        for side in [-1.0, 1.0] {
            let bar = Rect::from_center_size(
                middle + vec2(side * tall * 0.31, 0.0),
                vec2(tall * 0.3, tall),
            );
            ui.painter().rect_filled(bar, tall * 0.06, ink);
        }
    } else {
        // A triangle's middle is a third of the way along it, not half.
        let points = vec![
            middle + vec2(-tall * 0.31, -tall * 0.5),
            middle + vec2(tall * 0.56, 0.0),
            middle + vec2(-tall * 0.31, tall * 0.5),
        ];
        // The line is what rounds the corners off.
        let edge = egui::Stroke::new(radius * 0.07, ink);
        ui.painter().add(egui::Shape::convex_polygon(points, ink, edge));
    }
    response
}

/// One hot cue as a pad: its letter, what it is called and when it comes.
/// Outlined while the deck waits for the beat to go to it on.
pub(super) fn pad(
    ui: &mut Ui,
    size: Vec2,
    letter: u8,
    cue: Option<&CueMark>,
    waits: bool,
) -> Response {
    let (place, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let letter = char::from(b'A' + letter.saturating_sub(1).min(25));
    let title = cue.map(rolling::cue_title).unwrap_or_default();
    response.widget_info(|| {
        let name = match cue {
            Some(_) => format!("{letter} {title}").trim_end().to_string(),
            None => format!("{letter} Empty"),
        };
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
    });

    let painter = ui.painter_at(place);
    let side = if place.width() < 110.0 { 8.0 } else { 11.0 };
    let (middle, right) = (place.center().y, place.right() - side);
    let write = |x: f32, text: Arc<egui::Galley>, ink: Color32| {
        painter.galley(pos2(x, middle - text.size().y / 2.0), text, ink);
    };
    let mark = |ink| painter.layout_no_wrap(letter.to_string(), theme::title(17.0), ink);
    let after = |letter: &egui::Galley| place.left() + side + letter.size().x + 9.0;

    let Some(cue) = cue else {
        let lit = response.hovered();
        let edge = Color32::from_white_alpha(if lit { 70 } else { 31 });
        let inside = egui::StrokeKind::Inside;
        painter.rect_stroke(place, 6.0, egui::Stroke::new(1.0_f32, edge), inside);
        let ink = Color32::from_white_alpha(if lit { 190 } else { 112 });
        let letter = mark(ink);
        let from = after(&letter);
        write(place.left() + side, letter, ink);
        write(from, cut(ui, "Empty", theme::medium(theme::BODY), ink, right - from), ink);
        return response;
    };

    let color = Color32::from_rgb(cue.color[0], cue.color[1], cue.color[2]);
    let lighter = |channel: u8| (f32::from(channel) * 1.12).min(255.0) as u8;
    let fill = match response.hovered() {
        true => Color32::from_rgb(lighter(color.r()), lighter(color.g()), lighter(color.b())),
        false => color,
    };
    let ink = theme::ink_on(color);
    painter.rect_filled(place, 6.0, fill);
    if waits {
        let edge = egui::Stroke::new(2.0_f32, INK);
        painter.rect_stroke(place, 6.0, edge, egui::StrokeKind::Inside);
    }
    let letter = mark(ink);
    let from = after(&letter);
    write(place.left() + side, letter, ink);

    // The name before the time where there is not room for both. A time says
    // where a cue is, which the waveform above says better.
    let quiet = ink.gamma_multiply(0.82);
    let font = theme::medium(theme::BODY);
    let named = painter.layout_no_wrap(title.clone(), font.clone(), ink).size().x;
    let time = painter.layout_no_wrap(clock(cue.time_ms), theme::sans(theme::BODY), quiet);
    let looped = cue.loop_end_ms.is_some_and(|end| end > cue.time_ms);
    let room = right - from;
    let mut edge = right;
    let mark = if looped { 14.0 + 7.0 } else { 0.0 };
    if named + 9.0 + time.size().x + mark <= room {
        edge -= time.size().x;
        write(edge, time, quiet);
        edge -= 7.0;
    }
    if looped && named.min(40.0) + mark <= edge - from {
        let mark = painter.layout_no_wrap(icon::REPEAT.into(), theme::icons(14.0), quiet);
        edge -= mark.size().x;
        write(edge, mark, quiet);
        edge -= 7.0;
    }
    write(from, cut(ui, &title, font, ink, edge - from), ink);
    response
}

/// How loud it is, as a line filled as far as it is.
fn volume_line(ui: &mut Ui, place: Rect, gain: f32) -> (Response, Option<f32>) {
    let response = ui.interact(place, ui.id().with("volume"), egui::Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(gain), "Volume"));
    let line = Rect::from_center_size(place.center(), vec2(place.width(), 4.0));
    let asked = response
        .interact_pointer_pos()
        .map(|at| ((at.x - line.left()) / line.width().max(1.0)).clamp(0.0, 1.0));
    let gain = asked.unwrap_or(gain);
    let to = line.left() + line.width() * gain;
    ui.painter().rect_filled(line, 2.0, Color32::from_white_alpha(46));
    ui.painter().rect_filled(line.with_max_x(to), 2.0, Color32::WHITE);
    if response.hovered() || response.dragged() {
        ui.painter().circle_filled(pos2(to, line.center().y), 6.0, Color32::WHITE);
    }
    (response, asked)
}

impl App {
    /// The deck, and everything that is on it.
    pub(super) fn deck_panel(&mut self, ctx: &egui::Context) {
        let places = Places::new(ctx.content_rect().height());
        let track = self.selected_track().cloned();
        // In a window of its own the waveform is over there, and two of them
        // is one to keep an eye on too many.
        let out = self.is_out(Pane::Prep);
        let slim = self.config.slim_deck || out || track.is_none();
        let height = if slim { places.slim() } else { places.height };
        egui::TopBottomPanel::top("deck")
            .exact_height(height)
            .frame(egui::Frame::NONE.fill(GROUND))
            .show(ctx, |ui| {
                let deck = ui.max_rect();
                ui.expand_to_include_rect(deck);
                let art = track.as_ref().and_then(|track| self.deck.art.get(ctx, track));
                if art.is_some() || track.is_none() {
                    self.deck.behind = art.clone();
                }
                let behind = self.deck.behind.as_ref().and_then(|art| art.backdrop());
                backdrop(ui, deck, behind);

                let laid = places.laid(deck);
                self.deck_tools(ui, laid.top, slim, out);
                match &track {
                    Some(track) if slim => self.deck_line(ui, track, laid.top, art.as_deref()),
                    Some(track) => self.whole_deck(ui, track, &laid, art.as_deref()),
                    None => self.empty_deck(ui, laid.top),
                }
            });
        if let Some(track) = track.filter(|_| self.editing_grid && !out) {
            egui::TopBottomPanel::top("grid tools")
                .frame(bar_frame())
                .show(ctx, |ui| self.grid_tools(ui, &track));
        }
    }

    fn whole_deck(
        &mut self,
        ui: &mut Ui,
        track: &Track,
        laid: &Laid,
        art: Option<&preview::Pictures>,
    ) {
        sleeve(ui, laid.sleeve, 6, art.and_then(preview::Pictures::cover), art.is_some());

        // Everything in the title's strip is set by how tall it is: 36 points
        // where there are 72 to set it in.
        let (title, scale) = (laid.title, laid.title.height() / 72.0);
        let edge = self.readings(ui, track, title, 36.0 * scale, true);
        let room = edge - 24.0 * scale - title.left();
        let name = name_of(ui, track, 36.0 * scale, room);
        let artist = (15.0 * scale).max(12.5);
        let artist =
            cut(ui, artist_of(track), theme::sans(artist), Color32::from_white_alpha(196), room);
        let left = |middle: f32, text: &egui::Galley| {
            pos2(title.left(), title.top() + middle * scale - text.size().y / 2.0)
        };
        let (name_at, artist_at) = (left(16.0, &name), left(50.0, &artist));
        let words = Rect::from_min_size(name_at, name.size())
            .union(Rect::from_min_size(artist_at, artist.size()));
        ui.painter().galley(name_at, name, INK);
        ui.painter().galley(artist_at, artist, INK);
        self.said_on_hover(ui, words, track);

        self.deck_waves(ui, track, laid);
        let mut place = at(ui, "transport", laid.transport, sideways());
        self.deck_transport(&mut place, track, laid.transport);
        let mut place = at(ui, "volume", laid.volume, sideways());
        self.deck_volume(&mut place, track, laid.volume);

        let gap = if laid.pads.width() < 900.0 { 4.0 } else { 6.0 };
        let mut place = at(ui, "pads", laid.pads, sideways());
        place.spacing_mut().item_spacing.x = gap;
        let size = vec2((laid.pads.width() - 7.0 * gap) / 8.0, laid.pads.height());
        self.cue_buttons(&mut place, track, 1..=8, CueLook::Pad(size));
    }

    /// The whole of what the title has no room for.
    fn said_on_hover(&self, ui: &Ui, place: Rect, track: &Track) {
        ui.interact(place, ui.id().with("title"), egui::Sense::hover()).on_hover_text(format!(
            "{}\n{}",
            track.display_title(),
            artist_of(track)
        ));
    }

    /// The tempo, the key and the time, set in from the right. Returns where
    /// they begin.
    fn readings(
        &mut self,
        ui: &mut Ui,
        track: &Track,
        place: Rect,
        size: f32,
        captioned: bool,
    ) -> f32 {
        let total_ms = (track.duration_secs * 1000.0) as u32;
        let at_ms = self.playhead_ms.unwrap_or(0).min(total_ms);
        let time = match self.config.counting {
            Counting::Elapsed => clock(at_ms),
            Counting::Remaining => format!("-{}", clock(total_ms - at_ms)),
        };
        let bpm = match track.bpm > 0.0 {
            true => format!("{:.2}", track.bpm),
            false => "\u{2014}".to_string(),
        };
        let key = if track.key.is_empty() { "\u{2014}" } else { track.key.as_str() };
        let key_ink = rows::key_color_on(key, false).unwrap_or(INK);

        let scale = size / 36.0;
        let small = (13.0 * scale).max(11.5);
        let quiet = Color32::from_white_alpha(176);
        let of = format!("of {}", clock(total_ms));
        // The longest the time gets, so that the tempo and the key do not step
        // to the left as the tenth minute begins.
        let longest = ui.painter().layout_no_wrap(clock(total_ms), theme::title(size), INK);
        let mut edge = place.right();
        for (value, caption, ink, least) in [
            (time.as_str(), of.as_str(), INK, longest.size().x),
            (key, "Key", key_ink, 0.0),
            (bpm.as_str(), "BPM", INK, 0.0),
        ] {
            let value = ui.painter().layout_no_wrap(value.to_owned(), theme::title(size), ink);
            let caption = ui.painter().layout_no_wrap(caption.into(), theme::sans(small), quiet);
            let wide = match captioned {
                true => value.size().x.max(caption.size().x).max(least),
                false => value.size().x.max(least),
            };
            let middle = match captioned {
                true => place.top() + 16.0 * scale,
                false => place.center().y,
            };
            let mut taken = Rect::from_min_size(
                pos2(edge - value.size().x, middle - value.size().y / 2.0),
                value.size(),
            );
            let first = edge == place.right();
            ui.painter().galley(taken.min, value, ink);
            if captioned {
                let at = pos2(
                    edge - caption.size().x,
                    place.top() + 47.0 * scale - caption.size().y / 2.0,
                );
                taken = taken.union(Rect::from_min_size(at, caption.size()));
                ui.painter().galley(at, caption, quiet);
            }
            if first {
                self.time_reading(ui, taken, track, at_ms);
            }
            edge -= wide + 30.0 * scale;
        }
        edge + 30.0 * scale
    }

    /// The time is a button, as it is on a player: where am I and how long
    /// have I got are the two questions asked of a running record, and never
    /// both at once.
    fn time_reading(&mut self, ui: &Ui, place: Rect, track: &Track, at_ms: u32) {
        let response = ui.interact(place, ui.id().with("time"), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Time on the deck")
        });
        if response.on_hover_text(self.time_help(track, at_ms)).clicked() {
            self.pending.push(Pending::CountDifferently);
        }
    }

    /// Everything there is to hear or see of the music, for one frame.
    fn deck_waves(&mut self, ui: &mut Ui, track: &Track, laid: &Laid) {
        self.fetch_picture(track, self.config.deck_paint);
        self.measure_deck(track);
        let beat_ms = beat_times(track);
        let zoom = wave::Zoom {
            start: 0.0,
            span: if self.zoom.is_fit() { thirty_two_beats(track) } else { self.zoom.span },
        };
        let picture = self.picture(track, &beat_ms, self.config.deck_paint, zoom);
        let (ceiling, levels) = match &self.deck.measured {
            Some(measured) => (measured.ceiling, measured.levels.as_slice()),
            None => (1.0, &[][..]),
        };

        let down = Layout::top_down(Align::Min);
        let mut place = at(ui, "music", laid.wave, down);
        let without = self.no_picture(track);
        let rolled = rolling::show(&mut place, &picture, laid.wave.height(), ceiling, without);
        let mut place = at(ui, "whole record", laid.overview, down);
        let tall = laid.overview.height() - rolling::SECTIONS - 3.0;
        let asked = rolling::overview(&mut place, &picture, levels, Some(rolled.view), tall, true);
        place.add_space(3.0);
        let strip = rolling::sections(&mut place, &track.phrases, picture.duration_secs, &beat_ms);

        self.touched_wave(track, asked.or(rolled.touched));
        if let Some(edit) = strip.edit {
            self.pending.push(Pending::EditPhrase { id: track.id, edit });
        }
        if let Some(span) = rolled.span {
            self.zoom = wave::Zoom { start: 0.0, span };
        }
        self.wave_menu(&rolled.response, track);
    }

    /// Read the waveform through, once for each one there is.
    fn measure_deck(&mut self, track: &Track) {
        let Some((id, bands)) = self.waveform.as_ref().filter(|(id, _)| *id == track.id) else {
            self.deck.measured = None;
            return;
        };
        // By where it is as well as whose: measured again, it is another set
        // of bytes under the same number.
        let of = (*id, bands.as_ptr() as usize, bands.len());
        if self.deck.measured.as_ref().is_none_or(|measured| measured.of != of) {
            self.deck.measured = Some(Measured {
                of,
                ceiling: rolling::ceiling(bands),
                levels: rolling::across_the_record(bands, COLUMNS),
            });
        }
    }

    /// What can be asked of the picture itself.
    fn wave_menu(&mut self, response: &Response, track: &Track) {
        response.context_menu(|ui| {
            ui.set_min_width(210.0);
            ui.label(RichText::new("Colours").color(theme::dim()).size(theme::SMALL));
            for mode in wave::Paint::DECK {
                // Offered whatever the record has, and falls back to the
                // colours of the frequencies without stems: greyed out, it
                // would not say that the choice is kept for the next one.
                let ready = mode != wave::Paint::Stems || track.stems.is_complete();
                let about = match ready {
                    true => mode.blurb().to_string(),
                    false => format!("{} \u{2014} no stems yet", mode.blurb()),
                };
                let on = self.config.deck_paint == mode;
                if ui.radio(on, mode.label()).on_hover_text(about).clicked() {
                    self.config.deck_paint = mode;
                    self.layout_moved = true;
                    ui.close();
                }
            }
            ui.separator();
            let (mut snap, mut quantize) = (self.config.snap, self.config.quantize);
            if ui.checkbox(&mut snap, "Snap").on_hover_text(self.snap_help()).clicked() {
                self.pending.push(Pending::FlipSnap);
                ui.close();
            }
            if ui.checkbox(&mut quantize, "Quantize").on_hover_text(self.quantize_help()).clicked()
            {
                self.pending.push(Pending::FlipQuantize);
                ui.close();
            }
            let step = format!("Grid lines: {}", self.config.grid_step.label().to_lowercase());
            ui.menu_button(step, |ui| self.step_items(ui)).response.on_hover_text(STEP_HELP);
            ui.separator();
            self.quantize_items(ui, track);
            ui.separator();
            if ui
                .add_enabled(!self.zoom.is_fit(), egui::Button::new("Show 32 beats"))
                .on_hover_text(
                    "As much of the record as there was before zooming. Esc does it too.",
                )
                .clicked()
            {
                self.pending.push(Pending::FitWave);
                ui.close();
            }
            if ui
                .add_enabled(track.has_grid, egui::Button::new("Fix the grid\u{2026}"))
                .on_hover_text(FIX_GRID)
                .on_disabled_hover_text(NO_GRID)
                .clicked()
            {
                self.editing_grid = true;
                ui.close();
            }
        });
    }

    /// Play, and beside it two rows: the beat loops and the way into the grid,
    /// and under them what the grid does to a press.
    fn deck_transport(&mut self, ui: &mut Ui, track: &Track, place: Rect) {
        let round = (place.height() - 4.0).min(58.0);
        let play = Rect::from_center_size(
            pos2(place.left() + round / 2.0, place.center().y),
            Vec2::splat(round),
        );
        self.deck_play(ui, play, track);

        ui.set_clip_rect(place.expand(2.0).intersect(ui.clip_rect()));
        let beside = place.with_min_x(play.right() + 8.0);
        let tall = ((place.height() - ROWS_APART) / 2.0).floor();
        let upper = beside.with_max_y(beside.top() + tall);
        let lower = beside.with_min_y(beside.bottom() - tall);
        self.loop_buttons(&mut at(ui, "loops", upper, sideways()), track, upper);
        self.grid_buttons(&mut at(ui, "snap and quantize", lower, sideways()), lower);
    }

    /// The beat loops, and the way into the tools for a grid that is wrong.
    fn loop_buttons(&mut self, ui: &mut Ui, track: &Track, place: Rect) {
        let tall = place.height();
        // What there is room for, most used first. A narrow sleeve is a narrow
        // column, and half a button is worse than one in a menu.
        let mut left = place.width();
        let mut fits = |button: &Quiet<'_>, ui: &Ui| {
            left -= button.width(ui);
            left >= -SPARE
        };

        let player = self.player.as_ref().filter(|player| player.loaded() == Some(track.id));
        let region = player.and_then(|player| player.region_secs());
        let running = player.and_then(|player| player.looping());
        let ready = self.player.is_some() && track.has_grid;

        let mark =
            Quiet::icon(icon::REPEAT, if running.is_some() { "Leave the loop" } else { "Loop" })
                .on(running.is_some())
                .tall(tall)
                .slim();
        let (four, eight) =
            (Quiet::text("4").tall(tall).slim(), Quiet::text("8").tall(tall).slim());
        let grid = Quiet::text("Grid").on(self.editing_grid).tall(tall).slim();
        let help = |press| self.beat_loop_help(track, press);
        let (four_help, eight_help) = (help(4), help(8));

        if fits(&mark, ui) {
            let about = match region {
                Some((start, end)) => loop_help(start, end, running.is_some()),
                None => four_help.clone(),
            };
            if ui.add_enabled(ready || region.is_some(), mark).on_hover_text(about).clicked() {
                self.pending.push(match region {
                    Some(_) => Pending::ReloopOrExit,
                    None => Pending::BeatLoop { id: track.id, press: 4 },
                });
            }
        }
        for (press, button, about) in [(4, four, four_help), (8, eight, eight_help)] {
            if fits(&button, ui) && ui.add_enabled(ready, button).on_hover_text(about).clicked() {
                self.pending.push(Pending::BeatLoop { id: track.id, press });
            }
        }
        if fits(&grid, ui)
            && ui
                .add_enabled(track.has_grid, grid)
                .on_hover_text(if self.editing_grid {
                    "Put the grid tools away."
                } else {
                    FIX_GRID
                })
                .on_disabled_hover_text(NO_GRID)
                .clicked()
        {
            self.editing_grid = !self.editing_grid;
        }
    }

    /// Snap, Quantize, and how far apart the lines are that they go by.
    ///
    /// In amber while they are on, where the panels that open are only a shade
    /// lighter: an open panel can be seen to be open, and nothing but these says
    /// what the next press is going to do.
    fn grid_buttons(&mut self, ui: &mut Ui, place: Rect) {
        // Lit, two that touch are one.
        const APART: f32 = 3.0;
        ui.spacing_mut().item_spacing.x = APART;
        let lamp = |button: Quiet<'static>, on: bool| {
            button.on(on).inks(Inks::lamp(PLAY)).tall(place.height()).tight()
        };
        // As it is just now, so that holding ⌘ is seen to turn it round.
        let snap = lamp(Quiet::text("Snap"), self.snapping());
        let quantize = lamp(Quiet::text("Quantize"), self.config.quantize);
        let step = Quiet::text(self.config.grid_step.short()).opens().tall(place.height()).tight();
        // What is left of the row with all three on it. The letter rekordbox's
        // own decks have, where there is not room for the word as well as for
        // how far apart the lines are.
        let left = |quantize: &Quiet<'_>, ui: &Ui| {
            let three = snap.width(ui) + quantize.width(ui) + step.width(ui);
            place.width() + SPARE - three - 2.0 * APART
        };
        let quantize = match left(&quantize, ui) >= 0.0 {
            true => quantize,
            false => lamp(Quiet::text("Q").named("Quantize"), self.config.quantize),
        };
        let fits = left(&quantize, ui) >= 0.0;

        if ui.add(snap).on_hover_text(self.snap_help()).clicked() {
            self.pending.push(Pending::FlipSnap);
        }
        if ui.add(quantize).on_hover_text(self.quantize_help()).clicked() {
            self.pending.push(Pending::FlipQuantize);
        }
        if fits {
            step.menu(ui, |ui| self.step_items(ui)).on_hover_text(STEP_HELP);
        }
    }

    fn deck_play(&mut self, ui: &mut Ui, place: Rect, track: &Track) {
        let playing = self
            .player
            .as_ref()
            .is_some_and(|player| player.loaded() == Some(track.id) && player.is_playing());
        let waiting = self.loading.is_some_and(|(id, _)| id == track.id);
        let button = play_button(ui, place, playing, waiting, self.player.is_some());
        let about = match (&self.player, &self.player_problem) {
            (None, Some(problem)) => format!("There is nothing to play it through: {problem}"),
            (None, None) => "There is nothing to play it through.".to_string(),
            (Some(_), _) => "Play or pause (space)".to_string(),
        };
        if button.on_hover_text(about).clicked() {
            self.pending.push(Pending::TogglePlayback(track.id));
        }
    }

    /// How loud, and the memory cue beside it.
    ///
    /// The memory cue is here because the pads are the hot ones. It is the same
    /// button the classic layout has: it puts one down where there is none, and
    /// is about the one under the playhead where there is.
    fn deck_volume(&mut self, ui: &mut Ui, track: &Track, place: Rect) {
        let Some(player) = &self.player else {
            let problem = self.player_problem.clone().unwrap_or_default();
            let said = RichText::new("No audio out").color(Color32::from_white_alpha(150));
            ui.label(said.size(theme::SMALL)).on_hover_text(problem);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.cue_buttons(ui, track, 0..=0, CueLook::Mark);
            });
            return;
        };
        let gain = player.gain();
        let silent = gain <= 0.0;
        let (name, picture) = match silent {
            true => ("Sound on", icon::SPEAKER_NONE),
            false => ("Mute", icon::SPEAKER_HIGH),
        };
        let button =
            Rect::from_center_size(pos2(place.left() + 8.5, place.center().y), vec2(25.0, 28.0));
        let speaker = ui.interact(button, ui.id().with("speaker"), egui::Sense::click());
        speaker.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        ui.painter().text(
            pos2(place.left(), place.center().y),
            Align2::LEFT_CENTER,
            picture,
            theme::icons(17.0),
            if speaker.hovered() { INK } else { Color32::from_white_alpha(190) },
        );
        let mark = 30.0;
        let line = Rect::from_min_max(
            pos2(place.left() + 29.0, place.center().y - 10.0),
            pos2(place.right() - mark - 6.0, place.center().y + 10.0),
        );
        let (line, asked) = volume_line(ui, line, gain);
        line.on_hover_text(format!("Volume {:.0}%", asked.unwrap_or(gain) * 100.0));
        if speaker.on_hover_text(name).clicked() {
            if !silent {
                self.deck.loud = gain;
            }
            player.set_gain(if silent { self.deck.loud.max(0.1) } else { 0.0 });
        } else if let Some(asked) = asked {
            player.set_gain(asked);
        }

        let mut ui = at(ui, "memory cue", place, Layout::right_to_left(Align::Center));
        self.cue_buttons(&mut ui, track, 0..=0, CueLook::Mark);
    }

    /// The deck on one line: what it is, the whole of it, and how to stop it.
    fn deck_line(
        &mut self,
        ui: &mut Ui,
        track: &Track,
        top: Rect,
        art: Option<&preview::Pictures>,
    ) {
        let line = Rect::from_min_size(top.left_bottom(), vec2(top.width(), LINE));
        let middle = line.center().y;
        let square = Rect::from_center_size(pos2(line.left() + 30.0, middle), Vec2::splat(60.0));
        sleeve(ui, square, 4, art.and_then(preview::Pictures::small), art.is_some());
        let play =
            Rect::from_center_size(pos2(square.right() + 14.0 + 22.0, middle), Vec2::splat(44.0));
        self.deck_play(ui, play, track);

        let from = play.right() + 14.0;
        let edge = self.readings(ui, track, line, 24.0, false);
        let room = ((edge - from) * 0.34).clamp(90.0, 330.0);
        let name = name_of(ui, track, 21.0, room);
        let quiet = Color32::from_white_alpha(196);
        let artist = cut(ui, artist_of(track), theme::sans(theme::BODY), quiet, room);
        let name_at = pos2(from, middle - 10.0 - name.size().y / 2.0);
        let artist_at = pos2(from, middle + 13.0 - artist.size().y / 2.0);
        let words =
            Rect::from_min_size(name_at, vec2(room, name.size().y)).with_max_y(middle + 23.0);
        ui.painter().galley(name_at, name, INK);
        ui.painter().galley(artist_at, artist, INK);
        self.said_on_hover(ui, words, track);

        // What is left over. Under a hundred points it is a smudge, and the
        // name is worth more than it is.
        let whole =
            Rect::from_x_y_ranges(from + room + 14.0..=edge - 24.0, middle - 24.0..=middle + 20.0);
        self.fetch_picture(track, self.config.deck_paint);
        if whole.width() < 100.0 {
            return;
        }
        self.measure_deck(track);
        let beat_ms = beat_times(track);
        let picture = self.picture(track, &beat_ms, self.config.deck_paint, wave::Zoom::default());
        let levels = self.deck.measured.as_ref().map_or(&[][..], |measured| &measured.levels);
        let mut place = at(ui, "whole record", whole, Layout::top_down(Align::Min));
        let tall = whole.height();
        let asked = rolling::overview(&mut place, &picture, levels, None, tall, false);
        self.touched_wave(track, asked);
    }

    /// A deck with nothing on it, which is a new collection or a search that
    /// found nothing.
    fn empty_deck(&mut self, ui: &mut Ui, top: Rect) {
        let line = Rect::from_min_size(top.left_bottom(), vec2(top.width(), LINE));
        let middle = line.center().y;
        let square = Rect::from_center_size(pos2(line.left() + 30.0, middle), Vec2::splat(60.0));
        sleeve(ui, square, 4, None, true);
        let from = square.right() + 18.0;
        let (said, more) = match self.library.tracks.is_empty() {
            true => ("Drop music here", "Files or whole folders, or press Add music under this."),
            false => ("Nothing on the deck", "Pick a track in the list and it is ready to play."),
        };
        let room = line.right() - from;
        let said = cut(ui, said, theme::title(21.0), INK, room);
        let quiet = Color32::from_white_alpha(196);
        let more = cut(ui, more, theme::sans(theme::BODY), quiet, room);
        ui.painter().galley(pos2(from, middle - 10.0 - said.size().y / 2.0), said, INK);
        ui.painter().galley(pos2(from, middle + 13.0 - more.size().y / 2.0), more, INK);
    }

    /// The strip across the top: what is asked of the window rather than of
    /// the record.
    fn deck_tools(&mut self, ui: &mut Ui, place: Rect, slim: bool, out: bool) {
        // The strip is where a title bar would be, and does what one does. Put
        // down before the buttons, so that they are on top of it.
        if self.own_title_bar {
            let strip = Rect::from_x_y_ranges(ui.max_rect().x_range(), place.y_range());
            drag_window_by(ui, strip);
        }

        let mut ui = at(ui, "tools", place, Layout::right_to_left(Align::Center));
        ui.spacing_mut().item_spacing.x = 4.0;
        let ui = &mut ui;
        // Room for the window's own buttons, which are drawn over this strip.
        let lights = if self.own_title_bar { 76.0 } else { 0.0 };
        ui.shrink_clip_rect(place.with_min_x(place.left() + lights));

        if ui
            .add(Quiet::icon(icon::GEAR_SIX, "Settings"))
            .on_hover_text("Settings (\u{2318},)")
            .clicked()
        {
            self.settings = true;
        }
        if !self.is_out(Pane::Inspector) {
            let open = self.config.show_inspector;
            let button = Quiet::icon(icon::SIDEBAR_SIMPLE, "Track details").on(open).turned();
            if ui
                .add(button)
                .on_hover_text("The track's names, notes and measurements, beside the list")
                .clicked()
            {
                self.config.show_inspector = !open;
                self.layout_moved = true;
            }
        }
        // Out in a window of its own, there is nothing here to make smaller.
        if !out && self.selected_track().is_some() {
            let (picture, name) = match slim {
                true => (icon::ARROWS_OUT_LINE_VERTICAL, "Open the deck"),
                false => (icon::ARROWS_IN_LINE_VERTICAL, "Shrink the deck"),
            };
            if ui.add(Quiet::icon(picture, name)).on_hover_text(name).clicked() {
                self.config.slim_deck = !self.config.slim_deck;
                self.layout_moved = true;
            }
        }
        Quiet::icon(icon::CARDS_THREE, "Windows")
            .menu(ui, |ui| self.panes_items(ui))
            .on_hover_text("Put a part of the window in a window of its own");
        Quiet::icon(icon::DOTS_THREE, "More")
            .menu(ui, |ui| self.more_items(ui))
            .on_hover_text("Player settings, missing files and help");
        self.deck_record(ui);
    }

    /// What the classic layout has buttons for along the bottom, and what is
    /// reached for too seldom to have one on the deck.
    fn more_items(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        if ui.button("Player settings\u{2026}").on_hover_text(PLAYER_SETTINGS).clicked() {
            self.my_settings = true;
            ui.close();
        }
        ui.separator();
        self.find_missing_items(ui);
        ui.separator();
        if ui.button("Search help").on_hover_text("What can be typed in the search").clicked() {
            self.help = true;
            ui.close();
        }
        if ui.button("Log").on_hover_text("Open the log in its own window").clicked() {
            self.log.set_open(true);
            ui.close();
        }
    }

    /// Recording the set, and how it is going.
    fn deck_record(&mut self, ui: &mut Ui) {
        self.record_control(ui, |ui, state| match state {
            Recorded::Idle => {
                // The word goes before the icon does: a window too narrow for
                // both still has the button in it.
                let whole = Quiet::with(icon::RECORD, "Record set");
                match whole.width(ui) <= ui.available_width() - 90.0 {
                    true => ui.add(whole),
                    false => ui.add(Quiet::icon(icon::RECORD, "Record set")),
                }
            }
            Recorded::Running { time, failed } => {
                let inks =
                    Inks::on(if failed { PLAY } else { Color32::from_rgb(0xD9, 0x4A, 0x35) });
                ui.add(Quiet::with(icon::RECORD, time).inks(inks).on(true))
            }
        });
    }
}

/// Move the window by a strip of it, as a title bar does.
pub(super) fn drag_window_by(ui: &Ui, strip: Rect) {
    let grip = ui.interact(strip, ui.id().with("title bar"), egui::Sense::click_and_drag());
    if grip.double_clicked() {
        let large = ui.input(|input| input.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!large));
    } else if grip.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// The memory cue as a mark beside the volume.
pub(super) fn memory_mark(ui: &mut Ui, cue: Option<&CueMark>) -> Response {
    let (place, response) = ui.allocate_exact_size(vec2(30.0, 28.0), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Memory cue"));
    if response.hovered() {
        ui.painter().rect_filled(place, 7.0, Color32::from_white_alpha(20));
    }
    let ink = match cue {
        Some(cue) => Color32::from_rgb(cue.color[0], cue.color[1], cue.color[2]),
        None => Color32::from_white_alpha(if response.hovered() { 240 } else { 170 }),
    };
    ui.painter().text(
        place.center(),
        Align2::CENTER_CENTER,
        icon::BOOKMARK_SIMPLE,
        theme::icons(17.0),
        ink,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Phrase;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    #[test]
    fn the_deck_adds_up_and_leaves_room_for_the_list_at_every_height() {
        for window in 560..1600 {
            let window = window as f32;
            let places = Places::new(window);
            let sum = places.top
                + places.art
                + places.gap
                + places.overview
                + places.gap
                + places.pads
                + places.foot;
            assert_eq!(sum, places.height, "at {window}");
            assert!(places.art >= 120.0, "a sleeve of {} at {window}", places.art);
            assert!(places.art - places.title >= 78.0, "no waveform at {window}");
            assert!(window - places.height >= 290.0, "no list at {window}");
        }
    }

    #[test]
    fn the_waveform_and_the_list_start_at_the_same_place() {
        for window in [900.0, 1000.0, 1200.0] {
            let places = Places::new(window);
            let laid = places.laid(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, places.height)));
            assert_eq!(laid.wave.left(), places.sidebar(), "at {window}");
        }
    }

    #[test]
    fn the_foot_of_the_sleeve_is_the_foot_of_the_waveform() {
        let places = Places::new(873.0);
        let laid = places.laid(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, places.height)));
        assert_eq!(laid.sleeve.bottom(), laid.wave.bottom());
        assert_eq!(laid.title.bottom(), laid.wave.top());
        assert_eq!(laid.transport.y_range(), laid.overview.y_range());
        assert_eq!(laid.volume.y_range(), laid.pads.y_range());
        assert_eq!(laid.pads.bottom() + places.foot, places.height);
    }

    #[test]
    fn the_record_moves_evenly_though_the_sound_card_reports_in_steps() {
        // Drawn every sixteenth of a millisecond short of seventeen, and told
        // the time in buffers of twenty-three.
        let (frame, buffer) = (1.0 / 60.0, 1024.0 / 44_100.0);
        let mut clock = Clock::default();
        let mut was = None;
        for at in 0..600 {
            let now = f64::from(at) * frame;
            let reported = (now / buffer).floor() * buffer;
            let shown = clock.read(now, reported);
            assert!((shown - now).abs() < buffer, "{shown} at {now}");
            if let Some(was) = was.replace(shown).filter(|_| at > 60) {
                let step: f64 = shown - was;
                assert!((step - frame).abs() < frame * 0.12, "a step of {step} at {now}");
            }
        }
    }

    #[test]
    fn a_jump_lands_at_once_rather_than_being_slid_to() {
        let mut clock = Clock::default();
        clock.read(0.0, 10.0);
        assert_eq!(clock.read(0.016, 42.0), 42.0);
        // Back, as well: that is a loop going round.
        assert_eq!(clock.read(0.032, 38.0), 38.0);
        clock.stop();
        assert_eq!(clock.read(9.0, 38.01), 38.01);
    }

    #[test]
    fn the_strip_along_the_top_moves_the_window_the_way_a_title_bar_does() {
        let mut harness = Harness::builder().with_size(vec2(600.0, 200.0)).build(|ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                drag_window_by(ui, Rect::from_min_size(Pos2::ZERO, vec2(600.0, 40.0)));
            });
        });
        let moved = |harness: &Harness<'_>| {
            let window = &harness.output().viewport_output[&egui::ViewportId::ROOT];
            window.commands.contains(&egui::ViewportCommand::StartDrag)
        };
        for (from, does) in [(pos2(300.0, 120.0), false), (pos2(300.0, 20.0), true)] {
            harness.hover_at(from);
            harness.step();
            harness.drag_at(from);
            harness.step();
            harness.hover_at(from + vec2(30.0, 0.0));
            harness.step();
            assert_eq!(moved(&harness), does, "from {from:?}");
            harness.drop_at(from + vec2(30.0, 0.0));
            harness.step();
        }
    }

    #[test]
    fn the_volume_goes_to_where_the_line_is_pressed() {
        let place = Rect::from_min_size(pos2(20.0, 20.0), vec2(200.0, 20.0));
        let mut harness = Harness::builder().with_size(vec2(300.0, 60.0)).build_ui_state(
            |ui, gain: &mut f32| {
                if let (_, Some(asked)) = volume_line(ui, place, *gain) {
                    *gain = asked;
                }
            },
            1.0,
        );
        harness.run();
        assert_eq!(harness.get_by_label("Volume").rect(), place);
        harness.hover_at(pos2(70.0, 30.0));
        harness.step();
        harness.drag_at(pos2(70.0, 30.0));
        harness.step();
        assert!((harness.state() - 0.25).abs() < 0.01, "it went to {}", harness.state());
        // Dragged past either end it is all of it or none.
        harness.hover_at(pos2(280.0, 30.0));
        harness.step();
        assert_eq!(*harness.state(), 1.0);
    }

    /// Five minutes at 120 BPM with a kick on every beat from the first second
    /// on, and nothing between them. `given` is the length the track has
    /// against it, in seconds, where the picture has three hundred.
    fn kicks(name: &str, given: f64) -> App {
        let dir =
            std::env::temp_dir().join(format!("booth-kicks-{name}-{given}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut library = Library::new();
        let id = library.add(Path::new("/music/a.mp3"));
        let track = library.get_mut(id).unwrap();
        (track.has_grid, track.bpm, track.duration_secs) = (true, 120.0, given);
        track.downbeat_ms = Some(1_000);
        let section = |start_ms, end_ms, kind: &str| Phrase { start_ms, end_ms, kind: kind.into() };
        track.phrases = vec![section(1_000, 151_000, "intro"), section(151_000, 299_000, "drop")];
        let mut app = App::assemble(
            library,
            dir.join("library.json"),
            Config::default(),
            dir.join("config.json"),
            String::new(),
        );
        app.selected = Some(id);
        // A hundred and fifty columns a second, so seventy-five to a beat.
        let mut bands = vec![0; 3 * 150 * 300];
        for kick in (150..150 * 300).step_by(75) {
            bands[3 * kick] = 127;
        }
        app.waveform = Some((id, bands));
        app
    }

    /// What a length can be out by: nothing, the silence in front of an mp3
    /// measured without it, and a second, for rekordbox writes whole ones.
    const GIVEN: [f64; 4] = [300.0, 299.949, 299.0, 301.0];

    /// How far a line is from the kick nearest it, in points. A kick starts
    /// where the first of the bars it is drawn as does.
    fn off_the_kicks(line: f32, bars: &[f32]) -> f32 {
        let starts = |bar: &&f32| !bars.iter().any(|other| (0.1..1.5).contains(&(*bar - other)));
        bars.iter().filter(starts).map(|kick| (kick - line).abs()).fold(f32::MAX, f32::min)
    }

    /// The pixel the kick starts in, and half a line's width.
    const ON_IT: f32 = 1.5;

    #[test]
    fn the_decks_lines_are_on_the_kicks_to_the_end_whatever_length_the_track_was_given() {
        for given in GIVEN {
            let mut app = kicks("deck", given);
            // Four seconds across, so that the twentieth of a second an mp3 can
            // be out by is seventeen points.
            app.zoom = wave::Zoom { start: 0.0, span: 4.0 / 300.0 };
            let size = vec2(1600.0, 390.0);
            let laid = Places::new(1000.0).laid(Rect::from_min_size(Pos2::ZERO, size));
            let (music, whole) = (laid.wave, laid.overview);
            let mut harness = Harness::builder().with_size(size).build_ui_state(
                move |ui, app: &mut App| {
                    let track = app.library.tracks[0].clone();
                    app.deck_waves(ui, &track, &laid);
                },
                app,
            );
            // Each of them on a beat.
            for playhead in [3_000, 151_000, 297_000] {
                let of = format!("{given} s, at {playhead} ms");
                harness.state_mut().playhead_ms = Some(playhead);
                harness.run();
                let (mut bars, mut lines, mut across_it) = (vec![], vec![], vec![]);
                for clipped in &harness.output().shapes {
                    match &clipped.shape {
                        egui::Shape::Mesh(mesh) if music.contains(mesh.vertices[0].pos) => {
                            bars.extend(mesh.vertices.chunks(4).map(|bar| bar[0].pos.x));
                        }
                        egui::Shape::Rect(drawn) if music.contains(drawn.rect.center()) => {
                            let on_a_beat = [43, 16].map(Color32::from_white_alpha);
                            if on_a_beat.contains(&drawn.fill) || drawn.fill == Color32::WHITE {
                                lines.push(drawn.rect.center().x);
                            }
                        }
                        // The playhead over the whole record, and the sections.
                        egui::Shape::Rect(drawn) if whole.contains(drawn.rect.center()) => {
                            let section = drawn.rect.height() == rolling::SECTIONS;
                            across_it.extend(section.then_some(drawn.rect.left()));
                            let head = drawn.fill == Color32::WHITE;
                            across_it.extend(head.then_some(drawn.rect.center().x));
                        }
                        _ => {}
                    }
                }
                assert!(lines.len() > 7, "{of}: only {} lines", lines.len());
                for line in lines {
                    let off = off_the_kicks(line, &bars);
                    assert!(off <= ON_IT, "{of}: the line at {line} is {off} off its kick");
                }
                if playhead == 151_000 {
                    let [head, _, second] = across_it[..] else { panic!("{of}: {across_it:?}") };
                    assert!((second - head).abs() < 1.0, "{of}: {second}, and the music {head}");
                }
            }
        }
    }

    #[test]
    fn a_picture_has_the_playhead_where_it_will_be_heard_until_somebody_moves_it() {
        let mut app = kicks("shown", GIVEN[0]);
        let track = app.library.tracks[0].clone();
        let drawn_at = |app: &App, secs: f64| {
            let picture = app.picture(&track, &[], app.config.deck_paint, wave::Zoom::default());
            let at = f64::from(picture.position.unwrap()) * picture.duration_secs;
            assert!((at - secs).abs() < 1e-3, "drawn at {at} s, for {secs}");
        };
        app.playhead_ms = Some(40_000);
        drawn_at(&app, 40.0);
        app.deck.shown = Some((40_000, 40_033));
        drawn_at(&app, 40.033);
        // Pressed somewhere else, in the frame that is being drawn.
        app.playhead_ms = Some(60_000);
        drawn_at(&app, 60.0);
    }

    #[test]
    fn the_classic_waveforms_lines_are_on_the_kicks_as_well() {
        for given in GIVEN {
            let mut app = kicks("classic", given);
            // Four seconds again, half way in, where the second section starts.
            // No beat is right on either edge, where its kick would be outside.
            app.zoom = wave::Zoom { start: 149.1 / 300.0, span: 4.0 / 300.0 };
            let mut harness = Harness::builder().with_size(vec2(1200.0, 200.0)).build_ui_state(
                |ui, app: &mut App| {
                    let track = app.library.tracks[0].clone();
                    app.draw_wave(ui, &track);
                },
                app,
            );
            harness.run();
            let strip = harness.get_by_label("phrases").rect();
            let (mut bars, mut lines) = (vec![], vec![]);
            for clipped in &harness.output().shapes {
                match &clipped.shape {
                    egui::Shape::LineSegment { points, .. } => lines.push(points[0].x),
                    egui::Shape::Rect(drawn) if drawn.rect.top() >= strip.top() => {
                        // Where the drop starts, which is on a beat too.
                        let inside = strip.x_range().contains(drawn.rect.left() - 1.0);
                        lines.extend(
                            (inside && drawn.rect.width() > 1.0).then_some(drawn.rect.left()),
                        );
                    }
                    egui::Shape::Rect(drawn) if drawn.rect.width() <= 1.0 => {
                        bars.push(drawn.rect.left());
                    }
                    _ => {}
                }
            }
            assert!(lines.len() > 7, "{given} s: only {} lines", lines.len());
            for line in lines {
                let off = off_the_kicks(line, &bars);
                assert!(off <= ON_IT, "{given} s: the line at {line} is {off} off its kick");
            }
        }
    }

    #[test]
    fn a_record_with_no_tempo_still_has_a_stretch_of_it_to_show() {
        let mut track = Track { duration_secs: 320.0, bpm: 120.0, ..Track::placeholder(1) };
        assert!((thirty_two_beats(&track) - 0.05).abs() < 0.0001);
        track.bpm = 0.0;
        assert!((thirty_two_beats(&track) - 0.05).abs() < 0.0001);
        // And one with no length either is not divided by.
        track.duration_secs = 0.0;
        assert!(thirty_two_beats(&track) < 1.0);
    }
}
