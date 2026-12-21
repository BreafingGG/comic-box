//! Image sniffing (type and size from the header) and JPEG thumbnails.

use std::io::{Cursor, Read};

use anyhow::{anyhow, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits, Rgb, RgbImage};

use crate::PageInfo;

pub fn mime(b: &[u8]) -> &'static str {
    if b.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if b.starts_with(b"GIF8") {
        "image/gif"
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "image/webp"
    } else if b.starts_with(b"BM") {
        "image/bmp"
    } else if b.len() >= 12 && &b[4..8] == b"ftyp" && (&b[8..12] == b"avif" || &b[8..12] == b"avis")
    {
        "image/avif"
    } else {
        "application/octet-stream"
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Probe {
    Size(u32, u32),
    NeedMore,
    Unknown,
}

impl Probe {
    pub fn info(&self) -> PageInfo {
        match *self {
            Probe::Size(width, height) => PageInfo { width, height },
            _ => PageInfo { width: 0, height: 0 },
        }
    }
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 2).map(|s| u32::from(u16::from_be_bytes([s[0], s[1]])))
}

fn le(b: &[u8], at: usize, n: usize) -> Option<u32> {
    b.get(at..at + n)
        .map(|s| s.iter().rev().fold(0, |v, &x| (v << 8) | u32::from(x)))
}

/// Size from the first bytes of an image. `NeedMore` when the header is further in.
pub fn probe(b: &[u8]) -> Probe {
    if b.len() < 32 {
        return Probe::NeedMore;
    }
    let size = match mime(b) {
        "image/jpeg" => return probe_jpeg(b),
        "image/png" => be16(b, 16).zip(be16(b, 18)).zip(be16(b, 20).zip(be16(b, 22))).map(
            |((wh, wl), (hh, hl))| ((wh << 16) | wl, (hh << 16) | hl),
        ),
        "image/gif" => le(b, 6, 2).zip(le(b, 8, 2)),
        "image/webp" => match b.get(12..16) {
            Some(b"VP8X") => le(b, 24, 3).zip(le(b, 27, 3)).map(|(w, h)| (w + 1, h + 1)),
            Some(b"VP8L") => le(b, 21, 4).map(|v| ((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1)),
            Some(b"VP8 ") => le(b, 26, 2)
                .zip(le(b, 28, 2))
                .map(|(w, h)| (w & 0x3fff, h & 0x3fff)),
            _ => None,
        },
        // Height is negative for top-down bitmaps.
        "image/bmp" => le(b, 18, 4)
            .zip(le(b, 22, 4))
            .map(|(w, h)| (w, (h as i32).unsigned_abs())),
        "image/avif" => {
            // The "ispe" box holds the size; the largest one is the full picture.
            return b
                .windows(4)
                .enumerate()
                .filter(|(_, w)| *w == b"ispe")
                .filter_map(|(i, _)| {
                    let w = (be16(b, i + 8)? << 16) | be16(b, i + 10)?;
                    let h = (be16(b, i + 12)? << 16) | be16(b, i + 14)?;
                    sane(w, h).then_some((w, h))
                })
                .max_by_key(|&(w, h)| u64::from(w) * u64::from(h))
                .map_or(Probe::NeedMore, |(w, h)| Probe::Size(w, h));
        }
        _ => None,
    };
    match size {
        Some((w, h)) if sane(w, h) => Probe::Size(w, h),
        _ => Probe::Unknown,
    }
}

fn sane(w: u32, h: u32) -> bool {
    (1..=100_000).contains(&w) && (1..=100_000).contains(&h)
}

fn probe_jpeg(b: &[u8]) -> Probe {
    let mut at = 2;
    loop {
        let Some(&[first, marker]) = b.get(at..at + 2) else {
            return Probe::NeedMore;
        };
        if first != 0xff {
            return Probe::Unknown;
        }
        match marker {
            0xff => at += 1,
            0x01 | 0xd0..=0xd8 => at += 2,
            0xd9 | 0xda => return Probe::Unknown,
            // Start-of-frame markers (not DHT, JPG or DAC).
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                return match (be16(b, at + 7), be16(b, at + 5)) {
                    (Some(w), Some(h)) if sane(w, h) => Probe::Size(w, h),
                    (Some(_), Some(_)) => Probe::Unknown,
                    _ => Probe::NeedMore,
                };
            }
            _ => match be16(b, at + 2) {
                Some(len) if len >= 2 => at += 2 + len as usize,
                Some(_) => return Probe::Unknown,
                None => return Probe::NeedMore,
            },
        }
    }
}

/// Reads only as much of `r` as the header needs.
pub fn probe_reader(r: &mut dyn Read) -> Probe {
    let mut buf = Vec::new();
    let mut step = 4096u64;
    loop {
        match (&mut *r).take(step).read_to_end(&mut buf) {
            Ok(0) | Err(_) => return Probe::Unknown,
            Ok(_) => {}
        }
        match probe(&buf) {
            Probe::NeedMore if buf.len() < 4 << 20 => step = buf.len() as u64 * 3,
            Probe::NeedMore => return Probe::Unknown,
            done => return done,
        }
    }
}

/// A JPEG of the picture, at most `max_height` tall. Never upscales.
pub fn jpeg(bytes: &[u8], max_height: u32) -> Result<Vec<u8>> {
    let fail = || anyhow!("This picture cannot be shown.");
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(30_000);
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let mut img = reader.decode().map_err(|_| fail())?;

    let (w, h) = (img.width().max(1), img.height().max(1));
    let height = h.min(max_height);
    let width = (u64::from(w) * u64::from(height) / u64::from(h)).clamp(1, u64::from(max_height) * 4) as u32;
    if (width, height) != (w, h) {
        // A cheap first pass down to twice the target, then a sharp final filter.
        if h > height * 3 {
            img = img.thumbnail_exact(width * 2, height * 2);
        }
        img = img.resize_exact(width, height, FilterType::CatmullRom);
    }

    let img = if img.color().has_alpha() {
        DynamicImage::ImageRgb8(on_white(&img))
    } else if img.color().has_color() {
        DynamicImage::ImageRgb8(img.into_rgb8())
    } else {
        DynamicImage::ImageLuma8(img.into_luma8())
    };
    let mut out = Vec::new();
    img.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 86))
        .map_err(|_| fail())?;
    Ok(out)
}

fn on_white(img: &DynamicImage) -> RgbImage {
    let src = img.to_rgba8();
    RgbImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src.get_pixel(x, y).0;
        let a = u32::from(p[3]);
        let mix = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8;
        Rgb([mix(p[0]), mix(p[1]), mix(p[2])])
    })
}
