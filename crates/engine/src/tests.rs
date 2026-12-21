//! Tests that need the crate's internals.

#[path = "../tests/common/mod.rs"]
mod common;

use super::*;
use common::*;

fn engine(dir: &Path) -> Engine {
    Engine::open(&dir.join("data"), &dir.join("cache")).unwrap()
}

fn extractions(e: &Engine) -> usize {
    e.extractions.load(Ordering::Relaxed)
}

fn solid_book(path: &Path, shade: u32) {
    let (a, b) = (jpg(40 + shade, 60), jpg(50 + shade, 70));
    sevenz(path, &[("2.jpg", &b), ("1.jpg", &a)]);
}

#[test]
fn concurrent_first_open_extracts_once() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("solid.cb7");
    solid_book(&file, 0);
    let e = engine(tmp.path());
    let id = e.add_files(&[file]).unwrap().remove(0);

    // The cover alone must not unpack the whole book.
    e.cover(&id).unwrap();
    assert_eq!(extractions(&e), 0);

    std::thread::scope(|s| {
        for i in 0..12u32 {
            let (e, id) = (&e, &id);
            s.spawn(move || match i % 3 {
                0 => drop(e.open_book(id).unwrap()),
                1 => drop(e.page(id, i % 2).unwrap()),
                _ => drop(e.thumb(id, i % 2).unwrap()),
            });
        }
    });
    assert_eq!(extractions(&e), 1);

    // The unpacked copy is reused after a restart.
    drop(e);
    let e = engine(tmp.path());
    assert_eq!(e.open_book(&id).unwrap().pages[0], PageInfo { width: 40, height: 60 });
    assert_eq!(extractions(&e), 0);
}

#[test]
fn keeps_only_the_six_most_recent_unpacked_books() {
    let tmp = tempfile::tempdir().unwrap();
    let e = engine(tmp.path());
    let ids: Vec<String> = (0..8)
        .map(|i| {
            let file = tmp.path().join(format!("{i}.cb7"));
            solid_book(&file, i);
            e.add_files(&[file]).unwrap().remove(0)
        })
        .collect();
    for id in &ids {
        e.open_book(id).unwrap();
    }
    let kept: Vec<bool> = ids.iter().map(|id| e.book_dir(id).is_dir()).collect();
    assert_eq!(kept, [false, false, true, true, true, true, true, true]);
    // A pruned book is simply unpacked again.
    assert_eq!(e.page(&ids[0], 1).unwrap().1, "image/jpeg");
}

/// Real compressed RAR files from the unrar crate. They hold text, not pictures,
/// so the page filter is replaced to push them through the real extractor.
#[test]
fn extracts_real_compressed_rar() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let tmp = tempfile::tempdir().unwrap();
    let files = archive::extract(&data.join("version.rar"), Kind::Rar, tmp.path(), &|_| true).unwrap();
    assert_eq!(files, ["0000.bin"]);
    assert_eq!(fs::read(tmp.path().join("0000.bin")).unwrap(), b"unrar-0.4.0");
    assert_eq!(
        archive::read_entry(&data.join("version.rar"), Kind::Rar, "VERSION").unwrap(),
        b"unrar-0.4.0"
    );
    let tmp = tempfile::tempdir().unwrap();
    let files = archive::extract(&data.join("unicode-entry.rar"), Kind::Rar, tmp.path(), &|_| true).unwrap();
    assert_eq!(files.len(), 1);
    let tmp = tempfile::tempdir().unwrap();
    let files = archive::extract(&data.join("solid.rar"), Kind::Rar, tmp.path(), &|_| true).unwrap();
    assert!(!files.is_empty());
    assert!(files.iter().all(|f| tmp.path().join(f).is_file()));
}

#[test]
fn natural_order_junk_and_sniffing() {
    let mut names = vec!["b/1.jpg", "page10.jpg", "Page2.jpg", "page1.jpg", "a b/1.jpg", "a/10.jpg", "a/9.jpg"];
    names.sort_by(|a, b| archive::natural_cmp(a, b));
    assert_eq!(names, ["a/9.jpg", "a/10.jpg", "a b/1.jpg", "b/1.jpg", "page1.jpg", "Page2.jpg", "page10.jpg"]);
    let long = "9".repeat(60);
    assert!(archive::natural_cmp("2", &long).is_lt());

    for junk in ["__MACOSX/1.jpg", "a/._1.jpg", ".hidden.png", "a\\Thumbs.db", "../.x.jpg", "dir.jpg/", "note.txt", ""] {
        assert!(!archive::is_page(junk), "{junk}");
    }
    for page in ["Bölüm İ/Sayfa 1.JPEG", "./1.jpg", "a/../1.jpg"] {
        assert!(archive::is_page(page), "{page}");
    }

    use image::ImageFormat as F;
    for format in [F::Jpeg, F::Png, F::Gif, F::WebP, F::Bmp] {
        let bytes = picture(format, 123, 45);
        assert_eq!(images::probe(&bytes), images::Probe::Size(123, 45), "{format:?}");
    }
    // A large metadata block before the JPEG size.
    let plain = jpg(31, 17);
    let mut fat = plain[..2].to_vec();
    for _ in 0..3 {
        fat.extend([0xff, 0xe1, 0xff, 0xff]);
        fat.extend(std::iter::repeat_n(0u8, 0xfffd));
    }
    fat.extend(&plain[2..]);
    assert_eq!(images::probe_reader(&mut fat.as_slice()), images::Probe::Size(31, 17));
    assert_eq!(images::probe_reader(&mut &plain[..10]), images::Probe::Unknown);
}
