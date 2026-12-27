// Modified by itsjkb on 26 December 2026. Changed from jwilkins/booth; see the git history.

//! The look: one dark surface, four accent colours, and one typeface.
//!
//! The shape of the palette is the one the spec page draws the booth panel in.
//! It is dark because that is where the work happens — a laptop open in a badly
//! lit room next to a mixer — and the accents each mean exactly one thing
//! wherever they appear: amber is the low band and anything in progress, blue
//! is the low frequencies and the break, green is verified, red is wrong.
//!
//! Which colours fill those roles is a [`Scheme`], and there are eleven: this
//! program's own, and ten of the colour schemes people already stare at all day
//! in an editor. A DJ who has spent ten years in gruvbox should not have to
//! learn a second set of colours to read a waveform.
//!
//! **Two things here are deliberately not themed.** [`CUE_COLORS`] is written
//! into the cues and goes on the drive, so it is data, not decoration: theming
//! it would repaint every cue on a player and mark every track changed on the
//! next sync. And the waveform's own red/green/blue bands, over in
//! [`crate::wave`], are the convention every other program draws frequency in —
//! a scheme that recoloured them would be a picture that no longer means what
//! every other picture means.

use std::cell::Cell;
use std::sync::Arc;

use eframe::egui::{self, Color32, FontFamily, FontId, TextStyle};

/// One colour scheme, in the roles this window draws with.
///
/// The fields are the roles rather than the scheme's own names, because what
/// this program needs is somewhere to put a warning, not a `nord13`. Each
/// scheme fills them from its published palette; nothing here is invented
/// except where a scheme genuinely has no colour for a role, which is noted
/// where it happens.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    /// What to call it in the settings, and what gets stored.
    pub name: &'static str,
    /// The window's ground.
    pub booth: Color32,
    /// Bars and panels that sit above it.
    pub booth_2: Color32,
    /// Every rule and border.
    pub rule: Color32,
    /// Body text.
    pub text: Color32,
    /// Labels, units, and anything secondary.
    pub dim: Color32,
    /// The accent: selection, the queue, the drive delta, the sync button.
    pub amber: Color32,
    /// The low band, and the breakdown.
    pub blue: Color32,
    /// Verified.
    pub go: Color32,
    /// Wrong.
    pub alert: Color32,
    /// The stems, when the waveform is coloured by them.
    pub stem_vocals: Color32,
    pub stem_drums: Color32,
    pub stem_melody: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// A scheme written the way its own documentation writes it.
///
/// Every scheme below is built from this, so adding one is eleven published
/// numbers rather than a judgement call about what its "alert" should be.
struct Core {
    name: &'static str,
    bg: u32,
    bg2: u32,
    rule: u32,
    text: u32,
    dim: u32,
    red: u32,
    green: u32,
    yellow: u32,
    blue: u32,
    magenta: u32,
    cyan: u32,
}

impl Core {
    const fn scheme(&self) -> Scheme {
        Scheme {
            name: self.name,
            booth: rgb(self.bg),
            booth_2: rgb(self.bg2),
            rule: rgb(self.rule),
            text: rgb(self.text),
            dim: rgb(self.dim),
            amber: rgb(self.yellow),
            blue: rgb(self.blue),
            go: rgb(self.green),
            alert: rgb(self.red),
            // Not the band colours: a picture coloured by what is playing has
            // to be told apart at a glance from one coloured by frequency, or
            // the two modes look like the same picture disagreeing with itself.
            stem_vocals: rgb(self.magenta),
            stem_drums: rgb(self.yellow),
            stem_melody: rgb(self.cyan),
        }
    }
}

/// Every scheme on offer. The first is the default.
pub const SCHEMES: [Scheme; 11] = [
    // This program's own, and the one everything else here was drawn against.
    // Greys with next to no hue of their own, so that the only colour on the
    // screen is the music's: the sleeve, the waveform, the cues and the key.
    Core {
        name: "booth",
        bg: 0x111214,
        bg2: 0x1B1D20,
        rule: 0x26292D,
        text: 0xF1F1F0,
        dim: 0x82878E,
        red: 0xEC6A50,
        green: 0x5CBB85,
        yellow: 0xF5A93B,
        blue: 0x5F97F0,
        magenta: 0xE07AB0,
        cyan: 0x4FC3C7,
    }
    .scheme(),
    Core {
        name: "gruvbox",
        bg: 0x282828,
        bg2: 0x3C3836,
        rule: 0x504945,
        text: 0xEBDBB2,
        dim: 0x928374,
        red: 0xFB4934,
        green: 0xB8BB26,
        yellow: 0xFABD2F,
        blue: 0x83A598,
        magenta: 0xD3869B,
        cyan: 0x8EC07C,
    }
    .scheme(),
    Core {
        name: "solarized",
        bg: 0x002B36,
        bg2: 0x073642,
        rule: 0x586E75,
        text: 0x93A1A1,
        dim: 0x657B83,
        red: 0xDC322F,
        green: 0x859900,
        yellow: 0xB58900,
        blue: 0x268BD2,
        magenta: 0xD33682,
        cyan: 0x2AA198,
    }
    .scheme(),
    Core {
        name: "nord",
        bg: 0x2E3440,
        bg2: 0x3B4252,
        rule: 0x4C566A,
        text: 0xECEFF4,
        dim: 0x7B88A1,
        red: 0xBF616A,
        green: 0xA3BE8C,
        yellow: 0xEBCB8B,
        blue: 0x81A1C1,
        magenta: 0xB48EAD,
        cyan: 0x88C0D0,
    }
    .scheme(),
    // Dracula has no blue of its own; purple is what its own UI uses where a
    // blue would go, so that is what stands in rather than a colour invented
    // for the gap.
    Core {
        name: "dracula",
        bg: 0x282A36,
        bg2: 0x343746,
        rule: 0x44475A,
        text: 0xF8F8F2,
        dim: 0x6272A4,
        red: 0xFF5555,
        green: 0x50FA7B,
        yellow: 0xF1FA8C,
        blue: 0xBD93F9,
        magenta: 0xFF79C6,
        cyan: 0x8BE9FD,
    }
    .scheme(),
    Core {
        name: "monokai",
        bg: 0x272822,
        bg2: 0x3E3D32,
        rule: 0x49483E,
        text: 0xF8F8F2,
        dim: 0x75715E,
        red: 0xF92672,
        green: 0xA6E22E,
        yellow: 0xE6DB74,
        blue: 0x66D9EF,
        magenta: 0xAE81FF,
        cyan: 0xA1EFE4,
    }
    .scheme(),
    Core {
        name: "tokyonight",
        bg: 0x1A1B26,
        bg2: 0x24283B,
        rule: 0x414868,
        text: 0xC0CAF5,
        dim: 0x565F89,
        red: 0xF7768E,
        green: 0x9ECE6A,
        yellow: 0xE0AF68,
        blue: 0x7AA2F7,
        magenta: 0xBB9AF7,
        cyan: 0x7DCFFF,
    }
    .scheme(),
    Core {
        name: "catppuccin",
        bg: 0x1E1E2E,
        bg2: 0x313244,
        rule: 0x45475A,
        text: 0xCDD6F4,
        dim: 0x6C7086,
        red: 0xF38BA8,
        green: 0xA6E3A1,
        yellow: 0xF9E2AF,
        blue: 0x89B4FA,
        magenta: 0xCBA6F7,
        cyan: 0x94E2D5,
    }
    .scheme(),
    Core {
        name: "everforest",
        bg: 0x2D353B,
        bg2: 0x343F44,
        rule: 0x475258,
        text: 0xD3C6AA,
        dim: 0x859289,
        red: 0xE67E80,
        green: 0xA7C080,
        yellow: 0xDBBC7F,
        blue: 0x7FBBB3,
        magenta: 0xD699B6,
        cyan: 0x83C092,
    }
    .scheme(),
    Core {
        name: "onedark",
        bg: 0x282C34,
        bg2: 0x31353F,
        rule: 0x3E4452,
        text: 0xABB2BF,
        dim: 0x5C6370,
        red: 0xE06C75,
        green: 0x98C379,
        yellow: 0xE5C07B,
        blue: 0x61AFEF,
        magenta: 0xC678DD,
        cyan: 0x56B6C2,
    }
    .scheme(),
    // The one light scheme, and the reason anything here asks how bright a
    // colour is rather than assuming.
    Core {
        name: "papercolor",
        bg: 0xEEEEEE,
        bg2: 0xE4E4E4,
        rule: 0xBCBCBC,
        text: 0x444444,
        dim: 0x878787,
        red: 0xAF0000,
        green: 0x008700,
        yellow: 0xD75F00,
        blue: 0x0087AF,
        magenta: 0x8700AF,
        cyan: 0x005F87,
    }
    .scheme(),
];

thread_local! {
    /// The scheme this thread draws in.
    ///
    /// Per thread rather than global because the tests run in parallel and one
    /// of them setting a scheme must not repaint another's assertions. The
    /// window is one thread, so it sees one scheme.
    static CURRENT: Cell<Scheme> = const { Cell::new(SCHEMES[0]) };
}

/// The scheme in use.
pub fn scheme() -> Scheme {
    CURRENT.with(Cell::get)
}

/// Draw in the scheme of this name from here on.
///
/// An unknown name leaves the scheme alone and says so, because a stored
/// setting outlives the build that wrote it and a misspelt one should not
/// leave somebody with no colours at all.
pub fn use_scheme(name: &str) -> bool {
    match SCHEMES.iter().find(|scheme| scheme.name == name) {
        Some(found) => {
            CURRENT.with(|current| current.set(*found));
            true
        }
        None => false,
    }
}

/// The window's ground.
pub fn booth() -> Color32 {
    scheme().booth
}
/// Bars and panels that sit above it.
pub fn booth_2() -> Color32 {
    scheme().booth_2
}
/// Every rule and border.
pub fn rule() -> Color32 {
    scheme().rule
}
/// Body text.
pub fn text() -> Color32 {
    scheme().text
}
/// Labels, units, and anything secondary.
pub fn dim() -> Color32 {
    scheme().dim
}
/// The accent: selection, the queue, the drive delta, the sync button.
pub fn amber() -> Color32 {
    scheme().amber
}
/// The low band, and the breakdown.
pub fn blue() -> Color32 {
    scheme().blue
}
/// Verified.
pub fn go() -> Color32 {
    scheme().go
}
/// Wrong.
pub fn alert() -> Color32 {
    scheme().alert
}

/// The three waveform bands, in the order they are painted: lows first, then
/// mids, then highs over the top.
pub fn band_low() -> Color32 {
    blue()
}
pub fn band_mid() -> Color32 {
    amber()
}
pub fn band_high() -> Color32 {
    text()
}

pub fn stem_vocals() -> Color32 {
    scheme().stem_vocals
}
pub fn stem_drums() -> Color32 {
    scheme().stem_drums
}
pub fn stem_melody() -> Color32 {
    scheme().stem_melody
}

/// How bright a colour reads, 0 to 1.
///
/// The usual weighted sum rather than a plain average, because the eye is far
/// more sensitive to green than to blue and an average calls a saturated blue
/// bright when nothing can be read on it.
pub fn brightness(color: Color32) -> f32 {
    let [r, g, b, _] = color.to_array();
    (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
}

/// Ink that can be read on a fill of this colour.
///
/// The phrase strip writes on blocks of accent colour, and an accent is
/// near-white in some schemes and near-black in others — the one light scheme
/// here has a red of `#af0000`. Asking the fill rather than assuming is what
/// keeps the names on those blocks legible in all eleven.
pub fn ink_on(fill: Color32) -> Color32 {
    match brightness(fill) > 0.55 {
        true => Color32::from_rgb(0x0F, 0x13, 0x16),
        false => Color32::from_rgb(0xF2, 0xF4, 0xF6),
    }
}

/// Whether this scheme is a light one.
///
/// Asked of the ground rather than stored, so a scheme added later cannot
/// forget to say.
pub fn is_light() -> bool {
    brightness(scheme().booth) > 0.5
}

/// The colour of each phrase in the strip under the waveform.
///
/// Off the scheme's accents, because the strip has to read as part of the same
/// picture as the waveform above it. Build is the accent taken towards the
/// warning colour — the two are next to each other in a track and want telling
/// apart without a second hue.
pub fn phrase_color(kind: &str) -> Color32 {
    let scheme = scheme();
    match kind {
        "build" => mix(scheme.amber, scheme.alert, 0.45),
        "drop" => scheme.amber,
        "break" => scheme.blue,
        // A song's, between its break and its chorus in how much is going on.
        "verse" => mix(scheme.blue, scheme.go, 0.6),
        // Intro and outro share a colour: what they have in common — not the
        // record proper — is more useful to see than telling them apart.
        _ => scheme.dim,
    }
}

/// Part of the way from one colour to another.
fn mix(from: Color32, to: Color32, how_far: f32) -> Color32 {
    let how_far = how_far.clamp(0.0, 1.0);
    let [fr, fg, fb, _] = from.to_array();
    let [tr, tg, tb, _] = to.to_array();
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * how_far).round() as u8;
    Color32::from_rgb(blend(fr, tr), blend(fg, tg), blend(fb, tb))
}

/// The eight hot cue colours, in the order cues are handed them.
///
/// Not themed, and that is the point: these are written into the cues and go
/// on the drive, so they are what a player lights its buttons with. A scheme
/// that repainted them would change somebody's drive and mark every track as
/// changed on the next sync.
pub const CUE_COLORS: [Color32; 8] = [
    rgb(0xE2A03F),
    rgb(0x5E9BEF),
    rgb(0x57B37F),
    rgb(0xE8654A),
    rgb(0xB88AE0),
    rgb(0x4FC3C7),
    rgb(0xE07AB0),
    rgb(0x98A4AE),
];

/// Part of the way from the ground to the ink, for a surface that sits a step
/// above the one under it.
///
/// Worked out rather than named, so that all eleven schemes have the steps and
/// a light one steps the right way.
fn raised(by: f32) -> Color32 {
    mix(booth(), text(), by)
}

/// A panel beside the list, a step up from it.
pub fn panel() -> Color32 {
    raised(0.03)
}

/// The row the pointer is resting on.
pub fn hovered() -> Color32 {
    raised(0.065)
}

/// The row that is chosen.
///
/// A lift rather than the accent. The accent means work waiting or running,
/// and a list with one row always amber is a list that always looks busy.
pub fn chosen() -> Color32 {
    raised(0.12)
}

/// A step of a meter that is not lit: there to be counted, and no more.
pub fn unlit() -> Color32 {
    raised(0.155)
}

/// A colour by how light it looks, how strong it is, and its hue in degrees.
///
/// OKLCH, which is measured by eye, rather than hue, saturation and value,
/// which are measured by the screen. Where twelve things are told apart by hue
/// they have to be told apart by nothing else, and at one value a yellow is far
/// lighter than a blue: down a list it looks like the one that matters.
pub fn by_eye(lightness: f32, strength: f32, hue: f32) -> Color32 {
    let (b, a) = hue.to_radians().sin_cos();
    let (a, b) = (a * strength, b * strength);
    let long = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let medium = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let short = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let on_screen = |channel: f32| channel.clamp(0.0, 1.0);
    egui::Rgba::from_rgb(
        on_screen(4.076_741_7 * long - 3.307_711_6 * medium + 0.230_969_93 * short),
        on_screen(-1.268_438 * long + 2.609_757_4 * medium - 0.341_319_4 * short),
        on_screen(-0.004_196_086 * long - 0.703_418_6 * medium + 1.707_614_7 * short),
    )
    .into()
}

/// Text that is neither the thing nor a label on it: an artist beside a
/// title, a playlist beside the one being shown.
pub fn soft() -> Color32 {
    mix(text(), dim(), 0.6)
}

/// Sizes, in points. Small, and deliberately so: the browser's job is to fit a
/// crate on the screen at once.
pub const BODY: f32 = 13.5;
pub const SMALL: f32 = 12.0;
/// The label over each pane.
pub const LABEL: f32 = 12.0;
pub const HEADING: f32 = 17.0;

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// The names the bundled faces go by inside egui.
const PLEX: &str = "IBM Plex Sans";
const MEDIUM: &str = "IBM Plex Sans Medium";
const TITLE: &str = "IBM Plex Sans Condensed SemiBold";
const ICONS: &str = "Phosphor";

/// The next weight up, for a name standing among things said about it.
pub fn medium(size: f32) -> FontId {
    face(size, MEDIUM)
}

/// The condensed cut, for the largest things on the screen: what is on the
/// deck, its readings, and the name of the list.
pub fn title(size: f32) -> FontId {
    face(size, TITLE)
}

/// The face that [`icon`] is drawn in.
pub fn icons(size: f32) -> FontId {
    face(size, ICONS)
}

fn face(size: f32, name: &str) -> FontId {
    match FACES.with(Cell::get) {
        true => FontId::new(size, FontFamily::Name(name.into())),
        false => sans(size),
    }
}

thread_local! {
    /// Whether the window being drawn on this thread has the bundled faces.
    static FACES: Cell<bool> = const { Cell::new(false) };
}

/// Stands for as long as one window is being drawn. See [`faces`].
pub struct Faces(bool);

impl Drop for Faces {
    fn drop(&mut self) {
        FACES.with(|faces| faces.set(self.0));
    }
}

/// Draw in the bundled faces until what this returns is dropped, if this
/// window has them.
///
/// egui panics on a face it was not given, and a face installed now is not
/// there until the next frame. Asked once a frame rather than assumed, so a
/// pane drawn on its own, which is how most of the tests draw one, falls back
/// to the plain face instead of taking the window down.
pub fn faces(ctx: &egui::Context) -> Faces {
    let bound = ctx
        .fonts(|fonts| fonts.definitions().families.contains_key(&FontFamily::Name(TITLE.into())));
    Faces(FACES.with(|faces| faces.replace(bound)))
}

/// A pane label: its first letter up, and the rest as it comes.
///
/// These used to be spaced capitals, which is a way of making ten-point type
/// readable as a label. In a face with more than one weight, size and colour
/// say it, and a word in lower case is read quicker than one spelt out.
pub fn label_text(text: &str) -> String {
    let mut rest = text.chars();
    match rest.next() {
        Some(first) => first.to_uppercase().chain(rest).collect(),
        None => String::new(),
    }
}

/// Icons, from Phosphor's regular set. Drawn as text in [`icons`].
///
/// The names are Phosphor's own, so that one can be looked up there.
pub mod icon {
    macro_rules! icons {
        ($($name:ident = $mark:literal,)*) => {
            $(pub const $name: &str = $mark;)*
            /// Every icon here, for the test that they are all in the font.
            #[cfg(test)]
            pub(super) const ALL: &[(&str, &str)] = &[$((stringify!($name), $name),)*];
        };
    }

    icons! {
        ARROWS_IN_LINE_VERTICAL = "\u{e532}",
        ARROWS_OUT_LINE_VERTICAL = "\u{e536}",
        BOOKMARK_SIMPLE = "\u{e0ea}",
        BROADCAST = "\u{e0f2}",
        CARDS_THREE = "\u{ee50}",
        CARET_DOWN = "\u{e136}",
        CARET_RIGHT = "\u{e13a}",
        CARET_UP = "\u{e13c}",
        CIRCLE_NOTCH = "\u{eb44}",
        COPY = "\u{e1ca}",
        DOTS_THREE = "\u{e1fe}",
        FILE_X = "\u{e23c}",
        FOLDER = "\u{e24a}",
        FOLDER_OPEN = "\u{e256}",
        FOLDER_PLUS = "\u{e258}",
        GEAR_SIX = "\u{e272}",
        MAGIC_WAND = "\u{e6b6}",
        MAGNIFYING_GLASS = "\u{e30c}",
        METRONOME = "\u{ec8e}",
        MUSIC_NOTES = "\u{e340}",
        PAUSE = "\u{e39e}",
        PENCIL_SIMPLE = "\u{e3ae}",
        PLAY = "\u{e3d0}",
        PLAYLIST = "\u{e6aa}",
        PLUS = "\u{e3d4}",
        QUESTION = "\u{e3e8}",
        RECORD = "\u{e3ee}",
        REPEAT = "\u{e3f6}",
        SIDEBAR_SIMPLE = "\u{ec24}",
        SPEAKER_HIGH = "\u{e44a}",
        SPEAKER_NONE = "\u{e44e}",
        TERMINAL_WINDOW = "\u{eae8}",
        TRAY = "\u{e4aa}",
        USB = "\u{e956}",
        VINYL_RECORD = "\u{ecac}",
        WARNING = "\u{e4e0}",
        WARNING_CIRCLE = "\u{e4e2}",
        WAVE_SINE = "\u{ea9a}",
        X = "\u{e4f6}",
    }
}

/// Verified.
///
/// Not `✓` (U+2713), which is in none of the bundled fonts and draws as an
/// empty box. Every mark this window uses has been checked against what is
/// actually there to draw it with.
pub const TICK: &str = "✔";
/// Wrong. `✗` is likewise absent; the multiplication sign is in every font.
pub const CROSS: &str = "×";
/// Something is running.
pub const SPINNER: &str = "◐";
/// A warning, on the sheet and in the inspector.
pub const WARN: &str = "⚠";
/// A loop: on a hot cue that is one, and on the transport while one plays.
pub const LOOP: &str = "↻";

/// How long the pointer has to rest on a control before its help appears.
///
/// Set every frame rather than once: it is a setting somebody can move while
/// looking at the window, and a hover delay that only takes effect after a
/// restart is one nobody can tune.
pub fn help_delay(ctx: &egui::Context, milliseconds: u32) {
    let wanted = milliseconds as f32 / 1000.0;
    if ctx.style().interaction.tooltip_delay == wanted {
        return;
    }
    ctx.style_mut(|style| {
        style.interaction.tooltip_delay = wanted;
        // The grace period is how long the help stays reachable while the
        // pointer moves between two controls. Kept short and tied to the delay,
        // so that a window set to show help at once does not keep showing the
        // last control's help over the next one.
        style.interaction.tooltip_grace_time = (wanted * 0.75).min(0.3);
    });
}

/// The faces this window draws in, over the ones egui comes with.
///
/// IBM Plex Sans because it was drawn for reading data at small sizes: its
/// figures are all one width, so a column of tempos lines up without being set
/// in a typewriter face, and its zero cannot be taken for a letter. Bundled
/// rather than asked of the machine, so the window is the same picture on all
/// three.
///
/// It carries no arrows, ticks or symbols, and an arrow or a folder marker
/// drawn in a face without one comes out as an empty box. So the faces egui
/// brings stay behind it, the monospace one first because it has the most of
/// them: text sets in Plex, and symbols still appear.
fn faces_of_the_window() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let behind = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_static(bytes)));
    };
    add(PLEX, include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"));
    add(MEDIUM, include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"));
    add(TITLE, include_bytes!("../assets/fonts/IBMPlexSansCondensed-SemiBold.ttf"));
    add(ICONS, include_bytes!("../assets/fonts/Phosphor.ttf"));

    for (family, first) in [
        (FontFamily::Proportional, PLEX),
        (FontFamily::Name(MEDIUM.into()), MEDIUM),
        (FontFamily::Name(TITLE.into()), TITLE),
        (FontFamily::Name(ICONS.into()), ICONS),
    ] {
        let mut chain = vec![first.to_owned(), "Hack".to_owned()];
        chain.extend(behind.iter().filter(|name| *name != "Hack").cloned());
        fonts.families.insert(family, chain);
    }
    fonts
}

/// How round the corners of a sheet are.
const SHEET_CORNER: u8 = 10;

/// Only what floats casts a shadow, because only that has something under it:
/// a menu over the list, a sheet over the window.
fn shadow(offset: i8, blur: u8, alpha: u8) -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, offset],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

/// What a sheet stands on. The colour of the window it is over, so that what is
/// on it is read the same way, and lifted off that by its edge and its shadow.
pub fn sheet() -> egui::Frame {
    egui::Frame::NONE
        .fill(booth())
        .stroke(egui::Stroke::new(1.0_f32, raised(0.14)))
        .corner_radius(SHEET_CORNER)
        .shadow(shadow(14, 44, 150))
        .inner_margin(egui::Margin::same(14))
}

/// Apply the palette and the faces to a context. Called at startup, and again
/// when a scheme is chosen.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(faces_of_the_window());

    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Body, sans(BODY)),
        (TextStyle::Button, sans(BODY)),
        (TextStyle::Small, sans(SMALL)),
        (TextStyle::Monospace, mono(SMALL)),
        (TextStyle::Heading, sans(HEADING)),
    ]
    .into();

    // Start from egui's own light or dark base so that everything this does
    // not name — a scrollbar, a text cursor — is at least the right way round.
    let visuals = &mut style.visuals;
    *visuals = match is_light() {
        true => egui::Visuals::light(),
        false => egui::Visuals::dark(),
    };
    visuals.dark_mode = !is_light();
    visuals.override_text_color = Some(text());
    visuals.panel_fill = booth();
    // Menus and help, which open over whatever is there and have to be told
    // from it. The sheets bring a frame of their own.
    visuals.window_fill = booth_2();
    visuals.extreme_bg_color = booth_2();
    visuals.faint_bg_color = booth_2();
    let edge = egui::Stroke::new(1.0_f32, raised(0.14));
    visuals.window_stroke = edge;

    // No rounder than this: a tick box is fourteen points across, and with
    // corners of six it is a radio button.
    let radius = egui::CornerRadius::same(4);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = radius;
        widget.bg_stroke = edge;
        widget.fg_stroke = egui::Stroke::new(1.0_f32, text());
    }
    visuals.widgets.noninteractive.bg_fill = booth();
    visuals.widgets.noninteractive.weak_bg_fill = booth();
    // The rules between things, which divide and should not be looked at.
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, rule());
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, dim());
    // The weak one is a button's, and the other a tick box's, which is all
    // there is of it in a menu: egui takes the edges off everything there.
    visuals.widgets.inactive.bg_fill = raised(0.18);
    visuals.widgets.inactive.weak_bg_fill = raised(0.08);
    for widget in
        [&mut visuals.widgets.hovered, &mut visuals.widgets.active, &mut visuals.widgets.open]
    {
        widget.bg_fill = raised(0.26);
        widget.weak_bg_fill = raised(0.15);
    }
    visuals.selection.bg_fill = amber().gamma_multiply(0.30);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, text());
    visuals.window_shadow = shadow(14, 44, 150);
    visuals.popup_shadow = shadow(8, 24, 120);
    visuals.window_corner_radius = egui::CornerRadius::same(SHEET_CORNER);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);

    style.spacing.item_spacing = egui::vec2(8.0, 4.0);
    style.spacing.button_padding = egui::vec2(9.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(0);
    style.spacing.interact_size.y = 18.0;

    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_label_starts_with_a_capital_and_is_otherwise_left_alone() {
        assert_eq!(label_text("break"), "Break");
        assert_eq!(label_text("Player settings"), "Player settings");
        assert_eq!(label_text(""), "");
    }

    fn bundled(name: &str) -> egui::FontData {
        let fonts = faces_of_the_window();
        fonts.font_data.get(name).map(|data| (**data).clone()).expect("the face is bundled")
    }

    #[test]
    fn every_icon_is_in_the_icon_font() {
        // A code point typed in wrong is an empty box, or somebody else's
        // picture, and neither shows until the control it is on is looked at.
        let data = bundled(ICONS);
        let face = ttf_parser::Face::parse(data.font.as_ref(), 0).expect("Phosphor should parse");
        let mut seen = std::collections::HashMap::new();
        for (name, mark) in icon::ALL {
            let mut chars = mark.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                panic!("{name} is not one character");
            };
            assert!(face.glyph_index(ch).is_some(), "{name} is not in the icon font");
            if let Some(other) = seen.insert(ch, name) {
                panic!("{name} and {other} are the same icon");
            }
        }
    }

    #[test]
    fn a_column_of_figures_lines_up_without_a_typewriter_face() {
        for name in [PLEX, MEDIUM, TITLE] {
            let data = bundled(name);
            let face = ttf_parser::Face::parse(data.font.as_ref(), 0).expect("Plex should parse");
            let wide = |ch| face.glyph_hor_advance(face.glyph_index(ch).expect("a figure"));
            assert!(('1'..='9').all(|ch| wide(ch) == wide('0')), "{name} has uneven figures");
        }
    }

    #[test]
    fn a_window_without_the_bundled_faces_is_drawn_in_the_plain_one() {
        // Naming a face egui was not given is a panic rather than a fallback,
        // so what decides is whether this window has them.
        let ctx = egui::Context::default();
        let mut asked = Vec::new();
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                let _faces = faces(ctx);
                asked.push(title(20.0));
                ctx.debug_painter().text(
                    egui::Pos2::ZERO,
                    egui::Align2::LEFT_TOP,
                    icon::PLAY,
                    icons(20.0),
                    text(),
                );
                install(ctx);
            });
        }
        assert_eq!(asked[0], sans(20.0), "the first frame has egui's faces only");
        assert_eq!(asked[1].family, FontFamily::Name(TITLE.into()));
        assert_eq!(title(20.0), sans(20.0), "nothing is left behind for whoever draws next");
    }

    #[test]
    fn a_chosen_row_stands_out_more_than_one_the_pointer_is_on() {
        for scheme in SCHEMES {
            use_scheme(scheme.name);
            let from_ground = |color| (brightness(color) - brightness(booth())).abs();
            assert!(from_ground(hovered()) > 0.0, "{}", scheme.name);
            assert!(from_ground(chosen()) > from_ground(hovered()), "{}", scheme.name);
        }
        use_scheme("booth");
    }

    #[test]
    fn every_phrase_kind_has_a_colour_and_the_drop_is_the_accent() {
        assert_eq!(phrase_color("drop"), amber());
        assert_eq!(phrase_color("break"), blue());
        // Anything unrecognised still draws, rather than vanishing.
        assert_eq!(phrase_color("whatever"), phrase_color("intro"));
        // And build is not the drop, which is the pair a strip has to tell
        // apart most often.
        assert_ne!(phrase_color("build"), phrase_color("drop"));
        assert_ne!(phrase_color("verse"), phrase_color("break"));
    }

    #[test]
    fn a_scheme_can_be_chosen_by_name_and_a_wrong_name_changes_nothing() {
        assert!(use_scheme("gruvbox"));
        assert_eq!(scheme().name, "gruvbox");
        assert_eq!(booth(), Color32::from_rgb(0x28, 0x28, 0x28));

        // A setting outlives the build that wrote it, so a name this build has
        // never heard of leaves the colours alone rather than blanking them.
        assert!(!use_scheme("a scheme from next year"));
        assert_eq!(scheme().name, "gruvbox");

        use_scheme("booth");
    }

    #[test]
    fn every_scheme_can_be_read() {
        // The check that would catch a palette typed in wrong: a background and
        // a text colour that are nearly the same brightness is a scheme nobody
        // can use, whichever way round it is.
        for scheme in SCHEMES {
            let gap = (brightness(scheme.text) - brightness(scheme.booth)).abs();
            assert!(gap > 0.35, "{} has text at {gap:.2} from its ground", scheme.name);

            // And the dim colour has to be dimmer than the text but still
            // visible, or every label is either shouting or gone.
            let dim = (brightness(scheme.dim) - brightness(scheme.booth)).abs();
            assert!(dim > 0.10, "{}'s dim is invisible on its ground", scheme.name);
            assert!(dim < gap, "{}'s dim is not dimmer than its text", scheme.name);
        }
    }

    #[test]
    fn every_scheme_is_named_once() {
        let mut names: Vec<&str> = SCHEMES.iter().map(|scheme| scheme.name).collect();
        names.sort_unstable();
        let all = names.len();
        names.dedup();
        assert_eq!(names.len(), all, "two schemes share a name, so one cannot be chosen");
        assert_eq!(SCHEMES[0].name, "booth", "the first scheme is the default");
    }

    #[test]
    fn a_phrase_name_can_be_read_on_every_phrase_colour() {
        // The strip writes on blocks of accent colour. One scheme here is
        // light, where the accents are dark enough that black on them is a
        // guess at what the block says.
        for scheme in SCHEMES {
            use_scheme(scheme.name);
            for kind in crate::library::Phrase::KINDS {
                let fill = phrase_color(kind);
                let ink = ink_on(fill);
                let gap = (brightness(fill) - brightness(ink)).abs();
                assert!(gap > 0.35, "{} on {}'s {kind} is {gap:.2} apart", "the name", scheme.name);
            }
        }
        use_scheme("booth");
    }

    #[test]
    fn only_the_light_scheme_says_it_is_light() {
        use_scheme("papercolor");
        assert!(is_light());
        for dark in ["booth", "gruvbox", "nord", "dracula", "tokyonight"] {
            use_scheme(dark);
            assert!(!is_light(), "{dark} read as a light scheme");
        }
        use_scheme("booth");
    }

    /// The marks the window draws must exist in a font the window has.
    ///
    /// This is the check that would have caught the row of empty boxes: the
    /// proportional face has almost no symbols, so every mark used anywhere in
    /// the interface is listed here and confirmed against what is bundled.
    #[test]
    fn every_mark_the_window_draws_is_in_a_bundled_font() {
        // Hack covers these; it is on the proportional fallback chain so they
        // draw in both families.
        for mark in ["↳", "▾", "▣", "▢", "•", "—", "·", SPINNER, CROSS, LOOP] {
            assert!(in_hack(mark), "{mark} is not in Hack");
        }
        // These two are only in the emoji faces, which are on both chains.
        for mark in [TICK, WARN] {
            assert!(!in_hack(mark), "{mark} is in Hack after all — simplify this");
        }
        // And the two that look right but are in nothing at all.
        assert!(!in_hack("✓") && !in_hack("✗"));
    }

    /// Whether a mark is in the bundled monospace face.
    ///
    /// Read out of the font egui itself ships, so it stays true if that font
    /// changes rather than restating a table that could go stale.
    fn in_hack(mark: &str) -> bool {
        use eframe::egui::FontDefinitions;
        let fonts = FontDefinitions::default();
        let Some(data) = fonts.font_data.get("Hack") else { return false };
        let face = ttf_parser::Face::parse(data.font.as_ref(), 0).expect("Hack should parse");
        mark.chars().all(|ch| face.glyph_index(ch).is_some())
    }

    #[test]
    fn the_cue_colours_are_all_different() {
        let mut seen: Vec<Color32> = CUE_COLORS.to_vec();
        seen.sort_by_key(|c| c.to_array());
        seen.dedup();
        assert_eq!(seen.len(), CUE_COLORS.len());
    }
}
