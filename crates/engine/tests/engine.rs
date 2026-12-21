mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use comicbox_engine::{Book, Engine, PageInfo};
use common::*;

struct Setup {
    tmp: tempfile::TempDir,
    comics: PathBuf,
}

impl Setup {
    fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let comics = tmp.path().join("Çizgi Romanlar");
        fs::create_dir(&comics).unwrap();
        Setup { tmp, comics }
    }

    fn engine(&self) -> Engine {
        Engine::open(&self.tmp.path().join("data"), &self.tmp.path().join("cache")).unwrap()
    }

    fn scanned(&self) -> Engine {
        let e = self.engine();
        e.add_folder(&self.comics).unwrap();
        e.scan(&|_| {}).unwrap();
        e
    }
}

fn find(e: &Engine, file: &str) -> Book {
    e.library()
        .books
        .into_iter()
        .find(|b| Path::new(&b.path).file_name().is_some_and(|n| n == file))
        .unwrap_or_else(|| panic!("no book {file}"))
}

fn two_pages(path: &Path) {
    zip(path, &[("1.jpg", &jpg(20, 30)), ("2.jpg", &jpg(20, 30))]);
}

#[test]
fn zip_named_cbr_junk_order_and_metadata() {
    let s = Setup::new();
    fs::create_dir_all(s.comics.join("Şehir Işıkları/eski")).unwrap();
    let file = s.comics.join("Şehir Işıkları/eski/İstanbul Masalı 003 (2024).cbr");
    let (a, b, c) = (png(11, 10), jpg(12, 10), jpg(13, 10));
    zip(
        &file,
        &[
            ("p10.jpg", &c),
            ("__MACOSX/p1.jpg", b"junk"),
            (".p0.jpg", b"junk"),
            ("Thumbs.db", b"junk"),
            ("readme.txt", b"junk"),
            ("P2.jpg", &b),
            ("p1.png", &a),
        ],
    );
    zip(
        &s.comics.join("x.cbz"),
        &[("1.jpg", &b), ("ComicInfo.xml", b"<ComicInfo><Series>Ay &amp; Deniz</Series><Number>2</Number><Manga>Yes</Manga></ComicInfo>")],
    );
    two_pages(&s.comics.join("ignored.zip"));
    let e = s.scanned();
    assert_eq!(e.library().books.len(), 2);

    let book = find(&e, "İstanbul Masalı 003 (2024).cbr");
    assert_eq!((book.title.as_str(), book.issue.as_deref()), ("İstanbul Masalı", Some("3")));
    assert_eq!(book.shelf.as_deref(), Some("Şehir Işıkları"));
    assert_eq!(book.page_count, 3);
    assert_eq!(book.error, None);

    let detail = e.open_book(&book.id).unwrap();
    let widths: Vec<u32> = detail.pages.iter().map(|p| p.width).collect();
    assert_eq!(widths, [11, 12, 13]);
    assert_eq!(e.page(&book.id, 0).unwrap(), (a, "image/png"));
    assert_eq!(e.page(&book.id, 2).unwrap(), (c, "image/jpeg"));
    assert!(e.page(&book.id, 3).is_err());

    let info = find(&e, "x.cbz");
    assert_eq!((info.title.as_str(), info.manga, info.shelf), ("Ay & Deniz", true, None));
}

#[test]
fn thumbs_and_covers() {
    let s = Setup::new();
    let file = s.comics.join("big.cbz");
    let avif = b"\0\0\0\x20ftypavif\0\0\0\0avifmif1miafMA1B";
    zip(&file, &[("1.png", &png(900, 1800)), ("2.jpg", &jpg(100, 100)), ("3.avif", avif)]);
    let e = s.scanned();
    let id = find(&e, "big.cbz").id;
    let size = |b: &[u8]| {
        let i = image::load_from_memory(b).unwrap();
        (i.width(), i.height())
    };
    assert_eq!(size(&e.cover(&id).unwrap()), (360, 720));
    assert_eq!(size(&e.thumb(&id, 0).unwrap()), (120, 240));
    assert_eq!(size(&e.thumb(&id, 1).unwrap()), (100, 100), "never upscaled");
    assert!(e.thumb(&id, 2).is_err(), "AVIF cannot be decoded");
    assert_eq!(e.page(&id, 2).unwrap().1, "image/avif");
    // The cached cover survives the file going away.
    fs::rename(&file, s.tmp.path().join("away")).unwrap();
    assert!(e.cover(&id).is_ok());
}

#[test]
fn bad_files_get_plain_errors_and_scan_continues() {
    let s = Setup::new();
    let c = &s.comics;
    fs::write(c.join("garbage.cbz"), b"this is not an archive at all").unwrap();
    fs::write(c.join("empty.cbz"), b"").unwrap();
    fs::write(c.join("cut.cbz"), b"PK\x03\x04 cut off").unwrap();
    fs::write(c.join("cut.cbr"), b"Rar!\x1a\x07\x00\x01\x02\x03\x04\x05\x06\x07\x08").unwrap();
    fs::write(c.join("cut.cb7"), b"7z\xbc\xaf\x27\x1c\x00\x04 nothing").unwrap();
    zip(&c.join("text.cbz"), &[("a.txt", b"hello")]);
    two_pages(&c.join("good.cbz"));

    let mut w = zip::ZipWriter::new(fs::File::create(c.join("locked.cbz")).unwrap());
    let secret = zip::write::SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, "pw");
    w.start_file("1.jpg", secret).unwrap();
    w.write_all(&jpg(10, 10)).unwrap();
    w.finish().unwrap();

    let mut w = sevenz_rust2::ArchiveWriter::create(c.join("locked.cb7")).unwrap();
    w.set_content_methods(vec![
        sevenz_rust2::encoder_options::AesEncoderOptions::new(sevenz_rust2::Password::from("pw")).into(),
        sevenz_rust2::EncoderMethod::LZMA2.into(),
    ]);
    w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file("1.jpg"), Some(jpg(10, 10).as_slice()))
        .unwrap();
    w.finish().unwrap();

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    for (from, to) in [
        ("crypted.rar", "locked1.cbr"),
        ("comment-hpw-password.rar", "locked2.cbr"),
        ("version.rar", "text1.cbr"),
        ("solid.rar", "text2.cbr"),
    ] {
        fs::copy(data.join(from), c.join(to)).unwrap();
    }

    let progress = std::sync::Mutex::new(Vec::new());
    let e = s.engine();
    e.add_folder(c).unwrap();
    e.scan(&|p| progress.lock().unwrap().push((p.done, p.total))).unwrap();
    let progress = progress.into_inner().unwrap();
    assert_eq!(progress.first(), Some(&(0, 13)));
    assert_eq!(progress.last(), Some(&(13, 13)));

    let expect = |file: &str, part: &str| {
        let book = find(&e, file);
        let error = book.error.unwrap_or_default();
        assert!(!error.is_empty() && error.contains(part), "{file}: {error:?}");
        assert_eq!(book.page_count, 0);
        assert!(e.open_book(&book.id).is_err());
        assert!(e.cover(&book.id).is_err());
    };
    expect("garbage.cbz", "damaged");
    expect("empty.cbz", "empty");
    expect("cut.cbz", "damaged");
    expect("cut.cbr", "");
    expect("cut.cb7", "damaged");
    expect("text.cbz", "no pictures");
    expect("text1.cbr", "no pictures");
    expect("text2.cbr", "no pictures");
    for locked in ["locked.cbz", "locked.cb7", "locked1.cbr", "locked2.cbr"] {
        expect(locked, "password");
    }
    assert_eq!(find(&e, "good.cbz").error, None);

    // A repaired file is picked up.
    two_pages(&c.join("garbage.cbz"));
    e.scan(&|_| {}).unwrap();
    let fixed = find(&e, "garbage.cbz");
    assert_eq!((fixed.error, fixed.page_count), (None, 2));
}

#[test]
fn rar_and_7z_books_with_pictures() {
    let s = Setup::new();
    let (one, two, ten) = (jpg(21, 30), png(22, 30), jpg(23, 30));
    let entries: [(&str, &[u8]); 5] = [
        ("pages/10.jpg", &ten),
        ("pages/2.png", &two),
        ("__MACOSX/pages/1.jpg", b"junk"),
        ("pages/1.jpg", &one),
        ("ComicInfo.xml", b"<ComicInfo><Series>Stored</Series></ComicInfo>"),
    ];
    rar_stored(&s.comics.join("Kış.cbr"), &entries);
    sevenz(&s.comics.join("seven.cb7"), &entries);
    let e = s.scanned();
    for file in ["Kış.cbr", "seven.cb7"] {
        let book = find(&e, file);
        assert_eq!((book.error.as_deref(), book.page_count, book.title.as_str()), (None, 3, "Stored"), "{file}");
        assert_eq!(e.cover(&book.id).map(|c| c.len() > 100).ok(), Some(true), "{file}");
        let detail = e.open_book(&book.id).unwrap();
        assert_eq!(detail.pages[1], PageInfo { width: 22, height: 30 });
        assert_eq!(e.page(&book.id, 0).unwrap(), (one.clone(), "image/jpeg"));
        assert_eq!(e.page(&book.id, 1).unwrap(), (two.clone(), "image/png"));
        assert_eq!(e.page(&book.id, 2).unwrap(), (ten.clone(), "image/jpeg"));
    }
}

#[test]
fn hostile_inner_names_stay_inside_the_cache() {
    let s = Setup::new();
    let page = jpg(10, 10);
    let entries: [(&str, &[u8]); 4] = [
        ("../../../evil1.jpg", &page),
        ("..\\..\\evil2.jpg", &page),
        ("/evil3.jpg", &page),
        ("C:/evil4.jpg", &page),
    ];
    zip(&s.comics.join("z.cbz"), &entries);
    sevenz(&s.comics.join("s.cb7"), &entries);
    rar_stored(&s.comics.join("r.cbr"), &entries);
    let e = s.scanned();
    for book in e.library().books {
        println!("{}: {} pages", book.title, book.page_count);
        assert_eq!(book.page_count, 4, "{}", book.title);
        e.open_book(&book.id).unwrap();
        for i in 0..book.page_count {
            assert_eq!(e.page(&book.id, i).unwrap().0, page);
        }
    }
    fn names(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            if entry.path().is_dir() {
                names(&entry.path(), out);
            } else {
                out.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    let mut all = Vec::new();
    names(s.tmp.path(), &mut all);
    assert!(!all.iter().any(|n| n.contains("evil")), "{all:?}");
}

#[test]
fn state_persists_and_finishes() {
    let s = Setup::new();
    two_pages(&s.comics.join("a.cbz"));
    zip(&s.comics.join("three.cbz"), &[("1.jpg", &jpg(9, 9)), ("2.jpg", &jpg(9, 9)), ("3.jpg", &jpg(9, 9))]);
    let e = s.scanned();
    assert_eq!(e.settings(), serde_json::json!({}));
    let id = find(&e, "three.cbz").id;

    let book = e.save_progress(&id, 1).unwrap();
    assert!(book.started && !book.finished && book.last_read_at.is_some());
    assert!(e.save_progress(&id, 99).unwrap().finished);
    let back = e.save_progress(&id, 0).unwrap();
    assert!(back.finished, "paging back keeps it finished");
    let reset = e.set_finished(&id, false).unwrap();
    assert_eq!((reset.finished, reset.started, reset.current_page), (false, false, 0));
    assert!(e.set_finished(&id, true).unwrap().finished);

    e.save_progress(&id, 1).unwrap();
    e.toggle_bookmark(&id, 2).unwrap();
    e.toggle_bookmark(&id, 0).unwrap();
    e.toggle_bookmark(&id, 1).unwrap();
    assert_eq!(e.toggle_bookmark(&id, 1).unwrap().bookmarks, [0, 2]);
    e.log_reading("2025-03-01", 40).unwrap();
    e.log_reading("2025-03-01", 2).unwrap();
    assert!(e.log_reading("yesterday", 1).is_err());
    e.save_settings(serde_json::json!({"theme": "paper", "n": [1]})).unwrap();
    drop(e);

    let e = s.engine();
    let book = find(&e, "three.cbz");
    assert_eq!((book.current_page, book.bookmarks, book.finished), (1, vec![0, 2], true));
    assert_eq!(e.settings()["theme"], "paper");
    assert_eq!(e.library().days[0].seconds, 42);
    let json = serde_json::to_value(find(&e, "three.cbz")).unwrap();
    assert!(json.get("currentPage").is_some() && json.get("lastReadAt").is_some());

    // Removing a folder keeps progress for when it comes back.
    let folder = e.library().folders[0].clone();
    e.remove_folder(&folder).unwrap();
    assert!(e.library().books.is_empty() && e.library().folders.is_empty());
    e.add_folder(&s.comics).unwrap();
    e.scan(&|_| {}).unwrap();
    assert_eq!(find(&e, "three.cbz").bookmarks, [0, 2]);

    // A removed book stays removed until it is added again; the file is untouched.
    e.remove_book(&id).unwrap();
    e.scan(&|_| {}).unwrap();
    assert_eq!(e.library().books.len(), 1);
    let file = s.comics.join("three.cbz");
    assert!(file.is_file());
    assert_eq!(e.add_files(std::slice::from_ref(&file)).unwrap(), std::slice::from_ref(&id));
    assert_eq!(e.add_files(&[file]).unwrap(), [id]);
    assert_eq!(find(&e, "three.cbz").current_page, 1);
}

#[test]
fn missing_replaced_and_single_files() {
    let s = Setup::new();
    let file = s.comics.join("Ağaç.cbz");
    two_pages(&file);
    let loose = s.tmp.path().join("loose.zip");
    two_pages(&loose);
    let e = s.scanned();
    let single = e.add_files(&[loose.clone(), s.tmp.path().join("nothing.cbz")]).unwrap();
    assert_eq!(single.len(), 1);
    let id = find(&e, "Ağaç.cbz").id;
    e.save_progress(&id, 1).unwrap();
    e.open_book(&id).unwrap();

    let away = s.tmp.path().join("away");
    fs::rename(&s.comics, &away).unwrap();
    e.scan(&|_| {}).unwrap();
    assert!(find(&e, "Ağaç.cbz").missing);
    assert!(!find(&e, "loose.zip").missing);
    assert!(e.open_book(&id).unwrap_err().to_string().contains("could not be found"));

    fs::rename(&away, &s.comics).unwrap();
    e.scan(&|_| {}).unwrap();
    let back = find(&e, "Ağaç.cbz");
    assert!(!back.missing);
    assert_eq!(back.current_page, 1);

    // A different file under the same name is noticed, even without a scan.
    zip(&file, &[("1.png", &png(77, 30))]);
    assert_eq!(e.page(&id, 0).unwrap().1, "image/png");
    let detail = e.open_book(&id).unwrap();
    assert_eq!((detail.book.page_count, detail.book.current_page), (1, 0));
    assert_eq!(detail.pages[0].width, 77);

    let folder = e.library().folders[0].clone();
    e.remove_folder(&folder).unwrap();
    let left = e.library().books;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, single[0]);
}

#[test]
fn broken_state_is_moved_aside() {
    let s = Setup::new();
    let data = s.tmp.path().join("data");
    fs::create_dir(&data).unwrap();
    fs::write(data.join("library.json"), b"{ not json").unwrap();
    let e = s.engine();
    assert!(e.library().books.is_empty());
    assert_eq!(fs::read(data.join("library.broken.json")).unwrap(), b"{ not json");
}

#[test]
fn unpacked_book_turns_pages_quickly() {
    let s = Setup::new();
    let page = jpg(600, 900);
    let names: Vec<String> = (0..120).map(|i| format!("./page{i:03}.jpg")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), page.as_slice())).collect();
    sevenz(&s.comics.join("long.cb7"), &entries);
    let e = s.scanned();
    let id = find(&e, "long.cb7").id;
    let t = Instant::now();
    assert_eq!(e.open_book(&id).unwrap().pages.len(), 120);
    let opened = t.elapsed();
    let t = Instant::now();
    for i in 0..120 {
        assert_eq!(e.page(&id, i).unwrap().0.len(), page.len());
    }
    println!("120-page 7z: first open_book {opened:?}, page {:?}", t.elapsed() / 120);
}

#[test]
fn large_zip_opens_quickly() {
    let s = Setup::new();
    let page = jpg(1200, 1800);
    let names: Vec<String> = (0..250).map(|i| format!("page{i:03}.jpg")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), page.as_slice())).collect();
    let file = s.comics.join("long.cbz");
    zip(&file, &entries);
    let size = fs::metadata(&file).unwrap().len();
    let e = s.scanned();
    let id = find(&e, "long.cbz").id;
    let e = {
        drop(e);
        s.engine()
    };
    let t = Instant::now();
    let detail = e.open_book(&id).unwrap();
    let opened = t.elapsed();
    let t = Instant::now();
    e.page(&id, 200).unwrap();
    let turned = t.elapsed();
    println!("250 pages, {} MB: open_book {opened:?}, page {turned:?}", size >> 20);
    assert_eq!(detail.pages.len(), 250);
    assert!(detail.pages.iter().all(|p| *p == PageInfo { width: 1200, height: 1800 }));
    assert!(opened.as_secs() < 5);
}
