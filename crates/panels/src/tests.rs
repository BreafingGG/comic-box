use std::io::Cursor;
use std::time::Instant;

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};

use crate::{decode, detect, detect_image, Rect};

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const ART: [u8; 3] = [90, 110, 140];
const CREAM: [u8; 3] = [241, 234, 218];

/// x, y, w, h in pixels of a 1000x1500 page.
type Px = (i32, i32, i32, i32);

struct Page(RgbImage);

impl Page {
    fn new(paper: [u8; 3]) -> Page {
        Page(RgbImage::from_pixel(1000, 1500, Rgb(paper)))
    }
    fn fill(&mut self, (x, y, w, h): Px, c: [u8; 3]) {
        for yy in y.max(0)..(y + h).min(self.0.height() as i32) {
            for xx in x.max(0)..(x + w).min(self.0.width() as i32) {
                self.0.put_pixel(xx as u32, yy as u32, Rgb(c));
            }
        }
    }
    /// A panel: thin black border around an interior colour.
    fn panel(&mut self, (x, y, w, h): Px, inside: [u8; 3]) {
        self.fill((x, y, w, h), BLACK);
        self.fill((x + 3, y + 3, w - 6, h - 6), inside);
    }
    fn panels(mut self, rects: &[Px], inside: [u8; 3]) -> Page {
        for &r in rects {
            self.panel(r, inside);
        }
        self
    }
    /// White speech bubble with a black outline.
    fn bubble(&mut self, cx: i32, cy: i32, rx: i32, ry: i32) {
        for (grow, c) in [(3, BLACK), (0, WHITE)] {
            let (a, b) = ((rx + grow) as f32, (ry + grow) as f32);
            for y in -ry - grow..=ry + grow {
                for x in -rx - grow..=rx + grow {
                    if (x as f32 / a).powi(2) + (y as f32 / b).powi(2) <= 1.0 {
                        self.0
                            .put_pixel((cx + x) as u32, (cy + y) as u32, Rgb(c));
                    }
                }
            }
        }
    }
    fn noise(&mut self, amount: i32) {
        let mut seed = 0x2545_f491u32;
        for p in self.0.pixels_mut() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let d = (seed % (2 * amount as u32 + 1)) as i32 - amount;
            for c in p.0.iter_mut() {
                *c = (*c as i32 + d).clamp(0, 255) as u8;
            }
        }
    }
    fn bytes(&self, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        self.0.write_to(&mut out, format).unwrap();
        out.into_inner()
    }
    fn detect(&self, rtl: bool) -> Vec<Rect> {
        detect(&self.bytes(ImageFormat::Png), rtl)
    }
}

fn iou(a: &Rect, (x, y, w, h): Px) -> f32 {
    let (bx, by) = (x as f32 / 1000.0, y as f32 / 1500.0);
    let (bw, bh) = (w as f32 / 1000.0, h as f32 / 1500.0);
    let iw = ((a.x + a.w).min(bx + bw) - a.x.max(bx)).max(0.0);
    let ih = ((a.y + a.h).min(by + bh) - a.y.max(by)).max(0.0);
    iw * ih / (a.w * a.h + bw * bh - iw * ih)
}

/// Found panels match the drawn ones, in this order.
#[track_caller]
fn expect(found: &[Rect], drawn: &[Px], min_iou: f32) {
    assert_eq!(found.len(), drawn.len(), "{found:#?}");
    for (i, (f, &d)) in found.iter().zip(drawn).enumerate() {
        assert!(iou(f, d) >= min_iou, "panel {i}: {} {found:#?}", iou(f, d));
        assert!(f.x >= 0.0 && f.y >= 0.0 && f.x + f.w <= 1.000_001 && f.y + f.h <= 1.000_001);
    }
}

const GRID: [Px; 6] = [
    (50, 50, 435, 450),
    (515, 50, 435, 450),
    (50, 525, 435, 450),
    (515, 525, 435, 450),
    (50, 1000, 435, 450),
    (515, 1000, 435, 450),
];

#[test]
fn grid_both_directions() {
    let page = Page::new(WHITE).panels(&GRID, ART);
    expect(&page.detect(false), &GRID, 0.93);
    let rtl = [GRID[1], GRID[0], GRID[3], GRID[2], GRID[5], GRID[4]];
    expect(&page.detect(true), &rtl, 0.93);
}

#[test]
fn uneven_rows() {
    let drawn = [
        (40, 40, 920, 300),
        (40, 360, 300, 600),
        (360, 360, 600, 600),
        (40, 980, 600, 480),
        (660, 980, 300, 480),
    ];
    let page = Page::new(WHITE).panels(&drawn, ART);
    expect(&page.detect(false), &drawn, 0.93);
}

#[test]
fn black_gutters() {
    let mut page = Page::new(BLACK);
    for r in GRID {
        page.fill(r, [170, 160, 150]);
    }
    expect(&page.detect(false), &GRID, 0.93);
}

#[test]
fn cream_paper_with_noise_as_jpeg() {
    let mut page = Page::new(CREAM).panels(&GRID, ART);
    page.noise(10);
    expect(&detect(&page.bytes(ImageFormat::Jpeg), false), &GRID, 0.93);
}

#[test]
fn grey_paper() {
    let page = Page::new([150, 150, 150]).panels(&GRID, [40, 40, 50]);
    expect(&page.detect(false), &GRID, 0.93);
}

#[test]
fn manga_white_interiors() {
    let mut page = Page::new(WHITE).panels(&GRID, WHITE);
    for (x, y, w, h) in GRID {
        page.fill((x + w / 3, y + h / 3, w / 4, h / 3), BLACK);
    }
    // White interiors are paper coloured but enclosed by their borders.
    expect(&page.detect(true), &[GRID[1], GRID[0], GRID[3], GRID[2], GRID[5], GRID[4]], 0.93);
}

#[test]
fn bubble_over_one_border() {
    let mut page = Page::new(WHITE).panels(&GRID, ART);
    page.bubble(260, 55, 110, 40);
    // The first box grows to take in the part of the bubble above the border.
    expect(&page.detect(false), &GRID, 0.85);
}

#[test]
fn bubble_bridging_gutters() {
    let mut page = Page::new(WHITE).panels(&GRID, ART);
    page.bubble(500, 250, 90, 60); // across the vertical gutter
    page.bubble(250, 988, 80, 55); // across a horizontal one
    expect(&page.detect(false), &GRID, 0.88);
}

#[test]
fn tall_beside_stack() {
    let tall = (40, 40, 440, 900);
    let top = (510, 40, 450, 435);
    let bottom = (510, 505, 450, 435);
    let foot = (40, 970, 920, 490);
    let page = Page::new(WHITE).panels(&[tall, top, bottom, foot], ART);
    expect(&page.detect(false), &[tall, top, bottom, foot], 0.93);
    expect(&page.detect(true), &[top, bottom, tall, foot], 0.93);
}

#[test]
fn stack_beside_tall() {
    let top = (40, 40, 450, 690);
    let bottom = (40, 760, 450, 700);
    let tall = (520, 40, 440, 1420);
    let page = Page::new(WHITE).panels(&[top, bottom, tall], ART);
    expect(&page.detect(false), &[top, bottom, tall], 0.93);
    expect(&page.detect(true), &[tall, top, bottom], 0.93);
}

#[test]
fn slanted_gutters() {
    let mut page = Page::new(WHITE).panels(&GRID, ART);
    page = {
        // Redraw as one block and cut gutters that drop 30px across the page.
        page.fill((0, 0, 1000, 1500), WHITE);
        page.fill((50, 50, 900, 1400), ART);
        for x in 0..1000 {
            let drop = x * 30 / 1000;
            page.fill((x, 500 + drop, 1, 24), WHITE);
            page.fill((x, 970 + drop, 1, 24), WHITE);
        }
        for y in 0..1500 {
            page.fill((485 + y * 20 / 1500, y, 24, 1), WHITE);
        }
        page
    };
    expect(&page.detect(false), &GRID, 0.85);
}

#[test]
fn page_number_and_specks_ignored() {
    let drawn = [(60, 60, 880, 640), (60, 730, 880, 640)];
    let mut page = Page::new(WHITE).panels(&drawn, ART);
    page.fill((490, 1430, 22, 26), BLACK);
    page.fill((12, 20, 5, 5), BLACK);
    expect(&page.detect(false), &drawn, 0.93);
}

#[test]
fn thin_edge_shadow_ignored() {
    let drawn = [(60, 60, 880, 660), (60, 750, 880, 690)];
    let mut page = Page::new(CREAM).panels(&drawn, ART);
    page.fill((0, 0, 14, 1500), [60, 55, 50]);
    expect(&page.detect(false), &drawn, 0.93);
}

/// A small figure in the middle of a panel, given as the panel's box.
fn figure((x, y, w, h): Px) -> Px {
    (x + w / 2 - 30, y + h / 2 - 60, 60, 120)
}

/// When panels are found, the figure in every drawn panel lies whole inside one of them. Boxes may be loose or
/// joined, but a panel left out would silently skip story.
#[track_caller]
fn nothing_skipped(found: &[Rect], drawn: &[Px]) {
    for &d in drawn {
        let (x, y, w, h) = figure(d);
        let (x0, y0, x1, y1) = (x as f32 / 1000.0, y as f32 / 1500.0, (x + w) as f32 / 1000.0, (y + h) as f32 / 1500.0);
        let whole = |r: &Rect| r.x <= x0 && r.y <= y0 && r.x + r.w >= x1 && r.y + r.h >= y1;
        assert!(found.is_empty() || found.iter().any(whole), "{d:?} is skipped: {found:#?}");
    }
}

#[test]
fn narrow_margins_keep_every_panel() {
    for margin in [0, 2, 6, 9, 12, 20] {
        let (w, h) = ((1000 - 2 * margin - 30) / 2, (1500 - 2 * margin - 50) / 3);
        let mut drawn = Vec::new();
        for row in 0..3 {
            for col in 0..2 {
                drawn.push((margin + col * (w + 30), margin + row * (h + 25), w, h));
            }
        }
        // Paper coloured interiors are the ones a leaking flood would empty.
        let mut page = Page::new(WHITE)
            .panels(&drawn[..2], WHITE)
            .panels(&drawn[2..], ART);
        drawn.iter().for_each(|&d| page.fill(figure(d), [60, 50, 40]));
        nothing_skipped(&page.detect(false), &drawn);
    }
}

#[test]
fn bleeding_white_panel_is_not_skipped() {
    let drawn = [
        (0, 0, 485, 500),
        (515, 40, 445, 460),
        (40, 530, 920, 440),
        (40, 1000, 920, 460),
    ];
    let mut page = Page::new(WHITE)
        .panels(&drawn[..1], WHITE)
        .panels(&drawn[1..], ART);
    // No border on the two bleeding sides.
    page.fill((0, 0, 482, 3), WHITE);
    page.fill((0, 0, 3, 497), WHITE);
    drawn.iter().for_each(|&d| page.fill(figure(d), [60, 50, 40]));
    nothing_skipped(&page.detect(false), &drawn);
}

#[test]
fn dark_line_round_the_scan() {
    let drawn = [(60, 60, 880, 660), (60, 750, 880, 690)];
    let mut page = Page::new(CREAM).panels(&drawn, ART);
    for side in [(4, 4, 992, 4), (4, 1492, 992, 4), (4, 4, 4, 1492), (992, 4, 4, 1492)] {
        page.fill(side, [60, 55, 50]);
    }
    nothing_skipped(&page.detect(false), &drawn);
}

#[test]
fn doubtful_pages_are_empty() {
    let mut splash = Page::new(ART);
    splash.fill((200, 200, 500, 700), [200, 80, 60]);
    assert!(splash.detect(false).is_empty());

    let framed_splash = Page::new(WHITE).panels(&[(50, 50, 900, 1400)], ART);
    assert!(framed_splash.detect(false).is_empty());

    assert!(Page::new(WHITE).detect(false).is_empty());
    assert!(Page::new(BLACK).detect(false).is_empty());

    let mut text = Page::new(WHITE);
    for line in 0..30 {
        for word in 0..9 {
            text.fill((80 + word * 95, 100 + line * 44, 70, 16), BLACK);
        }
    }
    assert!(text.detect(false).is_empty());

    let mut blobs = Page::new(WHITE);
    for (x, y, r) in [(250, 300, 160), (700, 450, 190), (400, 1000, 220), (780, 1200, 130)] {
        blobs.bubble(x, y, r, r);
    }
    assert!(blobs.detect(false).is_empty());

    // Too many cells to be comic panels.
    let mut cells = Page::new(WHITE);
    for row in 0..6 {
        for col in 0..4 {
            cells.panel((40 + col * 235, 40 + row * 240, 215, 215), ART);
        }
    }
    assert!(cells.detect(false).is_empty());
}

#[test]
fn hostile_input() {
    assert!(detect(b"", false).is_empty());
    assert!(detect(b"not an image at all", false).is_empty());
    let good = Page::new(WHITE).panels(&GRID, ART).bytes(ImageFormat::Png);
    assert!(detect(&good[..good.len() / 3], false).is_empty());
    for format in [ImageFormat::Png, ImageFormat::Jpeg] {
        let mut bad = Page::new(WHITE).panels(&GRID, ART).bytes(format);
        for i in (40..bad.len()).step_by(97) {
            bad[i] ^= 0xa5;
        }
        detect(&bad, false);
    }
    for (w, h) in [(1, 1), (1, 4000), (4000, 1), (99, 99), (800, 16000)] {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(w, h, Rgb(WHITE)));
        assert!(detect_image(&img, false).is_empty());
    }
    let mut huge = Cursor::new(Vec::new());
    RgbImage::new(20_001, 1)
        .write_to(&mut huge, ImageFormat::Png)
        .unwrap();
    assert!(detect(huge.get_ref(), false).is_empty());
}

#[test]
fn other_pixel_formats() {
    let page = DynamicImage::ImageRgb8(Page::new(WHITE).panels(&GRID, ART).0);
    for img in [
        DynamicImage::ImageLuma8(page.to_luma8()),
        DynamicImage::ImageRgba8(page.to_rgba8()),
        DynamicImage::ImageRgb16(page.to_rgb16()),
    ] {
        expect(&detect_image(&img, false), &GRID, 0.93);
    }
}

/// The two pages of the reference mockup. Set PANELS_OVERLAY_DIR to see them.
#[test]
fn reference_mockup_pages() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/mockup.jpg");
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("reference image missing, skipped");
        return;
    };
    let spread = decode(&bytes).unwrap();
    // Boxes in spread pixels, as measured by eye.
    let pages: [(&str, u32, &[Px]); 2] = [
        (
            "left",
            474,
            &[(510, 192, 453, 263), (510, 465, 453, 240), (510, 715, 453, 181)],
        ),
        (
            "right",
            1000,
            &[
                (1037, 192, 453, 234),
                (1037, 436, 222, 222),
                (1269, 436, 221, 222),
                (1037, 668, 453, 228),
            ],
        ),
    ];
    for (name, x0, truth) in pages {
        let crop = spread.crop_imm(x0, 153, 526, 784);
        let found = detect_image(&crop, false);
        eprintln!("{name}: {} panels", found.len());
        for r in &found {
            eprintln!("  x {:.3} y {:.3} w {:.3} h {:.3}", r.x, r.y, r.w, r.h);
        }
        if let Ok(dir) = std::env::var("PANELS_OVERLAY_DIR") {
            let mut out = crop.to_rgb8();
            for (i, r) in found.iter().enumerate() {
                overlay(&mut out, r, i);
            }
            out.save(format!("{dir}/{name}.png")).unwrap();
        }
        assert_eq!(found.len(), truth.len(), "{name}");
        for (f, &(x, y, w, h)) in found.iter().zip(truth) {
            let px = (
                (f.x * 526.0) as i32 + x0 as i32,
                (f.y * 784.0) as i32 + 153,
                (f.w * 526.0) as i32,
                (f.h * 784.0) as i32,
            );
            for (a, b) in [(px.0, x), (px.1, y), (px.0 + px.2, x + w), (px.1 + px.3, y + h)] {
                assert!((a - b).abs() <= 8, "{name}: got {px:?}, want {:?}", (x, y, w, h));
            }
        }
    }
}

/// Outline plus `index + 1` blocks to show the order.
fn overlay(img: &mut RgbImage, r: &Rect, index: usize) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (x, y) = ((r.x * w) as i32, (r.y * h) as i32);
    let (rw, rh) = ((r.w * w) as i32, (r.h * h) as i32);
    let mut page = Page(std::mem::take(img));
    let red = [255, 30, 30];
    for side in [(x, y, rw, 3), (x, y + rh - 3, rw, 3), (x, y, 3, rh), (x + rw - 3, y, 3, rh)] {
        page.fill(side, red);
    }
    for n in 0..=index as i32 {
        page.fill((x + 6 + n * 14, y + 6, 10, 10), [60, 255, 60]);
    }
    *img = page.0;
}

/// Busy art: overlapping blocks of many tones and sizes, scattered so that no edge runs right across.
fn paint(page: &mut Page, (x, y, w, h): Px, seed: u32) {
    let mut s = seed | 1;
    let mut next = |n: i32| {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s >> 4) as i32 % n
    };
    page.fill((x, y, w, h), [120, 100, 110]);
    for _ in 0..w * h / 900 {
        let v = 45 + next(150) as u8;
        let (bx, by) = (next(w), next(h));
        let (bw, bh) = ((15 + next(70)).min(w - bx), (15 + next(70)).min(h - by));
        page.fill((x + bx, y + by, bw, bh), [v, v / 2 + 40, 200 - v / 2]);
    }
}

#[test]
fn art_to_the_edge_with_thin_black_gutters() {
    let drawn = [(0, 0, 1000, 420), (0, 428, 496, 520), (504, 428, 496, 520), (0, 956, 1000, 544)];
    let mut page = Page::new(BLACK);
    for (i, &d) in drawn.iter().enumerate() {
        paint(&mut page, d, 77 + i as u32);
    }
    expect(&page.detect(false), &drawn, 0.9);
}

#[test]
fn panels_over_a_painting() {
    let drawn = [(35, 40, 930, 300), (35, 365, 450, 400), (515, 365, 450, 400), (35, 790, 930, 670)];
    let mut page = Page::new(BLACK);
    for y in 0..1500 {
        page.fill((0, y, 1000, 1), [170, 140 + (y / 40) as u8, 120]);
    }
    for (i, &d) in drawn.iter().enumerate() {
        page.panel(d, WHITE);
        paint(&mut page, (d.0 + 3, d.1 + 3, d.2 - 6, d.3 - 6), 900 + i as u32);
    }
    expect(&page.detect(false), &drawn, 0.85);
}

#[test]
fn busy_full_page_art_stays_whole() {
    for seed in 1..12 {
        let mut page = Page::new(BLACK);
        paint(&mut page, (0, 0, 1000, 1500), seed * 7919);
        assert!(page.detect(false).is_empty(), "seed {seed}");
    }
}

#[test]
fn timing_2000x3000() {
    let small = Page::new(CREAM).panels(&GRID, ART).0;
    let mut page = Page(image::imageops::resize(
        &small,
        2000,
        3000,
        image::imageops::FilterType::Nearest,
    ));
    page.noise(8);
    let img = DynamicImage::ImageRgb8(page.0);
    let start = Instant::now();
    let found = detect_image(&img, false);
    let took = start.elapsed();
    eprintln!("detect 2000x3000 (decode excluded): {took:?}");
    assert_eq!(found.len(), 6);
    if !cfg!(debug_assertions) {
        assert!(took.as_millis() < 150, "{took:?}");
    }
}
