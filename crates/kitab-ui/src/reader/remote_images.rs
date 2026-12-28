// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pictures a Markdown file shows from the web (GitHub #241). Nothing is
//! asked for until the reader allows it: for one file with Load pictures on
//! a blocked one, or for every file in Settings › Reading. Only pictures
//! about to be drawn are fetched, a few at a time. They are kept in memory
//! while the tab is open, not on disk.

use super::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// Pictures fetched at once.
const AT_ONCE: usize = 4;
/// Pictures kept, in bytes: past this, those out of sight go.
const KEEP_BYTES: usize = 96 << 20;
/// A picture is kept no larger than this (~2000 × 1500).
const MAX_PIXELS: u64 = 3_000_000;
/// An animation's frames, in bytes: a longer one shows its first frame.
const MAX_ANIMATION: usize = 48 << 20;

pub(super) enum Picture {
    Loading,
    Ready {
        image: Arc<RenderImage>,
        /// Its own size, in CSS pixels.
        w: f32,
        h: f32,
        bytes: usize,
    },
    Failed,
}

#[derive(Default)]
pub(super) struct RemotePictures {
    /// Load pictures was pressed: this file's are allowed while its tab
    /// is open.
    pub allowed: bool,
    /// By address, with the frame each was last drawn in.
    map: HashMap<String, (Picture, Cell<u64>)>,
    /// Drawn and not asked for yet.
    wanted: RefCell<Vec<String>>,
    /// Counts the reader's frames.
    pub frame: u64,
}

impl RemotePictures {
    /// The picture at `src`, which is being drawn: asked for after the
    /// frame when it's new.
    pub(super) fn picture(&self, src: &str) -> &Picture {
        match self.map.get(src) {
            Some((p, seen)) => {
                seen.set(self.frame);
                p
            }
            None => {
                let mut wanted = self.wanted.borrow_mut();
                if !wanted.iter().any(|w| w == src) {
                    wanted.push(src.to_string());
                }
                &Picture::Loading
            }
        }
    }

    /// Ask for a picture that didn't come again.
    pub(super) fn retry(&mut self, src: &str) {
        if matches!(self.map.get(src), Some((Picture::Failed, _))) {
            self.map.remove(src);
        }
    }

    /// What to fetch now, at most [`AT_ONCE`] at a time. The rest are
    /// wanted again when they are next drawn.
    fn take_wanted(&mut self) -> Vec<String> {
        let loading = self
            .map
            .values()
            .filter(|(p, _)| matches!(p, Picture::Loading))
            .count();
        let mut wanted = std::mem::take(&mut *self.wanted.borrow_mut());
        wanted.truncate(AT_ONCE.saturating_sub(loading));
        for src in &wanted {
            let entry = (Picture::Loading, Cell::new(self.frame));
            self.map.insert(src.clone(), entry);
        }
        wanted
    }

    /// `src` came, or didn't. Pictures out of sight make room for it: their
    /// images go into `out`, for `Window::drop_image`.
    fn arrived(&mut self, src: String, picture: Picture, out: &mut Vec<Arc<RenderImage>>) {
        self.map.insert(src, (picture, Cell::new(self.frame)));
        let size = |p: &Picture| match p {
            Picture::Ready { bytes, .. } => *bytes,
            _ => 0,
        };
        let mut total: usize = self.map.values().map(|(p, _)| size(p)).sum();
        while total > KEEP_BYTES {
            // Never one in the last frame: it would be fetched again at once.
            let oldest = self
                .map
                .iter()
                .filter(|(_, (p, seen))| size(p) > 0 && seen.get() < self.frame)
                .min_by_key(|(_, (_, seen))| seen.get())
                .map(|(k, _)| k.clone());
            let Some((Picture::Ready { image, bytes, .. }, _)) =
                oldest.and_then(|k| self.map.remove(&k))
            else {
                break;
            };
            total -= bytes;
            out.push(image);
        }
    }

    /// Let go of every picture; they go into `out`, for `Window::drop_image`.
    pub(super) fn release_into(&mut self, out: &mut Vec<Arc<RenderImage>>) {
        out.extend(self.map.drain().filter_map(|(_, (p, _))| match p {
            Picture::Ready { image, .. } => Some(image),
            _ => None,
        }));
        self.wanted.borrow_mut().clear();
    }
}

impl Reader {
    /// Fetch the pictures the blocks just drawn want.
    pub(super) fn load_wanted_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(md) = self.md.as_mut() else { return };
        for src in md.remote.take_wanted() {
            let address = src.clone();
            cx.spawn(async move |this, cx| {
                let picture = cx
                    .background_spawn(async move {
                        kitab_os::web_image::fetch(&address)
                            .and_then(|bytes| decode(&bytes))
                            .unwrap_or(Picture::Failed)
                    })
                    .await;
                let _ = this.update(cx, |r, cx| {
                    let Some(md) = r.md.as_mut() else { return };
                    md.remote.arrived(src, picture, &mut r.preview_released);
                    // Draws it, and asks for the next ones.
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Load pictures, on a blocked one: this file's are allowed until its
    /// tab closes.
    pub(super) fn allow_pictures(&mut self, cx: &mut Context<Self>) {
        if let Some(md) = self.md.as_mut() {
            md.remote.allowed = true;
            cx.notify();
        }
    }
}

/// A fetched picture's bytes, ready to draw.
fn decode(bytes: &[u8]) -> Option<Picture> {
    if let Ok(format) = image::guess_format(bytes) {
        return raster(bytes, format);
    }
    let svg = std::str::from_utf8(bytes).ok()?;
    if !svg.contains("<svg") {
        return None;
    }
    let (px, w, h, lw, lh) = mermaid::draw_svg(svg).ok()?;
    let bytes = px.len();
    let image = RenderImage::new([Frame::new(RgbaImage::from_raw(w, h, px)?)]);
    Some(Picture::Ready {
        image: Arc::new(image),
        w: lw,
        h: lh,
        bytes,
    })
}

fn raster(bytes: &[u8], format: image::ImageFormat) -> Option<Picture> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(256 << 20);
    if format == image::ImageFormat::Gif
        && let Some(p) = animation(bytes, &limits)
    {
        return Some(p);
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    reader.limits(limits);
    let full = reader.decode().ok()?;
    let (w, h) = (full.width(), full.height());
    if w == 0 || h == 0 {
        return None;
    }
    let pixels = u64::from(w) * u64::from(h);
    let full = if pixels > MAX_PIXELS {
        let s = (MAX_PIXELS as f64 / pixels as f64).sqrt();
        let side = |v: u32| ((f64::from(v) * s) as u32).max(1);
        full.thumbnail_exact(side(w), side(h))
    } else {
        full
    };
    let mut buffer = full.into_rgba8();
    to_bgra(&mut buffer);
    let bytes = buffer.len();
    Some(Picture::Ready {
        image: Arc::new(RenderImage::new([Frame::new(buffer)])),
        w: w as f32,
        h: h as f32,
        bytes,
    })
}

/// A GIF of more than one frame, when all of them are small enough to keep.
fn animation(bytes: &[u8], limits: &image::Limits) -> Option<Picture> {
    use image::{AnimationDecoder, ImageDecoder};
    let mut gif = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    gif.set_limits(limits.clone()).ok()?;
    let (w, h) = gif.dimensions();
    let mut frames = Vec::new();
    let mut total = 0;
    for frame in gif.into_frames() {
        let mut frame = frame.ok()?;
        to_bgra(frame.buffer_mut());
        total += frame.buffer().len();
        if total > MAX_ANIMATION {
            return None;
        }
        frames.push(frame);
    }
    (frames.len() > 1).then(|| Picture::Ready {
        image: Arc::new(RenderImage::new(frames)),
        w: w as f32,
        h: h as f32,
        bytes: total,
    })
}

/// GPUI images are BGRA.
fn to_bgra(buffer: &mut RgbaImage) {
    for p in buffer.pixels_mut() {
        p.0.swap(0, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("encodes");
        out.into_inner()
    }

    fn ready(bytes: usize) -> Picture {
        Picture::Ready {
            image: Arc::new(RenderImage::new([Frame::new(RgbaImage::new(1, 1))])),
            w: 1.0,
            h: 1.0,
            bytes,
        }
    }

    #[test]
    fn pictures_are_read_and_large_ones_kept_smaller() {
        let Some(Picture::Ready { image, w, h, .. }) = decode(&png(4, 2)) else {
            panic!("a PNG")
        };
        assert_eq!((w, h), (4.0, 2.0));
        assert_eq!(
            &image.as_bytes(0).expect("pixels")[..4],
            [50, 100, 200, 255]
        );

        let Some(Picture::Ready { w, h, bytes, .. }) = decode(&png(4000, 2000)) else {
            panic!("a large PNG")
        };
        assert_eq!((w, h), (4000.0, 2000.0), "drawn at its own size");
        assert!(bytes as u64 <= MAX_PIXELS * 4);

        let badge = br#"<svg xmlns="http://www.w3.org/2000/svg" width="90" height="20"><rect width="90" height="20" fill="red"/></svg>"#;
        let Some(Picture::Ready { w, h, .. }) = decode(badge) else {
            panic!("an SVG")
        };
        assert_eq!((w, h), (90.0, 20.0));

        // A page saying the picture is gone, and a cut-off picture.
        assert!(decode(b"<!doctype html><title>Not found</title>").is_none());
        assert!(decode(&png(40, 40)[..60]).is_none());
    }

    /// A few at a time; the rest are asked for as they are drawn again.
    #[test]
    fn only_a_few_are_fetched_at_once() {
        let mut r = RemotePictures::default();
        let draw = |r: &RemotePictures| {
            for i in 0..6 {
                r.picture(&format!("https://a.org/{i}"));
            }
        };
        draw(&r);
        draw(&r);
        assert_eq!(r.take_wanted().len(), AT_ONCE);
        draw(&r);
        assert!(r.take_wanted().is_empty(), "all places taken");
        let mut out = Vec::new();
        r.arrived("https://a.org/0".into(), Picture::Failed, &mut out);
        draw(&r);
        assert_eq!(r.take_wanted(), ["https://a.org/4"]);
        // One that failed isn't asked for again by itself.
        draw(&r);
        assert!(r.take_wanted().is_empty());
        r.retry("https://a.org/0");
        assert!(!r.map.contains_key("https://a.org/0"));
    }

    /// Past the limit, pictures out of sight go; those in the last frame stay.
    #[test]
    fn pictures_in_sight_are_never_let_go() {
        let mut r = RemotePictures::default();
        let mut out = Vec::new();
        r.arrived("old".into(), ready(KEEP_BYTES / 2), &mut out);
        r.frame = 1;
        r.arrived("a".into(), ready(KEEP_BYTES / 2), &mut out);
        r.arrived("b".into(), ready(KEEP_BYTES / 2), &mut out);
        assert_eq!(out.len(), 1, "the old one");
        r.arrived("c".into(), ready(KEEP_BYTES), &mut out);
        assert_eq!(out.len(), 1, "all in sight");
        assert!(!r.map.contains_key("old"));
    }
}
