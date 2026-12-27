//! The deck's waveform: the music running past a playhead that stays put.
//!
//! The panel in the classic layout shows a stretch of the record and walks the
//! playhead across it. A player does it the other way round, and so does
//! everything else a DJ stands in front of: the playhead is in the middle and
//! the record goes by. What is coming is then always the same distance from
//! the eye, which is what lets a drop be seen arriving rather than looked for.
//!
//! Under it is the whole record in one line, with its cues by letter and its
//! sections by name. All of it is drawn from the bytes the drive is written
//! from, like the other panel, and what can be done to a cue or a section is
//! the same code in both.

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{
    pos2, vec2, Align2, CornerRadius, CursorIcon, Mesh, Pos2, Response, WidgetInfo, WidgetType,
};

use super::*;

/// The three bands drawn one over another: lows, mids, highs.
///
/// Fixed rather than the scheme's. They are only ever drawn on the deck's dark
/// panel or as the small pictures in the list, and those are made off the
/// painting thread and kept, so a scheme that recoloured them would leave half
/// a list in the colours of the last one.
pub const LAYERS: [Color32; 3] = [
    Color32::from_rgb(0x2F, 0x66, 0xE6),
    Color32::from_rgb(0xF0, 0xA0, 0x40),
    Color32::from_rgb(0xFF, 0xF7, 0xEA),
];

/// How much of the height each band may use, lows first.
///
/// Drawn to one scale the three sit on top of each other on a modern master,
/// where every band is pressed up against the same limit, and the picture is
/// one colour with a fringe. Holding the mids and the highs in keeps all three
/// showing.
const REACH: [f32; 3] = [1.0, 0.84, 0.62];

/// How far the heights are bent back down.
///
/// The bytes are stored through a curve that lifts quiet passages so that they
/// can be read at all on a player's small screen. Here there is room, and
/// undoing some of it is what gives a kick a point rather than a plateau.
const CURVE: f32 = 1.3;

/// The panel behind the music, whatever the scheme: the bands are picked to be
/// read on it.
const PANEL: Color32 = Color32::from_rgba_premultiplied(6, 7, 8, 199);
/// What the part already played is dimmed with.
const PLAYED: Color32 = Color32::from_rgba_premultiplied(7, 7, 8, 153);

/// The bars of one column, tallest first, as a share of the height there is.
pub fn layered(levels: [f32; 3]) -> [(f32, Color32); 3] {
    let tall = |band: usize| (levels[band] * REACH[band]).clamp(0.0, 1.0).powf(CURVE);
    stacked([tall(0), tall(1), tall(2)], LAYERS)
}

/// The level that fills the panel, for one record.
///
/// What its loudest passages reach rather than full scale, so that a quiet
/// master is as easy to read as a loud one. Just under the top of them rather
/// than the very top: one click in a rip would otherwise set the scale for the
/// whole record, where a kick cut off a hair short is not something anybody
/// can see.
pub fn ceiling(bands: &[u8]) -> f32 {
    // One column in twenty is several a second, which is plenty to know how
    // loud a record gets.
    let (stored, _) = bands.as_chunks::<COLUMN>();
    let mut levels: Vec<u8> =
        stored.iter().step_by(20).map(|column| column[0].max(column[1])).collect();
    levels.sort_unstable();
    match levels.get(levels.len() * 985 / 1000) {
        Some(&loud) if loud > 0 => (loud as f32 / BAND_FULL).min(1.0),
        _ => 1.0,
    }
}

/// A whole record in `columns` columns, each band against the loudest stretch.
///
/// The mean of what each column covers rather than its peak. At a quarter of a
/// second or more to a column every one of them holds a kick, and drawn by
/// their peaks a break and a drop are the same height.
pub fn across_the_record(bands: &[u8], columns: usize) -> Vec<[f32; 3]> {
    let (stored, _) = bands.as_chunks::<COLUMN>();
    if stored.is_empty() || columns == 0 {
        return Vec::new();
    }
    let mut levels: Vec<[f32; 3]> = (0..columns)
        .map(|at| {
            let from = at * stored.len() / columns;
            let to =
                ((at + 1) * stored.len() / columns).clamp(from + 1, stored.len().max(from + 1));
            let covered = &stored[from..to.min(stored.len())];
            let mut sum = [0.0_f32; 3];
            for column in covered {
                for (band, byte) in sum.iter_mut().zip(column) {
                    *band += f32::from(*byte) / BAND_FULL;
                }
            }
            sum.map(|band| band / covered.len().max(1) as f32)
        })
        .collect();

    let mut tallest: Vec<f32> =
        levels.iter().map(|bands| bands.iter().copied().fold(0.0, f32::max)).collect();
    tallest.sort_by(f32::total_cmp);
    let loud = tallest[(tallest.len() * 97 / 100).min(tallest.len() - 1)];
    if loud > 0.0 {
        for band in levels.iter_mut().flatten() {
            *band = (*band / loud).min(1.0);
        }
    }
    levels
}

/// What a cue is called on the deck.
///
/// Its own label, as it was typed: "Get down, I'm getting down" is somebody's
/// words. Only a section's name is tidied, because those are written by the
/// cueing pass in lower case and are the one thing here nobody chose the
/// spelling of. That a cue is a loop is drawn beside it, so the word goes.
pub fn cue_title(cue: &CueMark) -> String {
    let label = cue.label.trim();
    let looped = cue.loop_end_ms.is_some_and(|end| end > cue.time_ms);
    let label = match looped {
        true => label.strip_suffix(" loop").unwrap_or(label),
        false => label,
    };
    match Phrase::KINDS.contains(&label) || label == "vocal" {
        true => theme::label_text(label),
        false => label.to_string(),
    }
}

/// The letter on a hot cue's button.
fn letter(cue: &CueMark) -> char {
    char::from(b'A' + cue.letter.saturating_sub(1).min(25))
}

fn cue_color(cue: &CueMark) -> Color32 {
    Color32::from_rgb(cue.color[0], cue.color[1], cue.color[2])
}

/// What one frame of the deck's waveform came to.
pub struct Rolled {
    pub touched: Option<Touched>,
    /// How much of the record is across the panel, when the wheel changed it.
    pub span: Option<f32>,
    /// What was drawn, for the overview to mark.
    pub view: Zoom,
    /// The panel, for the caller to hang a menu on.
    pub response: Response,
}

/// The furthest out the wheel goes, in seconds across the panel.
///
/// The whole record is underneath. Past a minute or so a beat is narrower than
/// a pixel, and the panel is a second, worse copy of that.
const WIDEST_SECS: f64 = 90.0;

/// A stretch of a record with one moment in the middle of the panel.
///
/// Unlike the classic panel's this does not stop at the ends of the record. At
/// the start of one the left half is empty, as it is on a player, because the
/// alternative is a playhead that leaves the middle at each end and has to be
/// found again.
fn view_at(position: f64, span: f32) -> Zoom {
    Zoom { start: (position - f64::from(span) / 2.0) as f32, span }
}

/// Draw the deck's waveform at this height and let it be worked.
///
/// Dragging pulls the record under the playhead, as a hand on a platter does.
/// Clicking goes to the place clicked, dragging a cue moves it, and the wheel
/// zooms, or runs along the record when it is turned sideways.
///
/// `without` is what to say when there is nothing to draw, since why there is
/// not is known to whoever went to fetch it.
pub fn show(ui: &mut Ui, wave: &Waveform<'_>, height: f32, ceiling: f32, without: &str) -> Rolled {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "waveform"));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);

    let position = f64::from(wave.position.unwrap_or(0.0));
    if wave.columns() == 0 || wave.duration_secs <= 0.0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            without,
            theme::sans(theme::BODY),
            Color32::from_white_alpha(120),
        );
        let view = view_at(position, wave.zoom.span);
        return Rolled { touched: None, span: None, view, response };
    }

    // Never quite the whole of it: a view of everything is how the window says
    // that nobody has zoomed, and a short record would go back to thirty-two
    // beats at the end of its travel.
    let widest = (WIDEST_SECS / wave.duration_secs).clamp(0.001, 0.999) as f32;
    let floor = zoom_floor(wave.columns(), rect.width()).min(widest);
    let (turned, along) = wheel(ui, &response, rect);
    let span = (wave.zoom.span * turned).clamp(floor, widest);

    // The view is held where it was while a cue is being dragged. A playing
    // deck would otherwise pull the record out from under the pointer, and the
    // cue would be put down a bar from where it was taken to.
    let frozen = response.id.with("held-view");
    let still = ui.data(|data| data.get_temp::<f32>(frozen)).filter(|_| response.dragged());

    // Whole physical pixels, and the same ones for everything drawn: the bars
    // are sampled by which pixel of the record they are, so that running the
    // record past slides the picture rather than redrawing it a little
    // differently each frame, which on a waveform is a shimmer.
    let scale = ui.pixels_per_point();
    let across = (rect.width() * scale).round().max(1.0) as i64;
    let settle = |view: Zoom| {
        let whole = across as f64 / f64::from(view.span);
        Zoom { start: ((f64::from(view.start) * whole).round() / whole) as f32, ..view }
    };
    let along = f64::from(along / rect.width() * span);
    let view = settle(match still {
        Some(start) => Zoom { start, span },
        None => view_at((position - along).clamp(0.0, 1.0), span),
    });
    let wave = &Waveform { zoom: view, ..*wave };

    let flags = flags(ui, rect, wave);
    let under = |at: Pos2| {
        let flag = flags.iter().rev().find(|flag| flag.rect.contains(at)).map(|flag| flag.cue);
        flag.or_else(|| cue_under(at, rect, wave))
    };
    let let_go = let_go(ui, &response);
    let held = dragged_cue(ui, &response, under);
    if response.drag_started() && held.is_some() {
        ui.data_mut(|data| data.insert_temp(frozen, view.start));
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<f32>(frozen));
    }

    grid_behind(&painter, rect, wave);
    painter.add(bars(rect, wave, ceiling, scale, across));
    if wave.aligning {
        // Over the music and the full height of it while the grid is being
        // put right, for the reason the other panel does it: a line has to
        // cross the kick to be seen to be on it.
        beat_ticks(&painter, rect, wave);
    } else {
        bar_ends(&painter, rect, wave);
    }
    beat_marks(&painter, rect, wave);
    running_loop(&painter, rect, wave);
    cues(&painter, rect, wave, &flags, held);
    let on = response
        .hover_pos()
        .or_else(|| response.interact_pointer_pos())
        .and_then(under)
        .filter(|_| held.is_none());
    if let Some(at) = response.hover_pos().filter(|_| on.is_none() && !response.dragged()) {
        landing(&painter, rect, wave, at.x);
    }
    going_to(&painter, rect, wave);
    playhead(&painter, rect, wave, wave.position.unwrap_or(0.0));

    ui.ctx().set_cursor_icon(match (held.or(on), response.dragged(), response.hovered()) {
        (Some(_), _, _) => CursorIcon::ResizeHorizontal,
        (None, true, _) => CursorIcon::Grabbing,
        (None, false, true) => CursorIcon::Grab,
        _ => ui.ctx().output(|output| output.cursor_icon),
    });
    let response = match on.and_then(|at| wave.cues.get(at)) {
        Some(cue) => response.on_hover_text(cue_help(cue, wave.words)),
        None => response,
    };

    let marking = wave.aligning && ui.input(|input| input.modifiers.alt);
    let at_ms =
        |fraction: f64| (fraction.clamp(0.0, 1.0) * wave.duration_secs * 1000.0).round() as u32;
    // A press that took hold of nothing is pulling the record along, so what
    // it means is the playhead less how far it was pulled this frame. Nothing
    // while it is held still: asked for again every frame, the place it is
    // already at is a click in the music sixty times a second.
    let pulled = f64::from(pulled(&response) / rect.width() * span);
    let touched = match held.is_none() && response.dragged() {
        true => (pulled != 0.0).then(|| Touched::Scrubbed(at_ms(position - pulled))),
        // Anything else means what is under it.
        false => response.interact_pointer_pos().and_then(|at| {
            let time_ms = time_at(rect, wave, at.x);
            what_was_touched(held, marking, response.clicked(), response.dragged(), time_ms)
        }),
    };
    let touched = match touched {
        None if let_go => Some(Touched::LetGo),
        None if along != 0.0 => Some(Touched::Scrubbed(at_ms(position - along))),
        touched => touched,
    };
    Rolled { touched, span: (turned != 1.0).then_some(span), view, response }
}

/// How far the record was pulled along since the last frame, in points.
///
/// A press is not called a drag until it has gone six points, so the frame
/// that it is called one on has all six of them to make up. Left out, the
/// record starts late and stays that far behind the hand.
fn pulled(response: &Response) -> f32 {
    let moved = match response.drag_started() {
        true => response.total_drag_delta().unwrap_or_default(),
        false => response.drag_delta(),
    };
    moved.x
}

/// What the wheel asked for: how much to scale the view by, and how far to run
/// along the record, in points.
///
/// One or the other. A trackpad reports both on every stroke, and a zoom that
/// drifts or a scrub that breathes is what using them both comes to.
fn wheel(ui: &Ui, response: &Response, rect: Rect) -> (f32, f32) {
    if !response.hovered() {
        return (1.0, 0.0);
    }
    let (scroll, pinched, modifiers) =
        ui.input(|input| (input.smooth_scroll_delta, input.zoom_delta(), input.modifiers));
    let (sideways, turned) = match modifiers.shift {
        true => (scroll.x + scroll.y, 0.0),
        false if scroll.x.abs() > scroll.y.abs() => (scroll.x, 0.0),
        false => (0.0, scroll.y),
    };
    let scaled = (-turned * ZOOM_STEP * 2.0).exp() / pinched.max(0.01);
    (scaled, sideways.clamp(-rect.width(), rect.width()))
}

/// The part of the panel the bars may use, about its own middle.
///
/// The flags hang in the top of the panel and the memory cues stand on the
/// bottom, so the music sits a little below the centre of what is left.
fn stage(rect: Rect) -> (f32, f32) {
    let half = (rect.height() - 34.0).max(rect.height() * 0.6) / 2.0;
    (rect.center().y + rect.height() * 0.03, half)
}

/// The music, as one mesh: a column to a physical pixel, up to three bars each.
fn bars(rect: Rect, wave: &Waveform<'_>, ceiling: f32, scale: f32, across: i64) -> Mesh {
    let mut mesh = Mesh::default();
    let (middle, reach) = stage(rect);
    let columns = wave.columns();
    let whole = across as f64 / f64::from(wave.zoom.span);
    let first = (f64::from(wave.zoom.start) * whole).round() as i64;
    let paint = wave.effective_paint();
    let left = rect.left().round_to_pixels(scale);
    let ceiling = ceiling.max(f32::EPSILON);

    for pixel in 0..across {
        let at = first + pixel;
        if at < 0 {
            continue;
        }
        let from = (at as f64 / whole * columns as f64) as usize;
        if from >= columns {
            break;
        }
        let to = ((at + 1) as f64 / whole * columns as f64) as usize;
        let mut peaks = [0.0_f32; 3];
        for index in from..to.clamp(from + 1, columns.max(from + 1)) {
            for (peak, value) in peaks.iter_mut().zip(wave.column(index)) {
                *peak = peak.max(value);
            }
        }

        let x = left + pixel as f32 / scale;
        let mut bar = |tall: f32, color: Color32| {
            if tall > 0.0 {
                let half = (tall.min(1.0) * reach).max(0.5);
                mesh.add_colored_rect(
                    Rect::from_min_max(
                        pos2(x, middle - half),
                        pos2(x + 1.0 / scale, middle + half),
                    ),
                    color,
                );
            }
        };
        let [low, mid, high] = peaks;
        let tall = (loudness(low, mid, high) / ceiling).min(1.0).powf(CURVE);
        match paint {
            Paint::Layers | Paint::Bands => {
                for (tall, color) in layered(peaks.map(|peak| peak / ceiling)) {
                    bar(tall, color);
                }
            }
            Paint::Frequency => bar(tall, frequency_color(low, mid, high)),
            Paint::Stems => {
                let color = wave
                    .stems
                    .map(|stems| stems.color_at(from * stems.columns() / columns.max(1)))
                    .unwrap_or(theme::rule());
                bar(tall, color);
            }
        }
    }
    mesh
}

/// How close two lines can be and still be lines, in points.
const CLOSEST: f32 = 9.0;

/// How many beats apart the lines are drawn, so that they stay lines.
///
/// Whole bars, then phrases of four and sixteen bars, as the view widens: the
/// lines left out are always the ones that matter least.
fn beats_apart(per_beat: f32) -> usize {
    [1, BEATS_PER_BAR, 4 * BEATS_PER_BAR, 16 * BEATS_PER_BAR]
        .into_iter()
        .find(|beats| per_beat * *beats as f32 >= CLOSEST)
        .unwrap_or(64 * BEATS_PER_BAR)
}

/// How many bars apart the bars are numbered.
fn bars_apart(per_bar: f32) -> usize {
    [1, 2, 4, 8, 16].into_iter().find(|bars| per_bar * *bars as f32 >= 400.0).unwrap_or(32)
}

/// How far apart two beats are drawn, in points.
fn per_beat(rect: Rect, wave: &Waveform<'_>) -> f32 {
    rect.width() / (wave.beat_ms.len() as f32 * wave.zoom.span.max(f32::EPSILON)).max(1.0)
}

/// Every beat in view that falls on a multiple of `apart`, with where it is.
fn beats_in_view<'a>(
    rect: Rect,
    wave: &'a Waveform<'_>,
    apart: usize,
) -> impl Iterator<Item = (usize, f32)> + 'a {
    let total_ms = wave.duration_secs * 1000.0;
    let from = (f64::from(wave.zoom.start) * total_ms).max(0.0) as u32;
    let to = (f64::from(wave.zoom.start + wave.zoom.span) * total_ms).max(0.0) as u32;
    let first = wave.beat_ms.partition_point(|time| *time < from);
    wave.beat_ms[first..]
        .iter()
        .enumerate()
        .map(move |(at, time)| (first + at, *time))
        .take_while(move |(_, time)| *time <= to)
        .filter(move |(at, _)| at % apart == 0)
        .map(move |(at, time)| (at, cue_x(rect, wave, time)))
}

fn upright(painter: &egui::Painter, x: f32, wide: f32, from: f32, to: f32, color: Color32) {
    painter.rect_filled(
        Rect::from_min_max(pos2(x - wide / 2.0, from), pos2(x + wide / 2.0, to)),
        0.0,
        color,
    );
}

/// The grid, behind the music: enough to see that a passage is on it, and out
/// of the way of the passage.
///
/// With the lines between the beats as well where things are being put on them,
/// and where there is room for them to be lines.
fn grid_behind(painter: &egui::Painter, rect: Rect, wave: &Waveform<'_>) {
    let parts = wave.snapping.map_or(1, crate::snap::Step::parts);
    let per_part = per_beat(rect, wave) / parts as f32;
    for (at, x) in beats_in_view(rect, wave, beats_apart(per_beat(rect, wave))) {
        let alpha = if at % BEATS_PER_BAR == 0 { 43 } else { 16 };
        upright(painter, x, 1.0, rect.top(), rect.bottom(), Color32::from_white_alpha(alpha));
        if per_part >= CLOSEST {
            // From this beat to the next: a grid that bends has its own
            // distance between every two.
            let next = wave.beat_ms.get(at + 1).map_or(x, |next| cue_x(rect, wave, *next));
            for part in 1..parts {
                let x = x + (next - x) * part as f32 / parts as f32;
                let faint = Color32::from_white_alpha(9);
                upright(painter, x, 1.0, rect.top(), rect.bottom(), faint);
            }
        }
    }
}

/// A red mark at each end of a bar line, where a player puts it, and the
/// number of the bar every so often.
fn bar_ends(painter: &egui::Painter, rect: Rect, wave: &Waveform<'_>) {
    let per_beat = per_beat(rect, wave);
    let numbered = bars_apart(per_beat * BEATS_PER_BAR as f32) * BEATS_PER_BAR;
    for (at, x) in beats_in_view(rect, wave, beats_apart(per_beat).max(BEATS_PER_BAR)) {
        upright(painter, x, 2.0, rect.top(), rect.top() + 5.0, DOWNBEAT);
        upright(painter, x, 2.0, rect.bottom() - 5.0, rect.bottom(), DOWNBEAT);
        if at % numbered == 0 {
            painter.text(
                pos2(x + 6.0, rect.bottom() - 2.0),
                Align2::LEFT_BOTTOM,
                (at / BEATS_PER_BAR + 1).to_string(),
                theme::medium(11.0),
                Color32::from_white_alpha(144),
            );
        }
    }
}

/// How tall a hot cue's flag is.
const FLAG: f32 = 20.0;

/// A hot cue's flag, laid out before anything is drawn so that it can be taken
/// hold of where it is going to be.
struct Flag {
    cue: usize,
    rect: Rect,
    words: std::sync::Arc<egui::Galley>,
    ink: Color32,
}

fn flags(ui: &Ui, rect: Rect, wave: &Waveform<'_>) -> Vec<Flag> {
    let mut hot: Vec<(usize, &CueMark)> =
        wave.cues.iter().enumerate().filter(|(_, cue)| cue.letter != 0).collect();
    hot.sort_by_key(|(_, cue)| (cue.time_ms, cue.letter));

    let mut flags: Vec<Flag> = Vec::new();
    for (index, cue) in hot {
        let x = cue_x(rect, wave, cue.time_ms);
        if x < rect.left() - 260.0 || x > rect.right() {
            continue;
        }
        let ink = theme::ink_on(cue_color(cue));
        let title = cue_title(cue);
        let words = match title.is_empty() {
            true => letter(cue).to_string(),
            false => format!("{}  {title}", letter(cue)),
        };
        let mut job = egui::text::LayoutJob::simple_singleline(words, theme::medium(12.0), ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(220.0);
        let words = ui.painter().layout_job(job);
        // Beside the one before it rather than over it: a loop saved on a drop
        // is two flags on one line, and both are buttons somebody will press.
        let after = flags.last().map_or(f32::NEG_INFINITY, |flag| flag.rect.right() + 2.0);
        let left = (x - 1.0).max(after);
        flags.push(Flag {
            cue: index,
            rect: Rect::from_min_size(pos2(left, rect.top()), vec2(words.size().x + 14.0, FLAG)),
            words,
            ink,
        });
    }
    flags
}

/// The cues over the music: each hot one a line and a flag, each memory one a
/// mark on the bottom edge, and each saved loop a wash as long as it runs.
fn cues(
    painter: &egui::Painter,
    rect: Rect,
    wave: &Waveform<'_>,
    flags: &[Flag],
    held: Option<usize>,
) {
    for cue in wave.cues.iter().filter(|cue| cue.letter != 0) {
        let Some(end_ms) = cue.loop_end_ms.filter(|end| *end > cue.time_ms) else { continue };
        let (from, to) = (cue_x(rect, wave, cue.time_ms), cue_x(rect, wave, end_ms));
        if to > rect.left() && from < rect.right() {
            let run = Rect::from_min_max(pos2(from, rect.top()), pos2(to, rect.bottom()));
            painter.rect_filled(run, 0.0, cue_color(cue).gamma_multiply(0.2));
        }
    }
    for flag in flags {
        let cue = &wave.cues[flag.cue];
        let color = match held == Some(flag.cue) {
            true => Color32::WHITE,
            false => cue_color(cue),
        };
        let ink = if held == Some(flag.cue) { theme::ink_on(color) } else { flag.ink };
        let x = cue_x(rect, wave, cue.time_ms);
        upright(painter, x, 2.5, rect.top(), rect.bottom(), color);
        painter.rect_filled(flag.rect, CornerRadius { se: 5, ..CornerRadius::ZERO }, color);
        let at = pos2(flag.rect.left() + 7.0, flag.rect.center().y - flag.words.size().y / 2.0);
        painter.galley_with_override_text_color(at, flag.words.clone(), ink);
    }
    for (index, cue) in wave.cues.iter().enumerate().filter(|(_, cue)| cue.letter == 0) {
        let x = cue_x(rect, wave, cue.time_ms);
        if x < rect.left() - 9.0 || x > rect.right() + 9.0 {
            continue;
        }
        let (color, tall) = match held == Some(index) {
            true => (Color32::WHITE, 12.0),
            false => (cue_color(cue), 8.0),
        };
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(x - 5.0, rect.bottom()),
                pos2(x, rect.bottom() - tall),
                pos2(x + 5.0, rect.bottom()),
            ],
            color,
            Stroke::NONE,
        ));
    }
}

fn playhead(painter: &egui::Painter, rect: Rect, wave: &Waveform<'_>, position: f32) {
    let x = rect.left() + rect.width() * wave.zoom.across(f64::from(position));
    // A dark edge, because it stands in the middle of the picture and the
    // picture is as light as it is wherever the music is loud.
    upright(painter, x, 5.0, rect.top(), rect.bottom(), Color32::from_black_alpha(170));
    upright(painter, x, 2.0, rect.top(), rect.bottom(), Color32::WHITE);
}

/// How far the overview's music starts below its top edge, which is where the
/// cues' letters hang.
const LETTERS: f32 = 9.0;

/// The whole record in one line, and where in it the deck is.
///
/// `levels` is from [`across_the_record`]. `view` is what the panel above it
/// shows, or nothing where there is no panel. `lettered` draws each hot cue as
/// its letter; without it, as a tick. Returns what the pointer did, which is
/// only ever about the playhead: a cue is too small here to take hold of.
pub fn overview(
    ui: &mut Ui,
    wave: &Waveform<'_>,
    levels: &[[f32; 3]],
    view: Option<Zoom>,
    height: f32,
    lettered: bool,
) -> Option<Touched> {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "whole track"));
    let wave = &Waveform { zoom: Zoom::default(), ..*wave };
    // Taller than the line itself, because the playhead runs on into the
    // sections under it.
    let painter = ui.painter_at(rect.expand2(vec2(1.0, 3.0)));
    let floor = rect.bottom();
    let reach = rect.height() - LETTERS;

    if !levels.is_empty() {
        let mut mesh = Mesh::default();
        let wide = rect.width() / levels.len() as f32;
        for (at, bands) in levels.iter().enumerate() {
            let x = rect.left() + at as f32 * wide;
            for (tall, color) in layered(*bands) {
                if tall > 0.0 {
                    let top = floor - (tall * reach).max(0.5);
                    let bar = Rect::from_min_max(pos2(x, top), pos2(x + wide, floor));
                    mesh.add_colored_rect(bar, color);
                }
            }
        }
        painter.add(mesh);
    }

    let mut after = f32::NEG_INFINITY;
    let mut hot: Vec<&CueMark> = wave.cues.iter().filter(|cue| cue.letter != 0).collect();
    hot.sort_by_key(|cue| (cue.time_ms, cue.letter));
    if wave.duration_secs <= 0.0 {
        return None;
    }
    let mut tabs = Vec::new();
    for cue in hot {
        let x = cue_x(rect, wave, cue.time_ms);
        let color = cue_color(cue);
        if !lettered {
            upright(&painter, x, 3.0, rect.top(), rect.top() + 8.0, color);
            continue;
        }
        painter.rect_filled(
            Rect::from_min_max(pos2(x, rect.top()), pos2(x + 1.5, floor)),
            0.0,
            color,
        );
        let tab = Rect::from_min_size(pos2(x.max(after + 1.0), rect.top()), Vec2::splat(13.0));
        after = tab.right();
        tabs.push((tab, cue, color));
    }

    let position = wave.position.unwrap_or(0.0);
    let x = rect.left() + rect.width() * position;
    let played = Rect::from_min_max(pos2(rect.left(), rect.top() + LETTERS), pos2(x, floor));
    painter.rect_filled(played, 0.0, PLAYED);
    // Over what is dimmed rather than under it: a cue behind the playhead is
    // still a cue somebody can go back to.
    for (tab, cue, color) in tabs {
        painter.rect_filled(tab, CornerRadius { ne: 3, se: 3, ..CornerRadius::ZERO }, color);
        painter.text(
            tab.center(),
            Align2::CENTER_CENTER,
            letter(cue),
            theme::medium(10.0),
            theme::ink_on(color),
        );
    }
    if let Some(view) = view {
        let edge = |fraction: f32| rect.left() + rect.width() * fraction.clamp(0.0, 1.0);
        painter.rect_stroke(
            Rect::from_min_max(
                pos2(edge(view.start), rect.top() + LETTERS + 4.0),
                pos2(edge(view.start + view.span), floor),
            ),
            0.0,
            Stroke::new(1.0_f32, Color32::from_white_alpha(102)),
            egui::StrokeKind::Inside,
        );
    }
    going_to(&painter, rect, wave);
    upright(&painter, x, 2.0, rect.top() + LETTERS - 1.0, floor + 3.0, Color32::WHITE);

    let touched = response.interact_pointer_pos().and_then(|at| {
        let time_ms = time_at(rect, wave, at.x);
        what_was_touched(None, false, response.clicked(), response.dragged(), time_ms)
    });
    let touched = touched.or(response.drag_stopped().then_some(Touched::LetGo));
    if let Some(at) = response.hover_pos() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        response.on_hover_text_at_pointer(crate::app::time_text(time_at(rect, wave, at.x)));
    }
    touched
}

/// How tall the line of sections under the overview is.
pub const SECTIONS: f32 = 17.0;

/// The sections of the record by name, under the overview of it.
///
/// Neighbours of one kind are named once. rekordbox cuts a build of
/// thirty-two bars into four of eight, and "Build Build Build Build" says no
/// more than "Build" with the cuts showing in it.
pub fn sections(ui: &mut Ui, phrases: &[Phrase], duration_secs: f64, beat_ms: &[u32]) -> Strip {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), SECTIONS), Sense::click_and_drag());
    if phrases.is_empty() || duration_secs <= 0.0 {
        return Strip::default();
    }
    let painter = ui.painter_at(rect);
    let sections = Sections {
        rect,
        zoom: Zoom::default(),
        phrases,
        beat_ms,
        total_ms: duration_secs * 1000.0,
    };
    for run in phrases.chunk_by(|before, after| before.kind == after.kind) {
        let from = sections.across(run[0].start_ms);
        let to = sections.across(run[run.len() - 1].end_ms) - 2.0;
        if to <= from {
            continue;
        }
        let block = Rect::from_x_y_ranges(from..=to, rect.y_range());
        painter.rect_filled(block, 3.0, theme::phrase_color(&run[0].kind).gamma_multiply(0.36));
        let ink = Color32::from_white_alpha(230);
        let name =
            painter.layout_no_wrap(theme::label_text(&run[0].kind), theme::medium(11.0), ink);
        let named = name.size().x + 13.0;
        let fits = named < block.width();
        for phrase in &run[1..] {
            let x = sections.across(phrase.start_ms);
            if !fits || x > from + named {
                upright(
                    &painter,
                    x,
                    1.5,
                    rect.top(),
                    rect.bottom(),
                    Color32::from_black_alpha(190),
                );
            }
        }
        if fits {
            painter.galley(pos2(from + 7.0, rect.center().y - name.size().y / 2.0), name, ink);
        }
    }
    sections.worked(
        ui,
        response,
        "The arrangement, section by section. Drag a boundary to move it, or right-click a \
         section to rename, split or join it.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    fn cue(letter: u8, time_ms: u32, label: &str) -> CueMark {
        CueMark {
            letter,
            time_ms,
            label: label.into(),
            color: [255, 128, 0],
            loop_end_ms: None,
            yours: false,
        }
    }

    /// A hundred seconds of music at a hundred and fifty columns each.
    fn record() -> Vec<u8> {
        (0..15_000_u32).flat_map(|at| [(at % 100) as u8, 60, 30]).collect()
    }

    fn wave<'a>(bands: &'a [u8], cues: &'a [CueMark], position: f32) -> Waveform<'a> {
        Waveform {
            bands,
            duration_secs: 100.0,
            beat_ms: &[],
            cues,
            position: Some(position),
            paint: Paint::Layers,
            stems: None,
            zoom: Zoom { start: 0.0, span: 0.1 },
            marks: &[],
            words: &[],
            aligning: false,
            looping: None,
            snapping: None,
            waiting: None,
        }
    }

    /// The deck's waveform with a playhead that goes where it is sent, and the
    /// last thing that was done to it.
    struct Deck {
        bands: Vec<u8>,
        cues: Vec<CueMark>,
        position: f32,
        touched: Option<Touched>,
        view: Zoom,
    }

    fn deck(position: f32, cues: Vec<CueMark>) -> Harness<'static, Deck> {
        let state = Deck { bands: record(), cues, position, touched: None, view: Zoom::default() };
        Harness::builder().with_size(vec2(600.0, 200.0)).build_ui_state(
            |ui, deck: &mut Deck| {
                let wave = wave(&deck.bands, &deck.cues, deck.position);
                let rolled = show(ui, &wave, 120.0, 1.0, "nothing");
                deck.view = rolled.view;
                if rolled.touched.is_some() {
                    deck.touched = rolled.touched;
                }
            },
            state,
        )
    }

    #[test]
    fn the_playhead_is_in_the_middle_from_the_first_beat_to_the_last() {
        for position in [0.0, 0.03, 0.5, 1.0] {
            let harness = deck(position, vec![]);
            let across = harness.state().view.across(f64::from(position));
            assert!((across - 0.5).abs() < 0.002, "at {position} it was {across} across");
        }
    }

    #[test]
    fn a_click_goes_to_the_moment_under_the_pointer() {
        let mut harness = deck(0.5, vec![]);
        let panel = harness.get_by_label("waveform").rect();
        // A quarter of the way along ten seconds with fifty in the middle.
        press(&mut harness, pos2(panel.left() + panel.width() * 0.25, panel.center().y));
        let Some(Touched::Pressed(ms)) = harness.state().touched else {
            panic!("the click went nowhere: {:?}", harness.state().touched);
        };
        assert!(ms.abs_diff(47_500) < 60, "it went to {ms}");
    }

    fn press(harness: &mut Harness<'_, Deck>, at: Pos2) {
        harness.hover_at(at);
        harness.run();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        harness.run();
    }

    /// Press at one place, move to another, and stop there with the button
    /// still down.
    fn pull(harness: &mut Harness<'_, Deck>, from: Pos2, to: Pos2) {
        harness.hover_at(from);
        harness.run();
        harness.drag_at(from);
        harness.run();
        harness.hover_at(to);
        harness.run();
    }

    #[test]
    fn pulling_the_record_to_the_left_runs_it_on() {
        let mut harness = deck(0.5, vec![]);
        let panel = harness.get_by_label("waveform").rect();
        let from = panel.center();
        pull(&mut harness, from, from - vec2(panel.width() * 0.1, 0.0));
        let Some(Touched::Scrubbed(ms)) = harness.state().touched else {
            panic!("the pull did nothing: {:?}", harness.state().touched);
        };
        // A tenth of the ten seconds showing.
        assert!(ms.abs_diff(51_000) < 60, "it went to {ms}");
    }

    #[test]
    fn a_pull_that_ends_is_said_to_have_and_a_cue_that_is_let_go_of_is_not_one() {
        let release = |harness: &mut Harness<'_, Deck>, at: Pos2| {
            harness.state_mut().touched = None;
            harness.drop_at(at);
            harness.run();
            harness.state().touched
        };
        let mut harness = deck(0.5, vec![cue(3, 48_000, "drop")]);
        let panel = harness.get_by_label("waveform").rect();
        let (from, to) = (panel.center(), panel.center() - vec2(60.0, 0.0));
        pull(&mut harness, from, to);
        assert_eq!(release(&mut harness, to), Some(Touched::LetGo));

        let flag = pos2(panel.left() + panel.width() * 0.3 + 2.0, panel.top() + 8.0);
        pull(&mut harness, flag, flag + vec2(60.0, 0.0));
        let last = release(&mut harness, flag + vec2(60.0, 0.0));
        assert_ne!(last, Some(Touched::LetGo), "that was a cue, and not the playhead");
    }

    #[test]
    fn the_line_a_press_would_go_to_is_drawn_under_the_pointer_while_it_would_go_to_one() {
        // A beat every half second, and the view is ten seconds round the middle.
        let beats: Vec<u32> = (0..200).map(|beat| beat * 500).collect();
        for snapping in [Some(crate::snap::Step::Beat), None] {
            let bands = record();
            let mut harness = Harness::builder().with_size(vec2(600.0, 200.0)).build_ui(|ui| {
                let wave = Waveform { beat_ms: &beats, snapping, ..wave(&bands, &[], 0.5) };
                show(ui, &wave, 120.0, 1.0, "nothing");
            });
            let panel = harness.get_by_label("waveform").rect();
            // Seven points past the beat at 47.5 s, which is about 120 ms.
            let line = panel.left() + panel.width() * 0.25;
            harness.hover_at(pos2(line + 7.0, panel.center().y));
            harness.run();
            let amber = theme::amber().gamma_multiply(0.8);
            let drawn: Vec<f32> = harness
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::LineSegment { points, stroke } if stroke.color == amber => {
                        Some(points[0].x)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(drawn.len(), usize::from(snapping.is_some()), "{snapping:?}: {drawn:?}");
            assert!(drawn.iter().all(|x| (x - line).abs() < 1.5), "{drawn:?} and not {line}");
        }
    }

    #[test]
    fn a_hand_resting_on_a_running_record_does_not_hold_it_back() {
        let mut harness = deck(0.5, vec![]);
        let panel = harness.get_by_label("waveform").rect();
        pull(&mut harness, panel.center(), panel.center() - vec2(60.0, 0.0));
        harness.state_mut().touched = None;
        // The music has gone on under it, and nobody has moved.
        harness.state_mut().position = 0.6;
        harness.run();
        assert_eq!(harness.state().touched, None);
    }

    #[test]
    fn pinching_out_shows_less_of_the_record_and_a_short_one_never_all_of_it() {
        let mut harness = deck(0.5, vec![]);
        let panel = harness.get_by_label("waveform").rect();
        harness.hover_at(panel.center());
        harness.run();
        let before = harness.state().view.span;
        harness.event(egui::Event::Zoom(2.0));
        harness.step();
        let after = harness.state().view.span;
        assert!((after - before / 2.0).abs() < 0.001, "{before} became {after}");

        harness.event(egui::Event::Zoom(0.001));
        harness.step();
        let out = harness.state().view;
        assert!(!out.is_fit(), "all of it reads as nobody having zoomed: {out:?}");
        assert!(out.span > 0.85, "ninety of its hundred seconds: {out:?}");
    }

    #[test]
    fn a_hot_cue_is_taken_hold_of_by_its_flag_and_not_only_its_line() {
        let mut harness = deck(0.5, vec![cue(0, 1_000, ""), cue(3, 48_000, "drop")]);
        let panel = harness.get_by_label("waveform").rect();
        // Well along the flag, much further from the line than a line is
        // grabbed from.
        let line = panel.left() + panel.width() * 0.3;
        let from = pos2(line + 30.0, panel.top() + 8.0);
        pull(&mut harness, from, from + vec2(60.0, 0.0));
        assert!(
            matches!(harness.state().touched, Some(Touched::Moved { at: 1, .. })),
            "it did not take hold of the cue: {:?}",
            harness.state().touched
        );
    }

    #[test]
    fn two_flags_on_one_beat_stand_side_by_side() {
        let harness = Harness::new_ui(|ui| {
            let cues = [cue(1, 50_000, "drop"), cue(2, 50_000, "drop")];
            let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 120.0));
            let view = Waveform { zoom: view_at(0.5, 0.1), ..wave(&[], &cues, 0.5) };
            let flags = flags(ui, rect, &view);
            assert_eq!(flags.len(), 2);
            assert!(flags[1].rect.left() > flags[0].rect.right());
        });
        drop(harness);
    }

    #[test]
    fn no_band_is_hidden_behind_another() {
        let shown = layered([0.9, 0.9, 0.9]);
        assert!(shown[0].0 > shown[1].0 && shown[1].0 > shown[2].0, "{shown:?}");
        // And the tallest is drawn first whichever band it is, so a passage
        // with no bass in it does not lose its vocal.
        let shown = layered([0.1, 0.9, 0.2]);
        assert_eq!(shown[0].1, LAYERS[1]);
    }

    #[test]
    fn one_click_in_a_rip_does_not_set_the_scale_for_the_record() {
        let mut bands: Vec<u8> = vec![60; 3 * 20 * 1000];
        bands[0] = 127;
        assert!((ceiling(&bands) - 60.0 / 127.0).abs() < 0.001);
        // Silence has no loudest passage, and is not divided by.
        assert_eq!(ceiling(&[0; 300]), 1.0);
        assert_eq!(ceiling(&[]), 1.0);
    }

    #[test]
    fn a_break_is_shorter_than_a_drop_even_with_a_kick_still_in_it() {
        // One kick to every ten columns through the break, and every column
        // loud through the drop. By their peaks the two are the same.
        let mut bands = Vec::new();
        for at in 0..1_000 {
            let low = if at >= 500 || at % 10 == 0 { 127 } else { 10 };
            bands.extend([low, 0, 0]);
        }
        let levels = across_the_record(&bands, 20);
        assert_eq!(levels.len(), 20);
        assert!(levels[15][0] > 0.95 && levels[5][0] < 0.4, "{levels:?}");
    }

    #[test]
    fn a_record_shorter_than_the_line_still_fills_it() {
        assert_eq!(across_the_record(&[127, 0, 0], 40).len(), 40);
        assert!(across_the_record(&[1, 2], 40).is_empty());
    }

    #[test]
    fn a_section_name_is_tidied_and_somebody_elses_words_are_not() {
        assert_eq!(cue_title(&cue(1, 0, "drop")), "Drop");
        assert_eq!(cue_title(&cue(1, 0, " get down ")), "get down");
        let looped = CueMark { loop_end_ms: Some(9), ..cue(1, 0, "Drop loop") };
        assert_eq!(cue_title(&looped), "Drop", "the loop is drawn beside it");
        assert_eq!(cue_title(&cue(1, 0, "Drop loop")), "Drop loop", "and this one is not one");
    }

    #[test]
    fn the_lines_thin_out_as_the_view_widens_and_keep_the_bars() {
        assert_eq!(beats_apart(40.0), 1);
        assert_eq!(beats_apart(4.0), 4);
        assert_eq!(beats_apart(1.0), 16);
        assert!([40.0, 4.0, 1.0, 0.1, 0.01].map(beats_apart).is_sorted());
    }
}
