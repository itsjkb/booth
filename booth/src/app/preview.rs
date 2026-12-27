//! Small, read-only pictures of tracks: the sleeve and the music, for the rows
//! in view and for the deck.
//!
//! Made off the painting thread, and only from what is already on this
//! machine: the art inside the file and the waveform in the cache. Scrolling
//! never starts an analysis and never downloads anything.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, OnceLock};

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureId, TextureOptions};

use crate::{library::Track, said::Stamp, wave::rolling};

/// What a set of pictures is for, which decides how large they are made.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum For {
    /// The rows of the list.
    #[default]
    Rows,
    /// What is on the deck.
    Deck,
}

impl For {
    /// How many tracks' pictures are kept: several screens of rows, or the
    /// record on the deck and the one before it.
    fn kept(self) -> usize {
        match self {
            For::Rows => 192,
            For::Deck => 2,
        }
    }

    /// How many can wait to be made. A fast scroll fills it, and what does not
    /// fit is asked for again on the next frame it is still in view.
    fn waiting(self) -> usize {
        match self {
            For::Rows => 24,
            For::Deck => 1,
        }
    }
}

#[derive(Default)]
pub(super) struct Previews {
    wanted: For,
    entries: HashMap<u32, Entry>,
    worker: Option<mpsc::SyncSender<Request>>,
}

struct Entry {
    path: PathBuf,
    stamp: Option<Stamp>,
    seen: u64,
    // Replacing an entry also discards any late result for its previous file.
    pictures: Arc<OnceLock<Arc<Pictures>>>,
}

/// One track's pictures. Each is missing where there is nothing to make it
/// from: a file with no art in it, a track nothing has measured.
#[derive(Default)]
pub(super) struct Pictures {
    cover: Option<TextureHandle>,
    /// The music from end to end, for the list.
    wave: Option<TextureHandle>,
    /// The sleeve again, for the deck when it is down to one line. A texture
    /// drawn at a quarter of its size sparkles, and there is no smaller copy
    /// of one to draw instead unless it is made.
    small: Option<TextureHandle>,
    /// The sleeve out of focus, for behind the deck.
    backdrop: Option<TextureHandle>,
}

impl Pictures {
    pub(super) fn cover(&self) -> Option<TextureId> {
        self.cover.as_ref().map(TextureHandle::id)
    }

    pub(super) fn wave(&self) -> Option<TextureId> {
        self.wave.as_ref().map(TextureHandle::id)
    }

    pub(super) fn small(&self) -> Option<TextureId> {
        self.small.as_ref().map(TextureHandle::id)
    }

    pub(super) fn backdrop(&self) -> Option<TextureId> {
        self.backdrop.as_ref().map(TextureHandle::id)
    }
}

struct Request {
    wanted: For,
    ctx: Context,
    id: u32,
    path: PathBuf,
    pictures: Arc<OnceLock<Arc<Pictures>>>,
}

impl Previews {
    /// Pictures for the deck rather than for rows.
    ///
    /// A queue of its own, and a short one, so that a long scroll through the
    /// list does not hold up the record somebody has just chosen.
    pub(super) fn deck() -> Self {
        Self { wanted: For::Deck, ..Self::default() }
    }

    pub(super) fn forget(&mut self, id: u32) {
        self.entries.remove(&id);
    }

    /// This track's pictures, or nothing while they are still being made.
    pub(super) fn get(&mut self, ctx: &Context, track: &Track) -> Option<Arc<Pictures>> {
        if track.path.as_os_str().is_empty() {
            return Some(Arc::default());
        }
        let stamp = track.file_said.as_ref().filter(|s| s.path == track.path).map(|s| s.stamp);
        let seen = ctx.cumulative_frame_nr();
        if let Some(entry) = self.entries.get_mut(&track.id) {
            if entry.path == track.path && entry.stamp == stamp {
                entry.seen = seen;
                return entry.pictures.get().cloned();
            }
        }
        if self.entries.len() >= self.wanted.kept() {
            if let Some((&old, _)) = self.entries.iter().min_by_key(|(_, e)| e.seen) {
                self.forget(old);
            }
        }
        let entry = Entry { path: track.path.clone(), stamp, seen, pictures: Arc::default() };
        let request = Request {
            wanted: self.wanted,
            ctx: ctx.clone(),
            id: track.id,
            path: track.path.clone(),
            pictures: entry.pictures.clone(),
        };
        if at_once() {
            request.make();
        } else {
            if self.worker.is_none() {
                let (send, recv) = mpsc::sync_channel::<Request>(self.wanted.waiting());
                let started =
                    std::thread::Builder::new().name("browser previews".into()).spawn(move || {
                        while let Ok(request) = recv.recv() {
                            let ctx = request.ctx.clone();
                            request.make();
                            ctx.request_repaint();
                        }
                    });
                if started.is_err() {
                    return None;
                }
                self.worker = Some(send);
            }
            // A fast scroll can fill the queue. Retry on the next repaint.
            if self.worker.as_ref().unwrap().try_send(request).is_err() {
                return None;
            }
        }
        let made = entry.pictures.get().cloned();
        self.entries.insert(track.id, entry);
        made
    }
}

/// Whether pictures are made on the spot rather than by the worker.
///
/// A photograph of the window has to have them in it, however slow the machine
/// taking it is. A test counts the frames a click takes, and a worker that asks
/// for another whenever it happens to finish makes that count a race.
fn at_once() -> bool {
    let photographed = |name| std::env::var_os(name).is_some();
    cfg!(test)
        || (cfg!(feature = "screenshot")
            && ["BOOTH_SCREENSHOT_TO", "EFRAME_SCREENSHOT_TO"].into_iter().any(photographed))
}

impl Request {
    fn make(self) {
        let texture =
            |name: &str, image| self.ctx.load_texture(name, image, TextureOptions::LINEAR);
        let pictures = match self.wanted {
            For::Rows => Pictures {
                cover: cover(&self.path, 64).map(|art| texture("sleeve", pixels(&art))),
                wave: crate::library::cached_waveform(self.id, std::slice::from_ref(&self.path))
                    .and_then(|bands| music(&bands))
                    .map(|image| texture("music", image)),
                ..Default::default()
            },
            For::Deck => match cover(&self.path, 512) {
                Some(art) => Pictures {
                    small: Some(texture("deck sleeve, small", pixels(&at_size(&art, 128)))),
                    backdrop: Some(texture("deck backdrop", backdrop(&art))),
                    cover: Some(texture("deck sleeve", pixels(&art))),
                    ..Default::default()
                },
                None => Pictures::default(),
            },
        };
        let _ = self.pictures.set(Arc::new(pictures));
    }
}

/// The art inside a file, cut square, at most this many pixels a side.
fn cover(path: &Path, side: u32) -> Option<image::RgbaImage> {
    if crate::missing::only_online(path) {
        return None;
    }
    let bytes = booth_cli::tag::embedded_cover(path)?;
    let mut decoder =
        image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    decoder.limits(limits);
    let art = decoder.decode().ok()?;
    // The middle of it, where the art is not square. Everywhere it is drawn is
    // a square, and squeezing it into one makes ovals of the labels on it.
    let least = art.width().min(art.height());
    let (left, top) = ((art.width() - least) / 2, (art.height() - least) / 2);
    let art = art.crop_imm(left, top, least, least);
    Some(match least > side {
        true => art.thumbnail(side, side).to_rgba8(),
        false => art.to_rgba8(),
    })
}

fn at_size(art: &image::RgbaImage, side: u32) -> image::RgbaImage {
    match art.width() > side {
        true => image::imageops::thumbnail(art, side, side),
        false => art.clone(),
    }
}

fn pixels(image: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image)
}

/// What is behind the deck where there is no sleeve to take colour from, and
/// what the sleeve's colour is laid over where there is.
pub(super) const GROUND: Color32 = Color32::from_rgb(0x0B, 0x0C, 0x0E);

/// The sleeve with everything but its colours taken out of it.
///
/// Small, because what it is drawn from has no detail in it to lose and the
/// graphics card does the enlarging. Not smaller: a handful of texels stretched
/// across a screen show the grid they were sampled on as creases.
fn backdrop(art: &image::RgbaImage) -> ColorImage {
    const SIDE: u32 = 128;
    // About a twenty-seventh of its width, which leaves which side of the
    // sleeve a colour came from and nothing of what it was a picture of.
    const BLUR: f32 = 4.7;
    const SATURATION: f32 = 1.35;
    const STRENGTH: f32 = 0.72;

    let small = image::imageops::resize(art, SIDE, SIDE, image::imageops::FilterType::Triangle);
    let mut soft = image::imageops::blur(&small, BLUR);
    for pixel in soft.pixels_mut() {
        let [r, g, b, a] = pixel.0.map(f32::from);
        // Blurring averages colours, and the average of a sleeve is mud. Some
        // of what that took out is put back.
        let gray = 0.213 * r + 0.715 * g + 0.072 * b;
        let through = STRENGTH * a / 255.0;
        let mixed = |channel: f32, ground: u8| {
            let vivid = (gray + (channel - gray) * SATURATION).clamp(0.0, 255.0);
            (vivid * through + f32::from(ground) * (1.0 - through)).round() as u8
        };
        pixel.0 = [mixed(r, GROUND.r()), mixed(g, GROUND.g()), mixed(b, GROUND.b()), 255];
    }
    pixels(&soft)
}

/// The size of a list's picture of the music: two pixels to a point at the
/// widest its column gets, which is what a sharp screen has.
const MUSIC: [usize; 2] = [432, 48];

/// The music from end to end, one bar to a column, standing on the bottom edge.
fn music(bands: &[u8]) -> Option<ColorImage> {
    let [width, height] = MUSIC;
    let levels = rolling::across_the_record(bands, width);
    if levels.is_empty() {
        return None;
    }
    let mut image = ColorImage::filled(MUSIC, Color32::TRANSPARENT);
    for (x, bands) in levels.into_iter().enumerate() {
        for (level, color) in rolling::layered(bands) {
            let tall = level * height as f32;
            let whole = (tall as usize).min(height);
            for y in height - whole..height {
                image[(x, y)] = color;
            }
            // The row the bar stops partway up, as much as it covers of it.
            // Two pixels in a point is not enough to hide a staircase.
            if whole < height {
                let under = image[(x, height - whole - 1)];
                image[(x, height - whole - 1)] = over(color, tall.fract(), under);
            }
        }
    }
    Some(image)
}

/// A colour covering part of a pixel, over what is already in it.
fn over(color: Color32, covers: f32, under: Color32) -> Color32 {
    let blend =
        |new: u8, old: u8| (f32::from(new) * covers + f32::from(old) * (1.0 - covers)) as u8;
    Color32::from_rgba_premultiplied(
        blend(color.r(), under.r()),
        blend(color.g(), under.g()),
        blend(color.b(), under.b()),
        blend(color.a(), under.a()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wave::rolling::LAYERS;

    #[test]
    fn a_preview_ignores_incomplete_samples_and_keeps_quiet_passages() {
        assert!(music(&[0, 0]).is_none());
        // Silence, then a loud column of nothing but lows, then two stray bytes.
        let image = music(&[0, 0, 0, 127, 0, 0, 255, 1]).unwrap();
        let (width, height) = (MUSIC[0], MUSIC[1]);
        assert_eq!(image[(0, height - 1)], Color32::TRANSPARENT);
        assert_eq!(image[(width - 1, height - 1)], LAYERS[0]);
        assert_eq!(image[(width - 1, 0)], LAYERS[0]);
    }

    #[test]
    fn a_backdrop_has_the_colour_of_the_sleeve_and_is_never_bright() {
        let red = image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 20, 20, 255]));
        let made = backdrop(&red);
        let middle = made[(64, 64)];
        assert!(middle.r() > 120 && middle.g() < 20 && middle.b() < 20, "{middle:?}");

        // A white sleeve is the worst there is to read white words on, and
        // what shades it further is worked out from this.
        let white = image::RgbaImage::from_pixel(64, 64, image::Rgba([255; 4]));
        assert!(backdrop(&white)[(64, 64)].r() < 190);
    }

    #[test]
    fn a_sleeve_with_nothing_in_it_leaves_the_ground_showing() {
        let clear = image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 255, 255, 0]));
        assert_eq!(backdrop(&clear)[(3, 3)], GROUND);
    }
}
