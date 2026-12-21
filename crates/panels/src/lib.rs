//! Panel detection for guided view. See docs/CONTRACT.md.
//!
//! Pipeline: decode, shrink to grayscale, find the paper/gutter tone on the page
//! border, flood it in from the edges, box what is left, cut boxes that were
//! joined across a gutter, then order. When the result looks doubtful the answer
//! is empty and the reader shows the whole page.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use image::{DynamicImage, ImageReader, Limits};
use serde::Serialize;

mod cuts;
mod layout;
mod raster;

#[cfg(test)]
mod tests;

/// A panel, as fractions 0..1 of the page.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Longest side of the working image.
const WORK_SIDE: u32 = 900;
const CUT_SIDE: u32 = 1400;

/// Panels in reading order; empty when unsure or undecodable.
pub fn detect(image_bytes: &[u8], rtl: bool) -> Vec<Rect> {
    // Decoders are not guaranteed panic-free on damaged files.
    catch_unwind(AssertUnwindSafe(|| {
        decode(image_bytes).map(|img| detect_image(&img, rtl))
    }))
    .ok()
    .flatten()
    .unwrap_or_default()
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

fn detect_image(img: &DynamicImage, rtl: bool) -> Vec<Rect> {
    let gray = raster::shrink_gray(img, WORK_SIDE);
    // Gutters can be a hair wide on pages without margins, so the second look is closer.
    let fine = raster::shrink_gray(img, CUT_SIDE);
    let framed = raster::Mask::from_page(&gray).and_then(|mut m| layout::find_panels(&mut m));
    let known = framed.map(|boxes| boxes.iter().map(|b| b.scaled((gray.w, gray.h), (fine.w, fine.h))).collect());
    let Some(boxes) = cuts::find(&fine, known) else {
        return Vec::new();
    };
    let (pw, ph) = (fine.w, fine.h);
    let (w, h) = (pw as f32, ph as f32);
    const PAD: f32 = 0.005;
    layout::reading_order(boxes, rtl, pw, ph)
        .into_iter()
        .map(|b| {
            let x = (b.x0 as f32 / w - PAD).max(0.0);
            let y = (b.y0 as f32 / h - PAD).max(0.0);
            let x1 = (b.x1 as f32 / w + PAD).min(1.0);
            let y1 = (b.y1 as f32 / h + PAD).min(1.0);
            Rect {
                x,
                y,
                w: x1 - x,
                h: y1 - y,
            }
        })
        .collect()
}
