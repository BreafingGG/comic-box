//! Second way to find panels, for pages without a margin: art that runs off the page, black pages, thin
//! black gutters, panels laid over a painting. It looks for straight black or white lines, or straight panel
//! outlines, right across the page, cuts there, and repeats inside each piece.

use crate::layout::Bx;
use crate::raster::Gray;

const DARK: u8 = 38;
const LIGHT: u8 = 222;
/// Share of a line that must be one tone; the rest may be a speech bubble crossing it.
const LINE: f32 = 0.86;
/// The art next to a gutter must be at least this much less that tone than the gutter is.
const STEP: f32 = 0.22;
/// Lines this plain at the edge of a piece are margin.
const MARGIN: f32 = 0.993;
/// Share of a line that must be a sudden change of brightness to count as an outline, and by how much it must
/// stand out from the lines around it.
const OUTLINE: f32 = 0.62;
const STANDS_OUT: f32 = 0.35;
/// Short lines turn up in ordinary drawing, so the shorter the line, the more complete it must be.
const SHORT_EXTRA: f32 = 0.24;
/// A short line on its own, without the next panel's outline beside it, must be nearly perfect.
const ALONE: f32 = 0.93;
const JUMP: u8 = 28;
const MIN_SIDE: f32 = 0.09;
const MIN_AREA: f32 = 0.02;
const MAX_PANELS: usize = 16;

/// Running totals of one tone, so any stretch of a line can be counted at once.
struct Sums {
    w: usize,
    s: Vec<u32>,
}

impl Sums {
    fn new(g: &Gray, is: impl Fn(usize, usize) -> bool) -> Sums {
        let w = g.w + 1;
        let mut s = vec![0u32; w * (g.h + 1)];
        for y in 0..g.h {
            let mut row = 0;
            for x in 0..g.w {
                row += is(x, y) as u32;
                s[(y + 1) * w + x + 1] = s[y * w + x + 1] + row;
            }
        }
        Sums { w, s }
    }
    /// Share of the tone on one row (or column) of the box.
    fn line(&self, b: &Bx, at: usize, rows: bool) -> f32 {
        let (x0, y0, x1, y1) = if rows { (b.x0, at, b.x1, at + 1) } else { (at, b.y0, at + 1, b.y1) };
        let p = |x: usize, y: usize| self.s[y * self.w + x];
        let n = (p(x1, y1) + p(x0, y0) - p(x0, y1) - p(x1, y0)) as f32;
        n / ((x1 - x0) * (y1 - y0)).max(1) as f32
    }
}

struct Page<'a> {
    g: &'a Gray,
    tones: [Sums; 2],
    /// Outlines running across, and outlines running down.
    outlines: [Sums; 2],
}

/// Panels on the whole page, or, given boxes that are already known, those boxes with any large one that is
/// really several panels cut up.
pub fn find(g: &Gray, known: Option<Vec<Bx>>) -> Option<Vec<Bx>> {
    let at = |x: usize, y: usize| g.px[y * g.w + x];
    // Hand-drawn outlines wander by a pixel or two, so a change nearby counts too.
    let across = |x: usize, y: usize| (y.saturating_sub(1)..=y + 1).any(|y| y >= 2 && y + 2 < g.h && at(x, y - 2).abs_diff(at(x, y + 2)) > JUMP);
    let down = |x: usize, y: usize| (x.saturating_sub(1)..=x + 1).any(|x| x >= 2 && x + 2 < g.w && at(x - 2, y).abs_diff(at(x + 2, y)) > JUMP);
    let page = Page {
        g,
        tones: [Sums::new(g, |x, y| at(x, y) <= DARK), Sums::new(g, |x, y| at(x, y) >= LIGHT)],
        outlines: [Sums::new(g, across), Sums::new(g, down)],
    };
    let mut out = Vec::new();
    match known {
        Some(boxes) => {
            for b in &boxes {
                let share = ((b.x1 - b.x0) * (b.y1 - b.y0)) as f32 / (g.w * g.h) as f32;
                if share > 0.35 { page.split(*b, 0, &mut out) } else { out.push(*b) }
            }
            if out.len() > MAX_PANELS {
                return Some(boxes);
            }
        }
        None => page.split(page.trim(Bx { x0: 0, y0: 0, x1: g.w, y1: g.h })?, 0, &mut out),
    }
    (2..=MAX_PANELS).contains(&out.len()).then_some(out)
}

impl Page<'_> {
    fn big_enough(&self, b: &Bx) -> bool {
        let (w, h) = ((b.x1 - b.x0) as f32 / self.g.w as f32, (b.y1 - b.y0) as f32 / self.g.h as f32);
        w >= MIN_SIDE && h >= MIN_SIDE && w * h >= MIN_AREA
    }

    /// Drops plain black or white strips from the edges of a piece.
    fn trim(&self, mut b: Bx) -> Option<Bx> {
        loop {
            if b.x0 + 8 >= b.x1 || b.y0 + 8 >= b.y1 {
                return None;
            }
            let plain = |at: usize, rows: bool| self.tones.iter().any(|t| t.line(&b, at, rows) >= MARGIN);
            let (top, bottom) = (plain(b.y0, true), plain(b.y1 - 1, true));
            let (left, right) = (plain(b.x0, false), plain(b.x1 - 1, false));
            if !(top || bottom || left || right) {
                return Some(b);
            }
            b.y0 += top as usize;
            b.y1 -= bottom as usize;
            b.x0 += left as usize;
            b.x1 -= right as usize;
        }
    }

    fn split(&self, b: Bx, depth: u32, out: &mut Vec<Bx>) {
        if depth < 8 && out.len() <= MAX_PANELS {
            if let Some((first, second)) = self.best_cut(&b) {
                self.split(first, depth + 1, out);
                self.split(second, depth + 1, out);
                return;
            }
        }
        out.push(b);
    }

    fn best_cut(&self, b: &Bx) -> Option<(Bx, Bx)> {
        let mut best: Option<(f32, Bx, Bx)> = None;
        for tone in &self.tones {
            for rows in [true, false] {
                let (from, to) = if rows { (b.y0, b.y1) } else { (b.x0, b.x1) };
                let share: Vec<f32> = (from..to).map(|at| tone.line(b, at, rows)).collect();
                let mut i = 0;
                while i < share.len() {
                    if share[i] < LINE {
                        i += 1;
                        continue;
                    }
                    let start = i;
                    while i < share.len() && share[i] >= LINE {
                        i += 1;
                    }
                    let peak = share[start..i].iter().copied().fold(0.0, f32::max);
                    let least = |r: &[f32]| r.iter().copied().fold(1.0, f32::min);
                    let near = (self.g.h / 200).max(4);
                    let before = least(&share[start.saturating_sub(near)..start]);
                    let after = least(&share[i..(i + near).min(share.len())]);
                    let step = peak - before.max(after);
                    if start == 0 || i == share.len() || step < STEP {
                        continue;
                    }
                    let (mut first, mut second) = (*b, *b);
                    if rows {
                        (first.y1, second.y0) = (from + start, from + i);
                    } else {
                        (first.x1, second.x0) = (from + start, from + i);
                    }
                    let (Some(first), Some(second)) = (self.trim(first), self.trim(second)) else { continue };
                    if !self.big_enough(&first) || !self.big_enough(&second) {
                        continue;
                    }
                    // Pages are mostly read in rows, so a row wins when it is about as clear.
                    let score = step + if rows { 0.15 } else { 0.0 };
                    if best.as_ref().is_none_or(|(s, ..)| score > *s) {
                        best = Some((score, first, second));
                    }
                }
            }
        }
        for rows in [true, false] {
            for (start, end, share) in self.outlines_in(b, rows) {
                let (mut first, mut second) = (*b, *b);
                if rows {
                    (first.y1, second.y0) = (start, end);
                } else {
                    (first.x1, second.x0) = (start, end);
                }
                let (Some(first), Some(second)) = (self.trim(first), self.trim(second)) else { continue };
                let score = share - 0.35 + if rows { 0.15 } else { 0.0 };
                if self.big_enough(&first) && self.big_enough(&second) && best.as_ref().is_none_or(|(s, ..)| score > *s) {
                    best = Some((score, first, second));
                }
            }
        }
        best.map(|(_, a, b)| (a, b))
    }

    /// Straight outlines right across a piece. The bottom of one panel and the top of the next are one cut.
    fn outlines_in(&self, b: &Bx, rows: bool) -> Vec<(usize, usize, f32)> {
        let (from, to, size) = if rows { (b.y0, b.y1, self.g.h) } else { (b.x0, b.x1, self.g.w) };
        let sums = &self.outlines[if rows { 0 } else { 1 }];
        let share: Vec<f32> = (from..to).map(|at| sums.line(b, at, rows)).collect();
        let long = if rows { (b.x1 - b.x0) as f32 / self.g.w as f32 } else { (b.y1 - b.y0) as f32 / self.g.h as f32 };
        let needed = OUTLINE + SHORT_EXTRA * (1.0 - long);
        let (around, gutter) = (14, size / 28);
        let mut found: Vec<(usize, usize, f32)> = Vec::new();
        for i in around..share.len().saturating_sub(around) {
            let quiet = |r: &[f32]| r.iter().copied().fold(1.0, f32::min);
            let level = quiet(&share[i - around..i]).max(quiet(&share[i + 1..=i + around]));
            if share[i] < needed || share[i] - level < STANDS_OUT {
                continue;
            }
            match found.last_mut() {
                Some(l) if from + i - l.1 <= gutter && from + i - l.0 <= 2 * gutter => (l.1, l.2) = (from + i, l.2.max(share[i])),
                _ => found.push((from + i, from + i, share[i])),
            }
        }
        found.retain(|&(s, e, share)| long > 0.7 || e - s >= 5 || share >= ALONE);
        found
    }
}
