//! Small, read-only images for visible rows. The worker only touches local
//! artwork and existing waveform caches. Scrolling never starts an analysis.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, OnceLock};

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureId, TextureOptions};

use crate::{library::Track, said::Stamp};

#[derive(Default)]
pub(super) struct Previews {
    entries: HashMap<u32, Entry>,
    worker: Option<mpsc::SyncSender<Request>>,
}

struct Entry {
    path: PathBuf,
    stamp: Option<Stamp>,
    seen: u64,
    // Replacing an entry also discards any late result for its previous file.
    images: Arc<OnceLock<Images>>,
}

struct Images {
    cover: Option<TextureHandle>,
    wave: Option<TextureHandle>,
}

struct Request {
    ctx: Context,
    id: u32,
    path: PathBuf,
    images: Arc<OnceLock<Images>>,
}

impl Previews {
    pub(super) fn forget(&mut self, id: u32) {
        self.entries.remove(&id);
    }

    pub(super) fn get(
        &mut self,
        ctx: &Context,
        track: &Track,
    ) -> (Option<TextureId>, Option<TextureId>) {
        if track.path.as_os_str().is_empty() {
            return (None, None);
        }
        let stamp = track.file_said.as_ref().filter(|s| s.path == track.path).map(|s| s.stamp);
        let seen = ctx.cumulative_frame_nr();
        if let Some(entry) = self.entries.get_mut(&track.id) {
            if entry.path == track.path && entry.stamp == stamp {
                entry.seen = seen;
                return ids(entry);
            }
        }
        if self.entries.len() >= 192 {
            if let Some((&old, _)) = self.entries.iter().min_by_key(|(_, e)| e.seen) {
                self.forget(old);
            }
        }
        let entry = Entry { path: track.path.clone(), stamp, seen, images: Arc::default() };
        let request = Request {
            ctx: ctx.clone(),
            id: track.id,
            path: track.path.clone(),
            images: entry.images.clone(),
        };
        if cfg!(feature = "screenshot") && std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
            request.load();
        } else {
            if self.worker.is_none() {
                let (send, recv) = mpsc::sync_channel::<Request>(24);
                let started =
                    std::thread::Builder::new().name("browser previews".into()).spawn(move || {
                        while let Ok(request) = recv.recv() {
                            request.load();
                        }
                    });
                if started.is_err() {
                    return (None, None);
                }
                self.worker = Some(send);
            }
            // A fast scroll can fill the queue. Retry on the next repaint.
            if self.worker.as_ref().unwrap().try_send(request).is_err() {
                return (None, None);
            }
        }
        let result = ids(&entry);
        self.entries.insert(track.id, entry);
        result
    }
}

fn ids(entry: &Entry) -> (Option<TextureId>, Option<TextureId>) {
    let Some(images) = entry.images.get() else { return (None, None) };
    (images.cover.as_ref().map(TextureHandle::id), images.wave.as_ref().map(TextureHandle::id))
}

impl Request {
    fn load(self) {
        let wave = crate::library::cached_waveform(self.id, std::slice::from_ref(&self.path))
            .as_deref()
            .and_then(waveform)
            .map(|img| self.ctx.load_texture("track preview", img, TextureOptions::LINEAR));
        let cover = cover(&self.path)
            .map(|img| self.ctx.load_texture("track cover", img, TextureOptions::LINEAR));
        let _ = self.images.set(Images { cover, wave });
        self.ctx.request_repaint();
    }
}

fn cover(path: &Path) -> Option<ColorImage> {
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
    let image = decoder.decode().ok()?.thumbnail(64, 64).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        &image,
    ))
}

fn waveform(bands: &[u8]) -> Option<ColorImage> {
    use booth_cli::export::waveform::loudness;
    const W: usize = 400;
    const H: usize = 48;
    let (samples, _) = bands.as_chunks::<3>();
    let count = samples.len();
    if count == 0 {
        return None;
    }
    let mut image = ColorImage::filled([W, H], Color32::TRANSPARENT);
    let colors = [
        Color32::from_rgb(54, 110, 221),
        Color32::from_rgb(238, 161, 63),
        Color32::from_rgb(255, 235, 208),
    ];
    // Keep the deck's frequency weighting. Taking the maximum of each
    // cumulative layer preserves a short kick without hiding the mids.
    let mut layers = [[0.0_f32; 3]; W];
    let mut peak = 1.0_f32;
    for (x, heights) in layers.iter_mut().enumerate() {
        let start = x * count / W;
        let end = ((x + 1) * count / W).max(start + 1);
        for sample in &samples[start..end] {
            let (low, mid, high) = (sample[0] as f32, sample[1] as f32, sample[2] as f32);
            heights[0] = heights[0].max(loudness(low, mid, high));
            heights[1] = heights[1].max(loudness(0.0, mid, high));
            heights[2] = heights[2].max(loudness(0.0, 0.0, high));
        }
        peak = peak.max(heights[0]);
    }
    for (x, heights) in layers.into_iter().enumerate() {
        for (level, color) in heights.into_iter().zip(colors) {
            let height = ((H as f32 * level / peak).round() as usize).min(H);
            for y in H - height..H {
                image[(x, y)] = color;
            }
        }
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_preview_ignores_incomplete_samples_and_keeps_quiet_passages() {
        assert!(waveform(&[0, 0]).is_none());
        let image = waveform(&[0, 0, 0, 127, 15, 0, 255]).unwrap();
        assert_eq!(image[(0, 47)], Color32::TRANSPARENT);
        assert_eq!(image[(399, 0)], Color32::from_rgb(54, 110, 221));
        assert_ne!(image[(399, 47)], image[(399, 0)]);
    }
}
