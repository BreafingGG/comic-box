//! Grayscale shrinking and the background mask.

use image::DynamicImage;

/// How far a pixel may be from the paper tone and still count as paper.
const TOLERANCE: i32 = 28;
/// Share of the page border that must be paper for the page to be analysed.
const MIN_BORDER_SHARE: f32 = 0.4;

pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// Grayscale copy with the long side at most `side`, area averaged so thin
/// panel borders survive. Transparency is composited onto white.
pub fn shrink_gray(img: &DynamicImage, side: u32) -> Gray {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let long = w.max(h).max(1);
    let (tw, th) = if long > side as usize {
        let s = side as usize;
        ((w * s / long).max(1), (h * s / long).max(1))
    } else {
        (w, h)
    };
    let owned;
    let (raw, channels): (&[u8], usize) = match img {
        DynamicImage::ImageLuma8(i) => (i.as_raw(), 1),
        DynamicImage::ImageRgb8(i) => (i.as_raw(), 3),
        DynamicImage::ImageRgba8(i) => (i.as_raw(), 4),
        other => {
            owned = other.to_rgba8();
            (owned.as_raw(), 4)
        }
    };

    let mut px = vec![255u8; tw * th];
    if w == 0 || h == 0 {
        return Gray { w: tw, h: th, px };
    }
    let column: Vec<usize> = (0..w).map(|x| x * tw / w).collect();
    let mut sum = vec![0u64; tw];
    let mut count = vec![0u64; tw];
    let mut row = 0;
    for (y, line) in raw.chunks_exact(w * channels).take(h).enumerate() {
        let target = y * th / h;
        if target != row {
            flush(&mut px[row * tw..(row + 1) * tw], &mut sum, &mut count);
            row = target;
        }
        for (x, p) in line.chunks_exact(channels).enumerate() {
            let luma = if channels == 1 {
                p[0] as u32
            } else {
                (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8
            };
            let v = if channels == 4 {
                let a = p[3] as u32;
                (luma * a + 255 * (255 - a)) / 255
            } else {
                luma
            };
            sum[column[x]] += v as u64;
            count[column[x]] += 1;
        }
    }
    flush(&mut px[row * tw..(row + 1) * tw], &mut sum, &mut count);
    Gray { w: tw, h: th, px }
}

fn flush(out: &mut [u8], sum: &mut [u64], count: &mut [u64]) {
    for ((o, s), c) in out.iter_mut().zip(sum).zip(count) {
        *o = (*s / (*c).max(1)) as u8;
        *s = 0;
        *c = 0;
    }
}

/// Which pixels are gutter/margin paper connected to the page edge.
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub bg: Vec<bool>,
}

impl Mask {
    /// `None` when the page is too small or has no consistent border tone.
    pub fn from_page(g: &Gray) -> Option<Mask> {
        let (w, h) = (g.w, g.h);
        if w < 100 || h < 100 {
            return None;
        }
        let tone = paper_tone(g)?;
        let paper = |i: usize| (g.px[i] as i32 - tone).abs() <= TOLERANCE;

        let mut bg = vec![false; w * h];
        let mut stack: Vec<usize> = Vec::new();
        let visit = |i: usize, bg: &mut Vec<bool>, stack: &mut Vec<usize>| {
            if !bg[i] && paper(i) {
                bg[i] = true;
                stack.push(i);
            }
        };
        for x in 0..w {
            visit(x, &mut bg, &mut stack);
            visit((h - 1) * w + x, &mut bg, &mut stack);
        }
        for y in 0..h {
            visit(y * w, &mut bg, &mut stack);
            visit(y * w + w - 1, &mut bg, &mut stack);
        }
        // 4-connected, so paper cannot leak through a diagonal 1px border.
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            if x > 0 {
                visit(i - 1, &mut bg, &mut stack);
            }
            if x + 1 < w {
                visit(i + 1, &mut bg, &mut stack);
            }
            if y > 0 {
                visit(i - w, &mut bg, &mut stack);
            }
            if y + 1 < h {
                visit(i + w, &mut bg, &mut stack);
            }
        }
        Some(Mask { w, h, bg })
    }
}

/// The most common tone in a thin band along the page edges.
fn paper_tone(g: &Gray) -> Option<i32> {
    let (w, h) = (g.w, g.h);
    let band = (w.min(h) / 80).max(2);
    let mut hist = [0u32; 256];
    let mut total = 0u32;
    for y in 0..h {
        for x in 0..w {
            if x < band || y < band || x >= w - band || y >= h - band {
                hist[g.px[y * w + x] as usize] += 1;
                total += 1;
            }
        }
    }
    let window = |c: i32, r: i32| -> u32 {
        (c - r..=c + r)
            .filter(|v| (0..256).contains(v))
            .map(|v| hist[v as usize])
            .sum()
    };
    let peak = (0..256).max_by_key(|&c| window(c, 10))?;
    // Centre on the mean of the cluster, not on the edge of the best window.
    let (mut sum, mut n) = (0u64, 0u64);
    for v in (peak - 10).max(0)..=(peak + 10).min(255) {
        sum += v as u64 * hist[v as usize] as u64;
        n += hist[v as usize] as u64;
    }
    let tone = (sum / n.max(1)) as i32;
    (window(tone, TOLERANCE) as f32 >= total as f32 * MIN_BORDER_SHARE).then_some(tone)
}
