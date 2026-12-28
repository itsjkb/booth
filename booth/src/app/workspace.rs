// Modified by itsjkb on 27 December 2026. Changed from jwilkins/booth; see the git history.
//! Everything under the deck: the collection, the list and the line along the
//! bottom, and the two widgets the whole of the new layout is made of.
//!
//! Only where things are. The rows of the list, what a batch does and what the
//! drive's menus offer are the same code the classic layout calls, so that
//! there is one of each to be right about.

use egui::{pos2, vec2, Align, Align2, Layout, Rect, Response};

use super::guide::Step;
use super::*;
use crate::theme::icon;

/// What a button with no box of its own is drawn in.
#[derive(Copy, Clone)]
pub(super) struct Inks {
    rest: Color32,
    lit: Color32,
    /// While what it stands for is on.
    on: Color32,
    /// Behind it while the pointer is on it.
    under: Color32,
    /// Behind it while what it stands for is on.
    held: Color32,
}

impl Inks {
    /// On the deck, which is dark whatever the scheme is.
    pub(super) fn deck() -> Self {
        let lit = Color32::from_rgb(0xF4, 0xF4, 0xF3);
        Self {
            rest: Color32::from_white_alpha(178),
            lit,
            on: lit,
            under: Color32::from_white_alpha(20),
            held: Color32::from_white_alpha(34),
        }
    }

    /// The same for a switch, which is lit in a colour while it is on, as a
    /// button on a player is.
    pub(super) fn lamp(color: Color32) -> Self {
        Self { on: color, held: color.gamma_multiply(0.2), ..Self::deck() }
    }

    /// On the window, in the scheme's own.
    pub(super) fn window() -> Self {
        Self {
            rest: theme::soft(),
            lit: theme::text(),
            on: theme::text(),
            under: theme::hovered(),
            held: theme::chosen(),
        }
    }

    /// Filled with one colour, for something that has to be noticed.
    pub(super) fn on(fill: Color32) -> Self {
        let ink = theme::ink_on(fill);
        Self { rest: ink, lit: ink, on: ink, under: fill, held: fill }
    }
}

/// A button that is an icon, a word or both, and has no box until the pointer
/// is on it.
///
/// Boxes are for telling a button from the things around it. In a row where
/// everything is a button they tell nothing apart, and a dozen of them is what
/// made this window look like a form.
#[derive(Clone)]
pub(super) struct Quiet<'a> {
    icon: Option<&'a str>,
    label: Option<&'a str>,
    /// What it is called by anything that cannot see an icon.
    name: &'a str,
    on: bool,
    opens: bool,
    turned: bool,
    side: f32,
    tall: f32,
    size: f32,
    inks: Inks,
}

impl<'a> Quiet<'a> {
    fn new(icon: Option<&'a str>, label: Option<&'a str>, name: &'a str) -> Self {
        Self {
            icon,
            label,
            name,
            on: false,
            opens: false,
            turned: false,
            side: 10.0,
            tall: 30.0,
            size: theme::BODY,
            inks: Inks::deck(),
        }
    }

    /// An icon alone. The name is what it would have said.
    pub(super) fn icon(icon: &'a str, name: &'a str) -> Self {
        Self::new(Some(icon), None, name)
    }

    pub(super) fn text(label: &'a str) -> Self {
        Self::new(None, Some(label), label)
    }

    pub(super) fn with(icon: &'a str, label: &'a str) -> Self {
        Self::new(Some(icon), Some(label), label)
    }

    /// What it is called where what is on it is short for something.
    pub(super) fn named(self, name: &'a str) -> Self {
        Self { name, ..self }
    }

    pub(super) fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    pub(super) fn inks(self, inks: Inks) -> Self {
        Self { inks, ..self }
    }

    pub(super) fn tall(self, tall: f32) -> Self {
        Self { tall, ..self }
    }

    fn sized(self, size: f32) -> Self {
        Self { size, ..self }
    }

    /// Closer to what is on either side of it.
    pub(super) fn slim(self) -> Self {
        Self { side: 8.0, ..self }
    }

    /// Closer still, for the row with the least room there is.
    pub(super) fn tight(self) -> Self {
        Self { side: 6.0, ..self }
    }

    /// Marked as opening a menu.
    pub(super) fn opens(self) -> Self {
        Self { opens: true, ..self }
    }

    /// Its icon the other way round, for one drawn for the other side of the
    /// window.
    pub(super) fn turned(self) -> Self {
        Self { turned: true, ..self }
    }

    /// The parts it is drawn from, left to right, and how wide they come to.
    fn parts(&self, ui: &Ui, ink: Color32) -> (Vec<Arc<egui::Galley>>, f32) {
        let set = |text: &str, font| ui.painter().layout_no_wrap(text.to_owned(), font, ink);
        let mut parts = Vec::new();
        if let Some(icon) = self.icon {
            // An icon by itself is all there is to hit, so it is a little larger.
            let size = if self.label.is_some() { 16.0 } else { 18.0 };
            parts.push(set(icon, theme::icons(size)));
        }
        if let Some(label) = self.label {
            parts.push(set(label, theme::medium(self.size)));
        }
        if self.opens {
            parts.push(set(icon::CARET_DOWN, theme::icons(12.0)));
        }
        let gaps = GAP * parts.len().saturating_sub(1) as f32;
        let wide = parts.iter().map(|part| part.size().x).sum::<f32>() + gaps;
        (parts, wide)
    }

    /// How wide it will be, for a row deciding what it has room for.
    pub(super) fn width(&self, ui: &Ui) -> f32 {
        match self.label {
            // Every icon the same, so that a row of them is evenly spaced.
            None if !self.opens => 32.0_f32.max(self.side * 2.0 + 14.0),
            _ => self.parts(ui, self.inks.rest).1 + self.side * 2.0,
        }
    }

    /// The button, with a menu under it.
    pub(super) fn menu(self, ui: &mut Ui, items: impl FnOnce(&mut Ui)) -> Response {
        #[cfg(feature = "screenshot")]
        let name = self.name;
        let response = ui.add(self);
        let menu = egui::Popup::menu(&response);
        // The layout check photographs the window before anything can be
        // pressed, so it says which one to find open.
        #[cfg(feature = "screenshot")]
        let menu = match std::env::var("BOOTH_OPEN_MENU").is_ok_and(|open| open == name) {
            true => menu.open(true),
            false => menu,
        };
        menu.show(items);
        response
    }
}

/// Between an icon and the word it goes with.
const GAP: f32 = 7.0;

/// The panels at either side of the list, by the names egui keeps them under.
/// Not the classic ones' names, or changing the layout would open each at the
/// width it was in the other.
const SIDEBAR: &str = "sidebar";
const DETAILS: &str = "details";

impl egui::Widget for Quiet<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let wide = self.width(ui);
        let (place, response) = ui.allocate_exact_size(vec2(wide, self.tall), egui::Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, self.name)
        });
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let (ink, under) = match (self.on || open, response.hovered()) {
            (true, _) => (self.inks.on, Some(self.inks.held)),
            (false, true) => (self.inks.lit, Some(self.inks.under)),
            (false, false) => (self.inks.rest, None),
        };
        if let Some(under) = under {
            ui.painter().rect_filled(place, 7.0, under);
        }
        let (parts, total) = self.parts(ui, ink);
        let mut x = place.center().x - total / 2.0;
        for (at, part) in parts.into_iter().enumerate() {
            let size = part.size();
            let corner = pos2(x, place.center().y - size.y / 2.0);
            match self.turned && at == 0 {
                true => {
                    // Turned about the corner it is placed by, so it is placed
                    // by the opposite one.
                    let mut shape = egui::epaint::TextShape::new(corner + size, part, ink);
                    shape.angle = std::f32::consts::PI;
                    ui.painter().add(shape);
                }
                false => {
                    ui.painter().galley(corner, part, ink);
                }
            }
            x += size.x + GAP;
        }
        response
    }
}

/// One line of the sidebar: a view, a playlist, a folder.
pub(super) struct NavRow<'a> {
    pub(super) icon: &'a str,
    pub(super) label: &'a str,
    /// How many are in it, or what is known so far.
    pub(super) count: Option<String>,
    /// The colour of the count where it is asking for something.
    pub(super) asks: Option<Color32>,
    pub(super) on: bool,
    /// Inside a folder, so further in and without an icon of its own.
    pub(super) inside: bool,
    /// A folder, and whether it is open.
    pub(super) open: Option<bool>,
}

impl<'a> NavRow<'a> {
    pub(super) fn new(icon: &'a str, label: &'a str) -> Self {
        Self { icon, label, count: None, asks: None, on: false, inside: false, open: None }
    }

    pub(super) fn show(self, ui: &mut Ui) -> Response {
        let tall = if self.inside { 25.0 } else { 27.0 };
        let (place, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), tall), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, self.on, self.label)
        });
        // Said as well as drawn: the picture of an open folder says nothing to
        // somebody who is having the window read to them.
        if let Some(open) = self.open {
            ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
        }
        let under = match (self.on, response.hovered()) {
            (true, _) => Some(theme::chosen()),
            (false, true) => Some(theme::hovered()),
            (false, false) => None,
        };
        if let Some(under) = under {
            ui.painter().rect_filled(place, 6.0, under);
        }

        let left = place.left() + 34.0;
        let mut right = place.right() - 8.0;
        if let Some(count) = self.count {
            let (font, ink) = match self.asks {
                Some(ink) => (theme::medium(12.5), ink),
                None if self.on => (theme::sans(12.5), theme::soft()),
                None => (theme::sans(12.5), theme::dim()),
            };
            let long =
                |text: &str, font| ui.painter().layout_no_wrap(text.to_owned(), font, ink).size().x;
            let wide = long(&count, font.clone());
            // A number is short, and worth cutting a playlist's name for. Said
            // in words it is not: "Dup\u{2026} not scanned" is neither.
            let words = !count.starts_with(|first: char| first.is_ascii_digit());
            let name = if words { long(self.label, theme::sans(theme::BODY)) } else { 0.0 };
            if left + name + 8.0 + wide <= right {
                let at = Rect::from_min_max(
                    pos2(right - wide, place.top()),
                    pos2(right, place.bottom()),
                );
                // A label of its own and not only ink, because a count is a
                // thing to be told: "Low quality" on its own says nothing about
                // whether to press it.
                let said = egui::Label::new(RichText::new(count).font(font).color(ink));
                ui.put(at, said.selectable(false).extend());
                right -= wide + 8.0;
            }
        }

        if !self.inside {
            ui.painter().text(
                pos2(place.left() + 8.0, place.center().y),
                Align2::LEFT_CENTER,
                self.icon,
                theme::icons(16.0),
                if self.on { theme::soft() } else { theme::dim() },
            );
        }
        let ink = if self.inside && !self.on { theme::soft() } else { theme::text() };
        let mut job = egui::text::LayoutJob::simple_singleline(
            self.label.to_owned(),
            theme::sans(theme::BODY),
            ink,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(0.0));
        let label = ui.painter().layout_job(job);
        ui.painter().galley(pos2(left, place.center().y - label.size().y / 2.0), label, ink);
        response
    }
}

/// A heading in the sidebar.
pub(super) fn nav_heading(ui: &mut Ui, text: &str, buttons: impl FnOnce(&mut Ui)) {
    let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), egui::Sense::hover());
    let mut line = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(place.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let heading = RichText::new(theme::label_text(text))
        .font(theme::medium(theme::LABEL))
        .color(theme::dim());
    line.add(egui::Label::new(heading).selectable(false));
    line.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        buttons(ui);
    });
}

/// How many, with the thousands apart.
pub(super) fn counted(n: usize) -> String {
    let digits = n.to_string();
    let mut said = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            said.push(',');
        }
        said.push(digit);
    }
    said
}

/// How long a list plays for, to the nearest thing worth knowing.
///
/// Nobody plans a set by the second. Under two hours the minutes are what is
/// left to fill; past that, the hours are.
fn lasting(secs: f64) -> String {
    let minutes = (secs / 60.0).round() as usize;
    match minutes {
        0 => "under a minute".to_string(),
        1..=119 => plural(minutes, "minute"),
        _ => {
            let hours = (secs / 3600.0).round() as usize;
            format!("{} hours", counted(hours))
        }
    }
}

impl App {
    /// The window under the deck.
    pub(super) fn workspace(&mut self, ctx: &egui::Context, lap: &mut crate::telemetry::Lap) {
        use crate::telemetry::Part;
        egui::TopBottomPanel::bottom("status")
            .exact_height(34.0)
            .frame(egui::Frame::NONE.fill(theme::booth()).inner_margin(egui::Margin {
                left: 20,
                right: 12,
                top: 0,
                bottom: 0,
            }))
            .show(ctx, |ui| self.status_line(ui));
        lap.mark(Part::Dock);

        if !self.is_out(Pane::Collection) {
            let as_the_sleeve = deck::Places::new(ctx.content_rect().height()).sidebar();
            let width = self.config.panels.sidebar.unwrap_or(as_the_sleeve);
            if let Some(width) = self.sided(ctx, SIDEBAR, width, 170.0..=360.0, Self::sidebar) {
                self.config.panels.sidebar = Some(width);
            }
        }
        lap.mark(Part::Collection);

        if self.config.show_inspector && !self.is_out(Pane::Inspector) {
            // Never more than two fifths of what there is: opened in a small
            // window, it is the list beside it that has to stay usable.
            let most = (ctx.content_rect().width() * 0.4).clamp(220.0, 480.0);
            let width = self.config.panels.details.min(most);
            if let Some(width) = self.sided(ctx, DETAILS, width, 220.0..=most, Self::inspector) {
                self.config.panels.details = width;
            }
        }
        lap.mark(Part::Inspector);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::booth()))
            .show(ctx, |ui| self.library(ui));
        lap.mark(Part::Centre);
    }

    /// A panel at one side, as wide as it was left. Returns its width while it
    /// is being dragged.
    ///
    /// Held to that width except by the drag itself. egui keeps the width it
    /// last drew a panel at and asks for a default only when it has none, so
    /// a sidebar that follows the sleeve would follow it once: the window
    /// could then be made twice as tall and the two would never meet again.
    fn sided(
        &mut self,
        ctx: &egui::Context,
        name: &'static str,
        width: f32,
        most: std::ops::RangeInclusive<f32>,
        draw: fn(&mut Self, &mut Ui),
    ) -> Option<f32> {
        let handle = ctx.read_response(egui::Id::new(name).with("__resize"));
        let dragged =
            handle.is_some_and(|handle| handle.dragged() || handle.is_pointer_button_down_on());
        let margin = |left, right| egui::Margin { left, right, top: 12, bottom: 0 };
        let (panel, fill, margin) = match name {
            DETAILS => (egui::SidePanel::right(name), theme::panel(), margin(18, 18)),
            _ => (egui::SidePanel::left(name), theme::booth(), margin(12, 10)),
        };
        let drawn = panel
            .frame(egui::Frame::NONE.fill(fill).inner_margin(margin))
            .resizable(true)
            .default_width(width)
            .width_range(if dragged { most } else { width..=width })
            .show(ctx, |ui| pinned(ui, |ui| draw(self, ui)));
        let now = drawn.response.rect.width();
        let moved = dragged && crate::config::Panels::differs(width, now);
        self.layout_moved |= moved;
        moved.then_some(now)
    }

    /// The middle: the list, or the questions waiting to be answered.
    fn library(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let margin = |bottom| egui::Margin { left: 20, right: 14, top: 0, bottom };
        if self.reviewing {
            egui::Frame::NONE
                .inner_margin(egui::Margin { left: 20, right: 20, top: 14, bottom: 0 })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::Style::default().spacing.item_spacing;
                    self.review_pane(ui);
                });
            return;
        }
        egui::Frame::NONE.inner_margin(margin(0)).show(ui, |ui| self.list_header(ui));
        egui::Frame::NONE.inner_margin(margin(0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            self.search_tokens(ui);
            self.undo_line(ui);
            self.brought_line(ui);
            self.returned_line(ui);
            self.quality_line(ui);
        });
        match self.is_out(Pane::Browser) {
            true => self.list_elsewhere(ui),
            false => self.track_table(ui, false, [12.0, 20.0]),
        }
    }

    fn list_elsewhere(&mut self, ui: &mut Ui) {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("The list is in a window of its own.").color(theme::dim()));
            ui.add_space(8.0);
            if ui
                .button("Put it back")
                .on_hover_text("Return this to where it sits in the main window")
                .clicked()
            {
                self.set_out(Pane::Browser, false);
            }
        });
    }

    /// What the list is of.
    fn list_name(&self) -> String {
        match self.view {
            View::Playlist => self.playlist.clone(),
            View::All => "All tracks".to_string(),
            View::Unprepared => "Not analysed".to_string(),
            View::Attention => "Needs attention".to_string(),
            View::Missing => "Missing".to_string(),
            View::LowQuality => "Low quality".to_string(),
        }
    }

    /// The name of the list, how much there is of it, the search, and what can
    /// be done to all of it at once.
    fn list_header(&mut self, ui: &mut Ui) {
        /// The search at its widest, and at the least it is worth having.
        const SEARCH: std::ops::RangeInclusive<f32> = 170.0..=330.0;
        /// What the name of the list is never squeezed under.
        const NAME: f32 = 130.0;

        let (row, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 62.0), egui::Sense::hover());
        let chosen = self.marked.len() > 1;
        let shown = self.rows.iter().filter(|row| !row.indented()).count();
        let about = match (chosen, shown) {
            (true, _) => format!("{} selected", counted(self.acting_on(|_| true).len())),
            (false, 0) => String::new(),
            (false, _) => {
                format!("{}, {}", plural_counted(shown, "track"), lasting(self.listed_secs))
            }
        };

        // Words where there is room for all of them and icons where there is
        // not. Not one at a time: a row that is half words and half icons says
        // the icons are something else.
        let inks = Inks::window();
        let buttons = |words: bool| {
            let make = |icon, label| match words {
                true => Quiet::with(icon, label).inks(inks),
                false => Quiet::icon(icon, label).inks(inks),
            };
            [
                make(icon::PLUS, "Add music"),
                make(icon::MAGIC_WAND, "Prepare").opens(),
                make(icon::PLAYLIST, "Add to playlist").opens(),
            ]
        };
        let wide = |set: &[Quiet<'_>; 3], ui: &Ui| -> f32 {
            set.iter().map(|button| button.width(ui) + 4.0).sum::<f32>()
        };
        let mut set = buttons(true);
        if wide(&set, ui) + SEARCH.end() + NAME * 1.4 > row.width() {
            set = buttons(false);
        }
        let left = row.width() - wide(&set, ui) - 12.0;
        let search = (left - NAME - 90.0).clamp(*SEARCH.start(), *SEARCH.end());

        let mut line = ui.new_child(
            egui::UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)),
        );
        line.spacing_mut().item_spacing.x = 4.0;
        let line = &mut line;
        let [add, prepare, playlist] = set;
        let showing = self.acting_on(|_| true).len();
        line.add_enabled_ui(showing > 0, |ui| {
            playlist
                .menu(ui, |ui| self.add_to_playlist_items(ui))
                .on_hover_text(format!(
                    "Put {} at the end of a playlist.",
                    if chosen { "the selected tracks" } else { "everything showing" }
                ))
                .on_disabled_hover_text("Nothing is showing.");
        });
        prepare
            .menu(line, |ui| {
                // Told how wide it is, because each line puts its count at the
                // far end of whatever there is.
                ui.set_width(270.0);
                self.batch_actions(ui, true);
            })
            .on_hover_text("Analyse, identify, cue and check what is showing");
        let idle = !self.running();
        line.add_enabled_ui(idle, |ui| {
            add.menu(ui, |ui| self.add_music_items(ui))
                .on_hover_text(ADD_MUSIC)
                .on_disabled_hover_text("Something else is running.");
        });
        line.add_space(8.0);
        self.search_box(line, search);
        line.add_space(16.0);

        let room = line.available_rect_before_wrap();
        self.name_the_list(line, room, &about, chosen);
    }

    /// The name, and beside it how many there are where that fits.
    fn name_the_list(&self, ui: &mut Ui, room: Rect, about: &str, chosen: bool) {
        let name = self.list_name();
        let font = theme::title(25.0);
        let set = |text: String, font, ink, wide: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text, font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(wide.max(0.0));
            ui.painter().layout_job(job)
        };
        let ink = if chosen { theme::amber() } else { theme::dim() };
        let about = set(about.to_string(), theme::sans(theme::BODY), ink, f32::INFINITY);
        let full = set(name.clone(), font.clone(), theme::text(), f32::INFINITY);
        // The count gives way before the name does, except where it says what
        // the buttons beside it are about to act on.
        let both = full.size().x + 12.0 + about.size().x <= room.width();
        let counted = both || (chosen && about.size().x < room.width() * 0.6);
        let left = if counted { room.width() - about.size().x - 12.0 } else { room.width() };
        let title = set(name.clone(), font, theme::text(), left);
        let middle = room.center().y;
        let at =
            Rect::from_min_size(pos2(room.left(), middle - title.size().y / 2.0), title.size());
        let end = at.right();
        let cut = title.elided;
        ui.painter().galley(at.min, title, theme::text());
        let heading = ui.interact(at, ui.id().with("list name"), egui::Sense::hover());
        heading
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, name.clone()));
        if cut {
            heading.on_hover_text(&name);
        }
        if counted {
            // On the name's own line rather than level with the middle of it:
            // beside a word twice its size, level looks like floating.
            let down = middle - about.size().y / 2.0 + 1.5;
            ui.painter().galley(pos2(end + 12.0, down), about, ink);
        }
    }

    /// The search, in a box with room for what it is for.
    fn search_box(&mut self, ui: &mut Ui, wide: f32) {
        let (place, box_) = ui.allocate_exact_size(vec2(wide, 32.0), egui::Sense::click());
        if box_.clicked() {
            self.focus_bar = true;
        }
        ui.painter().rect_filled(place, 7.0, theme::booth_2());
        ui.painter().text(
            pos2(place.left() + 10.0, place.center().y),
            Align2::LEFT_CENTER,
            icon::MAGNIFYING_GLASS,
            theme::icons(16.0),
            theme::dim(),
        );
        let inner = Rect::from_min_max(
            pos2(place.left() + 34.0, place.top()),
            pos2(place.right() - 6.0, place.bottom()),
        );
        let mut line = ui.new_child(
            egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)),
        );
        line.spacing_mut().item_spacing.x = 4.0;
        match self.text.is_empty() {
            true => {
                let keys = RichText::new("\u{2318}K").size(theme::SMALL).color(theme::dim());
                line.add_space(4.0);
                line.add(egui::Label::new(keys).selectable(false));
            }
            false => {
                let clear =
                    Quiet::icon(icon::X, "Clear the search").inks(Inks::window()).tall(22.0).slim();
                if line.add(clear).on_hover_text("Show everything again").clicked() {
                    self.text.clear();
                    self.rebuild();
                }
            }
        }
        let room = line.available_width();
        self.search_field(&mut line, room);
    }

    /// The line along the bottom: the drive on the left, and on the right what
    /// is happening, or what would be worth doing next.
    fn status_line(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.horizontal_centered(|ui| {
            // Laid out from both ends, and what has room to give is in the
            // middle, where the drive's own words are cut short.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(small(Quiet::icon(icon::TERMINAL_WINDOW, "Log")))
                    .on_hover_text("Open the log in its own window")
                    .clicked()
                {
                    self.log.set_open(true);
                }
                self.what_is_happening(ui);
                ui.add_space(12.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if !self.is_out(Pane::Drives) {
                        self.drive_line(ui);
                    }
                });
            });
        });
    }

    /// Right to left: what is running, else what has just happened, else what
    /// is worth doing next.
    fn what_is_happening(&mut self, ui: &mut Ui) {
        self.download_button(ui);
        if self.working_line().is_some() || self.watcher.indexing_energy() {
            self.work_status(ui);
            return;
        }
        if self.finished_line(ui) || self.said_lately(ui) {
            return;
        }
        let Some(step) = self.guide_steps().into_iter().next() else { return };
        if let Some(label) = step.button() {
            let button =
                small(Quiet::text(label)).inks(Inks { rest: theme::text(), ..Inks::window() });
            if ui.add(button).on_hover_text(step.sentence()).clicked() {
                self.take_step(&step);
            }
        }
        let next = match &step {
            Step::Analyse { busy: true, .. } => step.sentence(),
            _ => format!("Next: {}", step.short()),
        };
        ui.add(egui::Label::new(quiet_text(next)).truncate());
    }

    /// The last thing Booth said, for as long as it takes to read.
    ///
    /// The classic layout keeps the end of the log on screen, because "did
    /// that work" is asked after every press. Here it is said and then goes:
    /// a line that is always there is one nobody looks at when it changes.
    fn said_lately(&mut self, ui: &mut Ui) -> bool {
        use crate::log::Level;
        // What was said to somebody, and anything that went wrong whether or
        // not it was: a file that could not be written is only in the log.
        let said = self.said.as_ref().map(|(level, text, at)| (*level, text.clone(), at.elapsed()));
        let wrong =
            crate::log::latest(Level::Warn).map(|(entry, ago)| (entry.level, entry.text, ago));
        let latest = [said, wrong].into_iter().flatten().min_by_key(|(_, _, ago)| *ago);
        let Some((level, text, ago)) = latest else { return false };
        // Something wrong is read twice.
        let stays = std::time::Duration::from_secs(if level > Level::Info { 20 } else { 8 });
        let Some(left) = stays.checked_sub(ago).filter(|left| !left.is_zero()) else {
            return false;
        };
        ui.ctx().request_repaint_after(left);
        let color = if level > Level::Info { log_color(level) } else { theme::soft() };
        let line = egui::Label::new(RichText::new(&text).size(12.5).color(color));
        let line = ui.add(line.truncate().sense(egui::Sense::click()));
        if line.on_hover_text(format!("{text}\nClick for the log.")).clicked() {
            self.log.set_open(true);
        }
        true
    }

    /// The drive: which one, what goes on it, and the way to write it.
    fn drive_line(&mut self, ui: &mut Ui) {
        let mark = |ui: &mut Ui| {
            ui.label(RichText::new(icon::USB).font(theme::icons(16.0)).color(theme::dim()))
        };
        let words = |label: &'static str| {
            small(Quiet::text(label)).inks(Inks { rest: theme::text(), ..Inks::window() })
        };
        let Some(drive) = self.library.drives.get(self.drive).cloned() else {
            mark(ui);
            ui.label(quiet_text("No drive set up"));
            words("Add a drive").menu(ui, |ui| self.add_drive_items(ui)).on_hover_text(ADD_DRIVE);
            return;
        };

        let here = plugged_in(&drive);
        let carries = drive.playlist_names();
        mark(ui);
        let what = match carries.len() {
            0 => "no playlists".to_string(),
            1 => carries[0].clone(),
            n => format!("{n} playlists"),
        };
        let state = match here {
            true => format!("{what}, {}", plural_counted(drive.written.len(), "track")),
            false => "not plugged in".to_string(),
        };
        let name = RichText::new(&drive.label).size(12.5).color(theme::text());
        ui.label(name).on_hover_text(match here {
            true => drive.path.display().to_string(),
            false => format!("{} is not there", drive.path.display()),
        });
        let color = if here { theme::dim() } else { theme::amber() };
        ui.add(egui::Label::new(RichText::new(state).size(12.5).color(color)).truncate());
        ui.spacing_mut().item_spacing.x = 2.0;
        words("Playlists")
            .opens()
            .menu(ui, |ui| self.drive_playlist_items(ui, &carries))
            .on_hover_text(DRIVE_PLAYLISTS);
        words("Drives")
            .opens()
            .menu(ui, |ui| self.switch_drive_items(ui, &drive))
            .on_hover_text(SWITCH_DRIVE);
        // Amber once there is something to write, which is the only time it
        // is asking to be pressed.
        let waiting = !self.plan.is_empty();
        let sync = match waiting {
            true => words("Sync").on(true).inks(Inks::on(theme::amber())),
            false => words("Sync"),
        };
        ui.add_space(4.0);
        if ui
            .add_enabled(!self.running(), sync.clone())
            .on_hover_text(match waiting {
                true => "What would go on, and whether it can",
                false => "Look at what this drive is holding, or write it again",
            })
            .clicked()
        {
            self.examine_drive();
            self.sheet = true;
        }
        ui.add_space(4.0);
        ui.label(quiet_text(self.plan.delta()));
    }
}

/// A quiet button for the line along the bottom, which is a smaller line.
fn small(button: Quiet<'_>) -> Quiet<'_> {
    button.tall(24.0).slim().sized(12.5).inks(Inks::window())
}

fn quiet_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.5).color(theme::soft())
}

fn plural_counted(n: usize, what: &str) -> String {
    format!("{} {what}{}", counted(n), if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui::{Pos2, Vec2};
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    /// A window over a scratch collection of this many tracks, with the first
    /// of them on the deck.
    fn window(name: &str, tracks: u32) -> App {
        let dir = std::env::temp_dir().join(format!("booth-work-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut library = Library::new();
        for n in 0..tracks {
            let id = library.add(Path::new(&format!("/music/{n}.flac")));
            let track = library.get_mut(id).unwrap();
            track.title = format!("Record {n} (Extended Mix)");
            track.artist = "Somebody".into();
            track.duration_secs = 300.0;
        }
        let mut app = App::assemble(
            library,
            dir.join("library.json"),
            Config::default(),
            dir.join("config.json"),
            String::new(),
        );
        app.selected = app.library.tracks.first().map(|track| track.id);
        app
    }

    /// The whole of it, in its own typefaces, which are not as wide as the ones
    /// the panels are tested in.
    fn whole(app: App, size: Vec2) -> Harness<'static, App> {
        let mut harness = Harness::builder()
            .with_size(size)
            .build_state(|ctx, app: &mut App| app.frame(ctx), app);
        theme::install(&harness.ctx);
        harness.run_steps(5);
        harness
    }

    fn button(harness: &Harness<'_, App>, name: &str) -> Rect {
        harness.get_by_role_and_label(Role::Button, name).rect()
    }

    fn press(harness: &mut Harness<'_, App>, name: &str) {
        harness.get_by_role_and_label(Role::Button, name).click();
        harness.run_steps(4);
    }

    #[test]
    fn every_button_is_in_the_window_and_on_nothing_else_at_every_size_it_can_be() {
        const BUTTONS: [&str; 10] = [
            "Play",
            "Record set",
            "More",
            "Windows",
            "Track details",
            "Settings",
            "Add music",
            "Prepare",
            "Add to playlist",
            "Log",
        ];
        for size in [[900.0, 560.0], [1240.0, 780.0], [1440.0, 900.0], [2400.0, 1300.0]] {
            for (slim, details) in [(false, false), (true, false), (false, true)] {
                let mut app = window("sizes", 40);
                app.config.slim_deck = slim;
                app.config.show_inspector = details;
                let harness = whole(app, size.into());
                let screen = Rect::from_min_size(Pos2::ZERO, size.into());
                let places = BUTTONS.map(|name| (name, button(&harness, name)));
                for (at, (name, place)) in places.iter().enumerate() {
                    let of = format!("{name}, slim {slim}, details {details}, in {size:?}");
                    assert!(screen.contains_rect(*place), "{of} is at {place:?}");
                    for (other, under) in &places[at + 1..] {
                        assert!(!place.shrink(0.5).intersects(*under), "{of} is over {other}");
                    }
                }
            }
        }
    }

    #[test]
    fn snap_and_quantize_are_beside_the_play_button_wherever_the_deck_is_open() {
        for (size, lines, word) in [
            ([900.0, 560.0], false, false),
            ([1240.0, 780.0], true, false),
            ([1440.0, 900.0], true, false),
            ([2400.0, 1300.0], true, true),
        ] {
            let mut harness = whole(window("switches", 3), size.into());
            let [play, snap, quantize] =
                ["Play", "Snap", "Quantize"].map(|name| button(&harness, name));
            let whole_track = harness.get_by_label("whole track").rect();
            assert!(play.right() < snap.left() && snap.right() <= quantize.left(), "in {size:?}");
            assert!(quantize.right() < whole_track.left(), "in {size:?}");
            for beside in [snap, quantize] {
                assert!(beside.bottom() <= play.bottom() + 3.0, "in {size:?}");
            }
            // One letter, which is narrower than Snap, until the word fits.
            assert_eq!(quantize.width() > snap.width(), word, "in {size:?}");
            // How far apart the lines are is in the menu on the waveform where
            // there is not room for it.
            let step = harness.query_by_role_and_label(Role::Button, "Beat").map(|b| b.rect());
            assert_eq!(step.is_some(), lines, "in {size:?}");
            assert!(step.is_none_or(|step| step.right() < whole_track.left()), "in {size:?}");

            press(&mut harness, "Snap");
            press(&mut harness, "Quantize");
            let config = Config::load(&harness.state().config_path);
            assert_eq!((config.snap, config.quantize), (false, false), "in {size:?}");
        }
    }

    #[test]
    fn how_far_apart_the_lines_are_is_chosen_from_the_button_that_says_it() {
        let mut harness = whole(window("step", 3), vec2(1440.0, 900.0));
        press(&mut harness, "Beat");
        harness.get_by_label("1/4 beat").click();
        harness.run_steps(4);
        assert_eq!(harness.state().config.grid_step, crate::snap::Step::Quarter);
        button(&harness, "1/4");
    }

    #[test]
    fn the_list_has_room_for_rows_with_everything_open_in_the_smallest_window() {
        let mut app = window("smallest", 40);
        app.config.show_inspector = true;
        let harness = whole(app, vec2(900.0, 560.0));
        let rows = (0..40)
            .filter(|n| {
                harness
                    .query_by_role_and_label(
                        Role::Button,
                        &format!("Somebody — Record {n} (Extended Mix)"),
                    )
                    .is_some()
            })
            .count();
        assert!(rows >= 3, "only {rows} rows of the list are showing");
    }

    #[test]
    fn a_sheet_fits_the_smallest_window_and_is_no_wider_later_than_when_it_opened() {
        // What happened: a box left ninety points for the button after it, and
        // in a new typeface the button wanted ninety-four. A sheet is as wide
        // as what is in it, so it took the four, and left the box four more to
        // fill, and set off across the screen.
        type Opens = fn(&mut App);
        let sheets: [(&str, Opens); 12] = [
            ("settings", |app| app.settings = true),
            ("my-settings", |app| app.my_settings = true),
            ("performance", |app| app.performance = true),
            ("adopt", |app| app.asking = app.library.tracks.iter().map(|t| t.id).collect()),
            ("stems", |app| {
                let tracks = app.library.tracks.iter().map(|track| track.id).collect();
                app.stems_ahead = Some(StemsAhead { tracks, for_cues: true });
            }),
            ("duplicates", |app| app.duplicates = Some(Dupes::default())),
            ("verify", |app| app.checked = Some(Checked::default())),
            ("changes", |app| app.details = true),
            ("audit", |app| {
                let found = vec!["  everything on it loads".to_string()];
                app.audited = Some(("STICK".into(), found, false));
            }),
            ("missing", App::open_missing),
            ("find-missing", App::open_find),
            ("versions", |app| app.open_versions(app.library.tracks[0].id)),
        ];
        for (name, open) in sheets {
            let mut app = window("sheet", 12);
            open(&mut app);
            let mut harness = whole(app, vec2(1440.0, 900.0));
            let wide = |harness: &Harness<'_, App>| {
                let id = egui::Id::new(("sheet", name));
                harness.ctx.memory(|memory| memory.area_rect(id)).expect(name).width()
            };
            let opened = wide(&harness);
            harness.run_steps(10);
            let later = wide(&harness);
            assert!((later - opened).abs() < 0.5, "{name} went from {opened} to {later}");
            assert!(later <= 900.0, "{name} is {later} wide, and a window can be 900");
        }
    }

    #[test]
    fn a_window_with_nothing_in_it_draws_in_both_layouts() {
        for classic in [false, true] {
            let mut app = window("empty", 0);
            app.config.classic_layout = classic;
            let harness = whole(app, vec2(1240.0, 780.0));
            assert!(harness.query_by_label("Play").is_none(), "there is nothing to play");
            assert!(harness.query_by_label("Record set").is_some());
        }
    }

    #[test]
    fn the_classic_layout_is_a_press_away_and_so_is_the_way_back() {
        let mut harness = whole(window("classic", 3), vec2(1240.0, 780.0));
        press(&mut harness, "Windows");
        harness.get_by_label("Classic layout").click();
        harness.run_steps(4);
        assert!(harness.state().config.classic_layout);
        let kept = Config::load(&harness.state().config_path);
        assert!(kept.classic_layout, "it was not written down");
        // The batch buttons are its own.
        assert!(harness.query_by_label_contains("Analyse (").is_some());

        harness.get_by_label_contains("Windows").click();
        harness.run_steps(4);
        harness.get_by_label("Classic layout").click();
        harness.run_steps(4);
        assert!(!harness.state().config.classic_layout);
        button(&harness, "Prepare");
    }

    #[test]
    fn hot_cues_are_placed_from_the_prepare_menu_once_a_ruleset_is_chosen_and_undone_over_the_list()
    {
        let mut app = window("place", 2);
        for track in &mut app.library.tracks {
            (track.has_grid, track.bpm, track.downbeat_ms) = (true, 120.0, Some(0));
            let phrase = |from: u32, to: u32, kind: &str| crate::library::Phrase {
                start_ms: from * 2_000,
                end_ms: to * 2_000,
                kind: kind.into(),
            };
            track.phrases = vec![
                phrase(0, 64, "intro"),
                phrase(64, 96, "drop"),
                phrase(96, 112, "break"),
                phrase(112, 149, "drop"),
            ];
        }
        let mut harness = whole(app, vec2(900.0, 560.0));
        press(&mut harness, "Prepare");
        assert!(harness.query_by_label_contains("Place hot cues").is_none(), "by which rules?");
        harness.key_press(egui::Key::Escape);
        harness.run_steps(4);

        harness.state_mut().config.cue_rules.chosen = "Bars, drops and breaks".into();
        press(&mut harness, "Prepare");
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 560.0));
        for line in ["Place hot cues", "Quantize cues to the bar", "Check files"] {
            let at = harness.get_by_label_contains(line).rect();
            assert!(screen.contains_rect(at), "{line} is at {at:?}");
        }
        harness.get_by_label_contains("Place hot cues").click();
        harness.run_steps(4);
        for track in &harness.state().library.tracks {
            let bars: Vec<(String, u32)> =
                track.cues.iter().map(|cue| (cue.name(), cue.time_ms / 2_000 + 1)).collect();
            let want = [("A", 1), ("B", 33), ("C", 65), ("D", 97), ("E", 113)];
            assert_eq!(bars, want.map(|(name, bar)| (name.to_string(), bar)));
        }
        let said = harness.query_all_by_label_contains("Placed hot cues on 2 tracks").count();
        assert!(said > 0, "nothing said what was done");
        press(&mut harness, "Undo");
        assert!(harness.state().library.tracks.iter().all(|track| track.cues.is_empty()));
    }

    #[test]
    fn what_is_not_known_about_a_file_is_left_out_and_not_said_to_be_nought() {
        for classic in [false, true] {
            let mut app = window("file", 1);
            app.config.show_inspector = true;
            app.config.classic_layout = classic;
            let mut harness = whole(app, vec2(1440.0, 900.0));
            harness.get_by_label("FLAC");
            assert!(harness.query_by_label("File size").is_none());
            assert!(harness.query_by_label("Bitrate").is_none());
            assert!(harness.query_by_label("Loudness").is_none());
            let track = &mut harness.state_mut().library.tracks[0];
            (track.sample_rate, track.bytes) = (44_100, 40 * 1024 * 1024);
            harness.run_steps(2);
            harness.get_by_label("FLAC · 44.1 kHz");
            harness.get_by_label("40.0 MB");
        }
    }

    #[test]
    fn the_details_open_beside_the_list_and_stay_open() {
        let mut harness = whole(window("details", 3), vec2(1440.0, 900.0));
        assert!(harness.query_by_role_and_label(Role::TextInput, "Title").is_none());
        press(&mut harness, "Track details");
        assert!(harness.query_by_role_and_label(Role::TextInput, "Title").is_none());
        press(&mut harness, "Edit details");
        let title = harness.get_by_role_and_label(Role::TextInput, "Title");
        assert_eq!(title.value().as_deref(), Some("Record 0 (Extended Mix)"));
        assert!(Config::load(&harness.state().config_path).show_inspector);
    }

    #[test]
    fn inspector_tabs_fit_and_keep_the_actions_in_place_even_on_a_small_screen() {
        let mut app = window("tabs", 2);
        app.config.show_inspector = true;
        app.config.panels.details = 220.0;
        app.library.tracks[0].title = "Very long title ".repeat(20);
        let mut harness = whole(app, vec2(900.0, 560.0));
        let edit = button(&harness, "Edit details");
        let more = button(&harness, "Track actions");
        assert!(edit.right() < more.left() && more.right() <= 900.0);
        for tab in ["Details", "Cues", "Stems", "Lyrics"] {
            let rect = button(&harness, tab);
            assert!(rect.left() >= 680.0 && rect.right() <= 900.0, "{tab} at {rect:?}");
        }
        press(&mut harness, "Cues");
        harness.get_by_label("No cues yet.");
        press(&mut harness, "Stems");
        harness.get_by_label("Vocals");
        button(&harness, "Make stems");
        press(&mut harness, "Lyrics");
        button(&harness, "Find lyrics");
        assert_eq!(button(&harness, "Edit details"), edit);
        press(&mut harness, "Details");
        assert!(harness.query_by_label("No cues yet.").is_none());
        press(&mut harness, "Track actions");
        button(&harness, "Identify");
    }

    #[test]
    fn the_inspector_lists_cues_in_time_order_and_keeps_a_hot_loop_when_jumping() {
        let mut app = window("inspector-cues", 1);
        let track = &mut app.library.tracks[0];
        let id = track.id;
        let mark = |letter, time_ms, loop_end_ms| crate::library::CueMark {
            letter,
            time_ms,
            loop_end_ms,
            label: String::new(),
            color: [250, 180, 40],
            yours: true,
        };
        track.cues = vec![mark(2, 42_000, Some(50_000)), mark(0, 500, None)];
        let mut harness = Harness::builder()
            .with_size(vec2(300.0, 500.0))
            .build_ui_state(|ui, app: &mut App| app.inspector(ui), app);
        harness.run();
        press(&mut harness, "Cues");
        assert!(button(&harness, "0:00.50").bottom() < button(&harness, "0:42.00").top());
        press(&mut harness, "0:00.50");
        press(&mut harness, "0:42.00");
        assert!(matches!(harness.state().pending.as_slice(), [
            Pending::GoTo { id: first, time_ms: 500 },
            Pending::LoopDeck { id: second, letter: 2, time_ms: 42_000, end_ms: 50_000 },
        ] if *first == id && *second == id));
    }

    #[test]
    fn the_inspector_can_save_or_revert_edits_and_be_hidden_from_its_header() {
        let mut app = window("details-save", 1);
        app.config.show_inspector = true;
        app.config.write_tags = crate::config::WriteTags::Never;
        let mut harness = whole(app, vec2(1440.0, 900.0));
        for action in ["Revert", "Save"] {
            press(&mut harness, "Edit details");
            harness.get_by_role_and_label(Role::TextInput, "Album").focus();
            harness.run_steps(2);
            harness.get_by_role_and_label(Role::TextInput, "Album").type_text("Jarvik Mindstate");
            harness.run_steps(2);
            assert!(harness.state().library.tracks[0].album.is_empty());
            press(&mut harness, action);
            assert!(harness.state().editing.is_none());
        }
        assert_eq!(harness.state().library.tracks[0].album, "Jarvik Mindstate");
        press(&mut harness, "Hide inspector");
        assert!(!Config::load(&harness.state().config_path).show_inspector);
        assert!(harness.query_by_label("Edit details").is_none());
    }

    #[test]
    fn the_deck_shrinks_to_a_line_and_opens_again() {
        let mut harness = whole(window("slim", 3), vec2(1440.0, 900.0));
        let whole_deck = harness.get_by_label("waveform").rect();
        press(&mut harness, "Shrink the deck");
        assert!(harness.query_by_label("waveform").is_none());
        // It can still be stopped, and gone along.
        assert!(button(&harness, "Play").bottom() < whole_deck.bottom());
        assert!(harness.query_by_label("whole track").is_some());
        assert!(Config::load(&harness.state().config_path).slim_deck);
        press(&mut harness, "Open the deck");
        assert_eq!(harness.get_by_label("waveform").rect(), whole_deck);
    }

    #[test]
    fn a_pad_takes_the_playhead_while_it_is_empty_and_gives_it_back_after() {
        let mut harness = whole(window("pads", 1), vec2(1440.0, 900.0));
        harness.state_mut().playhead_ms = Some(61_000);
        press(&mut harness, "B Empty");
        let cues = &harness.state().library.tracks[0].cues;
        assert_eq!(
            cues.iter().map(|cue| (cue.letter, cue.time_ms)).collect::<Vec<_>>(),
            [(2, 61_000)]
        );
        harness.state_mut().playhead_ms = Some(5_000);
        press(&mut harness, "B");
        assert_eq!(harness.state().playhead_ms, Some(61_000));
    }

    #[test]
    fn a_cue_put_down_before_anything_was_pointed_at_is_at_the_start() {
        let mut harness = whole(window("top", 1), vec2(1440.0, 900.0));
        assert_eq!(harness.state().playhead_ms, None);
        press(&mut harness, "A Empty");
        assert_eq!(harness.state().library.tracks[0].cues[0].time_ms, 0);
    }

    #[test]
    fn the_time_on_the_deck_is_pressed_to_ask_the_other_question() {
        let mut harness = whole(window("time", 1), vec2(1440.0, 900.0));
        assert_eq!(harness.state().config.counting, crate::config::Counting::Elapsed);
        press(&mut harness, "Time on the deck");
        assert_eq!(harness.state().config.counting, crate::config::Counting::Remaining);
    }

    #[test]
    fn what_was_just_said_is_on_the_bottom_line_until_it_has_been_read() {
        let mut harness = whole(window("said", 1), vec2(1440.0, 900.0));
        harness.state_mut().note("put a cue at 1:01", theme::text());
        harness.run_steps(3);
        assert!(harness.query_by_label("put a cue at 1:01").is_some());

        let long_ago = std::time::Instant::now() - std::time::Duration::from_secs(30);
        let said = harness.state_mut().said.as_mut().unwrap();
        said.2 = long_ago;
        harness.run_steps(3);
        assert!(harness.query_by_label("put a cue at 1:01").is_none());
        // And what to do next has the line again.
        assert!(harness.query_by_label_contains("Next: ").is_some());
    }

    #[test]
    fn a_trouble_is_in_the_sidebar_while_there_is_any_of_it() {
        // With no tracks, since a made-up one is a missing one.
        let mut app = window("troubles", 0);
        app.take_gone(Default::default());
        let mut harness = whole(app, vec2(1440.0, 900.0));
        for name in ["Missing", "Needs attention", "Low quality"] {
            assert!(harness.query_by_label(name).is_none(), "nothing is {name}");
        }
        // Emptied while it is what is showing, it is still where somebody is.
        harness.state_mut().view = View::Missing;
        harness.state_mut().rebuild();
        harness.run_steps(3);
        assert!(harness.query_by_role_and_label(Role::Button, "Missing").is_some());
    }

    #[test]
    fn a_count_in_words_gives_way_to_the_name_it_is_a_count_of() {
        for (wide, shown) in [(260.0, true), (150.0, false)] {
            let harness = Harness::builder().with_size(vec2(wide, 60.0)).build_ui(|ui| {
                let mut row = NavRow::new("", "Duplicates");
                row.count = Some("not scanned".into());
                row.show(ui);
                let mut row = NavRow::new("", "A playlist with a long name");
                row.count = Some("1,204".into());
                row.show(ui);
            });
            assert_eq!(harness.query_by_label("not scanned").is_some(), shown, "at {wide}");
            assert!(harness.query_by_label("1,204").is_some(), "at {wide}");
        }
    }

    #[test]
    fn a_count_in_the_thousands_is_read_in_threes() {
        assert_eq!(
            [0, 72, 999, 1_000, 7_950, 1_234_567].map(counted),
            ["0", "72", "999", "1,000", "7,950", "1,234,567"]
        );
    }

    #[test]
    fn a_list_says_minutes_while_minutes_are_what_is_being_planned() {
        assert_eq!(lasting(20.0), "under a minute");
        assert_eq!(lasting(61.0), "1 minute");
        assert_eq!(lasting(5_400.0), "90 minutes");
        assert_eq!(lasting(7_200.0), "2 hours");
        assert_eq!(lasting(57_600.0), "16 hours");
    }
}
