//! Prints the panels found on each image: `cargo run --release -p comicbox-panels --example show -- page1.jpg …`
fn main() {
    for path in std::env::args().skip(1) {
        let found = std::fs::read(&path).map(|b| comicbox_panels::detect(&b, false)).unwrap_or_default();
        let boxes: Vec<String> = found.iter().map(|r| format!("[{:.3},{:.3},{:.3},{:.3}]", r.x, r.y, r.w, r.h)).collect();
        println!("{path}\t{}\t[{}]", found.len(), boxes.join(","));
    }
}
