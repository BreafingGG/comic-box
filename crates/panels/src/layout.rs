//! From background mask to panel boxes, their confidence and reading order.

use crate::raster::Mask;

/// Pixel box, `x1`/`y1` exclusive.
#[derive(Clone, Copy, Debug)]
pub struct Bx {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Bx {
    /// The same box on a page of another size.
    pub fn scaled(&self, from: (usize, usize), to: (usize, usize)) -> Bx {
        Bx { x0: self.x0 * to.0 / from.0, y0: self.y0 * to.1 / from.1, x1: self.x1 * to.0 / from.0, y1: self.y1 * to.1 / from.1 }
    }
    fn w(&self) -> usize {
        self.x1 - self.x0
    }
    fn h(&self) -> usize {
        self.y1 - self.y0
    }
    fn area(&self) -> usize {
        self.w() * self.h()
    }
    fn union(&self, o: &Bx) -> Bx {
        Bx {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
    /// Intersection as a share of the smaller box.
    fn overlap(&self, o: &Bx) -> f32 {
        let iw = self.x1.min(o.x1).saturating_sub(self.x0.max(o.x0));
        let ih = self.y1.min(o.y1).saturating_sub(self.y0.max(o.y0));
        (iw * ih) as f32 / self.area().min(o.area()).max(1) as f32
    }
}

const MIN_PANELS: usize = 2;
const MAX_PANELS: usize = 16;
/// Smallest panel: each side and the area, as shares of the page.
const MIN_SIDE: f32 = 0.08;
const MIN_AREA: f32 = 0.015;
/// Boxes overlapping more than this are one panel (bubbles, inner fragments).
const MERGE_OVERLAP: f32 = 0.6;
/// Any remaining overlap above this makes the page doubtful.
const MAX_OVERLAP: f32 = 0.2;
/// A panel box must be this full of non-paper pixels.
const MIN_FILL: f32 = 0.82;
/// Panels must hold this share of all non-paper pixels.
const MIN_COVERAGE: f32 = 0.85;
/// A line with paper at both ends and at least this much paper overall counts as
/// gutter, even though a bubble crosses it.
const GUTTER_EMPTY: f32 = 0.55;
/// A region with this share of its pixels in the outermost strip of the page is
/// a scan artefact, not art.
const EDGE_ONLY: f32 = 0.95;

fn big_enough(b: &Bx, m: &Mask) -> bool {
    b.w() as f32 >= m.w as f32 * MIN_SIDE
        && b.h() as f32 >= m.h as f32 * MIN_SIDE
        && b.area() as f32 >= (m.w * m.h) as f32 * MIN_AREA
}

/// Panel boxes, or `None` when the page cannot be trusted.
pub fn find_panels(m: &mut Mask) -> Option<Vec<Bx>> {
    let mut boxes = Vec::new();
    for b in components(m) {
        if big_enough(&b, m) {
            xy_cut(m, b, 0, &mut boxes);
        }
        if boxes.len() > 4 * MAX_PANELS {
            return None;
        }
    }
    merge(&mut boxes);

    if !(MIN_PANELS..=MAX_PANELS).contains(&boxes.len()) {
        return None;
    }
    for (i, a) in boxes.iter().enumerate() {
        if (ink(m, a) as f32) < a.area() as f32 * MIN_FILL {
            return None;
        }
        if boxes[i + 1..].iter().any(|b| a.overlap(b) > MAX_OVERLAP) {
            return None;
        }
    }
    let total = m.bg.iter().filter(|&&bg| !bg).count();
    let mut covered = vec![false; m.w * m.h];
    for b in &boxes {
        for y in b.y0..b.y1 {
            covered[y * m.w + b.x0..y * m.w + b.x1].fill(true);
        }
    }
    let inside = covered.iter().zip(&m.bg).filter(|(c, bg)| **c && !**bg).count();
    (inside as f32 >= total as f32 * MIN_COVERAGE).then_some(boxes)
}

fn ink(m: &Mask, b: &Bx) -> usize {
    (b.y0..b.y1)
        .map(|y| {
            m.bg[y * m.w + b.x0..y * m.w + b.x1]
                .iter()
                .filter(|&&bg| !bg)
                .count()
        })
        .sum()
}

/// Bounding boxes of the 8-connected non-paper regions. Regions confined to the
/// page edge (scan shadows, page stacks, spine creases) are erased from the mask
/// so they neither become boxes nor count as art.
fn components(m: &mut Mask) -> Vec<Bx> {
    let (w, h) = (m.w, m.h);
    let mut seen = m.bg.clone();
    let mut stack = Vec::new();
    let mut out = Vec::new();
    let mut pixels = Vec::new();
    let edge = w.min(h) / 40;
    let outer = |i: usize| {
        let (x, y) = (i % w, i / w);
        x < edge || y < edge || x + edge >= w || y + edge >= h
    };
    for start in 0..w * h {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut b = Bx {
            x0: w,
            y0: h,
            x1: 0,
            y1: 0,
        };
        pixels.clear();
        while let Some(i) = stack.pop() {
            pixels.push(i);
            let (x, y) = (i % w, i / w);
            b.x0 = b.x0.min(x);
            b.y0 = b.y0.min(y);
            b.x1 = b.x1.max(x + 1);
            b.y1 = b.y1.max(y + 1);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let j = ny * w + nx;
                    if !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        let outside = pixels.iter().filter(|&&i| outer(i)).count();
        if outside as f32 >= pixels.len() as f32 * EDGE_ONLY {
            for &i in &pixels {
                m.bg[i] = true;
            }
        } else {
            out.push(b);
        }
    }
    out
}

/// Shrinks a box to its non-paper content.
fn tighten(m: &Mask, b: Bx) -> Option<Bx> {
    let mut t = Bx {
        x0: b.x1,
        y0: b.y1,
        x1: b.x0,
        y1: b.y0,
    };
    for y in b.y0..b.y1 {
        for x in b.x0..b.x1 {
            if !m.bg[y * m.w + x] {
                t.x0 = t.x0.min(x);
                t.y0 = t.y0.min(y);
                t.x1 = t.x1.max(x + 1);
                t.y1 = t.y1.max(y + 1);
            }
        }
    }
    (t.x0 < t.x1 && t.y0 < t.y1).then_some(t)
}

/// Splits a box along a gutter that something (usually a bubble) bridges.
fn xy_cut(m: &Mask, b: Bx, depth: u32, out: &mut Vec<Bx>) {
    if depth < 8 {
        for horizontal in [true, false] {
            if let Some((first, second)) = gutter(m, &b, horizontal) {
                xy_cut(m, first, depth + 1, out);
                xy_cut(m, second, depth + 1, out);
                return;
            }
        }
    }
    out.push(b);
}

/// The widest gutter across `b` that leaves a panel-sized box on both sides.
/// `horizontal` means the gutter is a band of rows.
fn gutter(m: &Mask, b: &Bx, horizontal: bool) -> Option<(Bx, Bx)> {
    let (from, to) = if horizontal {
        (b.y0, b.y1)
    } else {
        (b.x0, b.x1)
    };
    let (across_from, across_to) = if horizontal {
        (b.x0, b.x1)
    } else {
        (b.y0, b.y1)
    };
    let paper = |line: usize, at: usize| {
        let (x, y) = if horizontal {
            (at, line)
        } else {
            (line, at)
        };
        m.bg[y * m.w + x]
    };
    let empty = |line: usize| {
        let len = across_to - across_from;
        let count = (across_from..across_to).filter(|&at| paper(line, at)).count();
        // A gutter reaches both sides of what it separates.
        let end = (len / 20).max(1);
        count as f32 >= len as f32 * GUTTER_EMPTY
            && (across_from..across_from + end).any(|at| paper(line, at))
            && (across_to - end..across_to).any(|at| paper(line, at))
    };

    let mut runs = Vec::new();
    let mut start = None;
    for line in from..to {
        match (empty(line), start) {
            (true, None) => start = Some(line),
            (false, Some(s)) => {
                if line - s >= 2 {
                    runs.push((s, line));
                }
                start = None;
            }
            _ => {}
        }
    }
    runs.sort_by_key(|&(s, e)| std::cmp::Reverse(e - s));

    runs.into_iter().find_map(|(s, e)| {
        let (mut first, mut second) = (*b, *b);
        // Keep half of a bridging bubble with each side.
        let middle = (s + e) / 2;
        if horizontal {
            first.y1 = middle;
            second.y0 = middle;
        } else {
            first.x1 = middle;
            second.x0 = middle;
        }
        let (first, second) = (tighten(m, first)?, tighten(m, second)?);
        (big_enough(&first, m) && big_enough(&second, m)).then_some((first, second))
    })
}

/// Joins boxes that mostly lie inside one another.
fn merge(boxes: &mut Vec<Bx>) {
    let mut i = 0;
    while i < boxes.len() {
        match (i + 1..boxes.len()).find(|&j| boxes[i].overlap(&boxes[j]) > MERGE_OVERLAP) {
            Some(j) => {
                let other = boxes.swap_remove(j);
                boxes[i] = boxes[i].union(&other);
                i = 0;
            }
            None => i += 1,
        }
    }
}

/// Rows top to bottom; where no full-width gutter exists (a tall panel beside a
/// stack), columns in reading direction; recursively.
pub fn reading_order(mut boxes: Vec<Bx>, rtl: bool, w: usize, h: usize) -> Vec<Bx> {
    if boxes.len() < 2 {
        return boxes;
    }
    let mut rows = bands(&boxes, h, |b| (b.y0, b.y1));
    if rows.len() > 1 {
        return rows
            .drain(..)
            .flat_map(|r| reading_order(r, rtl, w, h))
            .collect();
    }
    let mut columns = bands(&boxes, w, |b| (b.x0, b.x1));
    if columns.len() > 1 {
        if rtl {
            columns.reverse();
        }
        return columns
            .drain(..)
            .flat_map(|c| reading_order(c, rtl, w, h))
            .collect();
    }
    // Interlocking layout: top to bottom, then reading direction.
    boxes.sort_by_key(|b| {
        let x = b.x0 + b.x1;
        (b.y0 + b.y1, if rtl { 2 * w - x } else { x })
    });
    boxes
}

/// Groups boxes separated by a straight cut along one axis, tolerating the
/// small overlaps that slanted gutters produce.
fn bands(boxes: &[Bx], size: usize, span: impl Fn(&Bx) -> (usize, usize)) -> Vec<Vec<Bx>> {
    let slack = size / 33;
    let mut sorted = boxes.to_vec();
    sorted.sort_by_key(|b| span(b));
    let mut out: Vec<Vec<Bx>> = Vec::new();
    let mut end = 0;
    for b in sorted {
        let (from, to) = span(&b);
        match out.last_mut() {
            Some(group) if from + slack < end => group.push(b),
            _ => out.push(vec![b]),
        }
        end = end.max(to);
    }
    out
}
