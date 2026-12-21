//! Persistent state (library.json) and path handling.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::archive::Stamp;
use crate::meta::Meta;
use crate::Book;

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Record {
    pub path: String,
    pub title: String,
    pub series: Option<String>,
    pub issue: Option<String>,
    pub volume: Option<String>,
    pub authors: Option<String>,
    pub manga: bool,
    pub shelf: Option<String>,
    /// The library folder it was found in.
    pub folder: Option<String>,
    /// Added by itself, so it survives removing a folder.
    pub single: bool,
    pub page_count: u32,
    pub added_at: i64,
    pub missing: bool,
    pub error: Option<String>,
    pub size: u64,
    pub mtime: u64,
}

impl Record {
    pub fn stamp(&self) -> Stamp {
        Stamp { size: self.size, mtime: self.mtime }
    }

    pub fn set_parsed(&mut self, parsed: Parsed) {
        let Parsed { meta, page_count, error, stamp } = parsed;
        self.title = meta.title;
        self.series = meta.series;
        self.issue = meta.issue;
        self.volume = meta.volume;
        self.authors = meta.authors;
        self.manga = meta.manga;
        self.page_count = page_count;
        self.error = error;
        self.size = stamp.size;
        self.mtime = stamp.mtime;
    }
}

/// Result of reading one comic file.
pub struct Parsed {
    pub meta: Meta,
    pub page_count: u32,
    pub error: Option<String>,
    pub stamp: Stamp,
}

/// Kept separately from the records, so it outlives removing and re-adding.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Progress {
    pub current_page: u32,
    pub started: bool,
    pub finished: bool,
    pub last_read_at: Option<i64>,
    pub bookmarks: BTreeSet<u32>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct State {
    pub folders: Vec<String>,
    pub books: BTreeMap<String, Record>,
    pub progress: BTreeMap<String, Progress>,
    /// Books the user removed (id -> normalised path), so a rescan leaves them out.
    pub hidden: BTreeMap<String, String>,
    pub days: BTreeMap<String, u32>,
    pub settings: serde_json::Value,
}

impl Default for State {
    fn default() -> Self {
        State {
            folders: Vec::new(),
            books: BTreeMap::new(),
            progress: BTreeMap::new(),
            hidden: BTreeMap::new(),
            days: BTreeMap::new(),
            settings: serde_json::json!({}),
        }
    }
}

impl State {
    pub fn book(&self, id: &str) -> Option<Book> {
        let r = self.books.get(id)?;
        let p = self.progress.get(id).cloned().unwrap_or_default();
        // A shorter replacement file must not leave us past the end.
        let last = r.page_count.checked_sub(1);
        Some(Book {
            id: id.to_owned(),
            path: r.path.clone(),
            title: r.title.clone(),
            series: r.series.clone(),
            issue: r.issue.clone(),
            volume: r.volume.clone(),
            authors: r.authors.clone(),
            shelf: r.shelf.clone(),
            page_count: r.page_count,
            current_page: last.map_or(p.current_page, |l| p.current_page.min(l)),
            started: p.started,
            finished: p.finished,
            added_at: r.added_at,
            last_read_at: p.last_read_at,
            bookmarks: p
                .bookmarks
                .into_iter()
                .filter(|&b| last.is_none_or(|l| b <= l))
                .collect(),
            missing: r.missing,
            error: r.error.clone(),
            manga: r.manga,
        })
    }

    /// Loads the state, moving an unreadable file aside and starting empty.
    pub fn load(file: &Path) -> State {
        let bytes = match fs::read(file) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return State::default(),
            Err(_) => Vec::new(),
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = fs::rename(file, file.with_file_name("library.broken.json"));
            State::default()
        })
    }
}

/// Writes through a temp file so a crash never leaves half a file.
pub fn write_atomic(file: &Path, bytes: &[u8], sync: bool) -> io::Result<()> {
    let tmp = temp_path(file);
    let written = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        if sync {
            f.sync_all()?;
        }
        Ok(())
    })()
    .and_then(|()| rename_retry(&tmp, file));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

fn temp_path(file: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let mut name = file.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    file.with_file_name(name)
}

/// Antivirus and indexers on Windows can hold a fresh file for a moment.
pub fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut wait = 10;
    loop {
        match fs::rename(from, to) {
            Err(e) if wait <= 320 && e.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(wait));
                wait *= 2;
            }
            done => return done,
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Absolute form of a path, as stored and shown.
pub fn absolute(path: &Path) -> String {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    // Re-collecting drops trailing and doubled separators.
    let s = abs.components().collect::<PathBuf>().to_string_lossy().into_owned();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned(),
    }
}

/// Comparison form: Windows paths ignore case.
pub fn normalise(path: &str) -> String {
    let s = absolute(Path::new(path));
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// 64-bit FNV-1a of the normalised path.
pub fn book_id(path: &str) -> String {
    let hash = normalise(path)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

pub fn is_inside(path: &str, folder: &str) -> bool {
    Path::new(&normalise(path)).starts_with(normalise(folder))
}

/// First subfolder below the library folder.
pub fn shelf(path: &str, folder: &str) -> Option<String> {
    let mut rest = Path::new(path)
        .components()
        .skip(Path::new(folder).components().count());
    let first = rest.next()?;
    rest.next()?;
    Some(first.as_os_str().to_string_lossy().into_owned())
}

pub fn has_extension(path: &Path, allowed: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| allowed.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

/// Every cb* file below `folder`. Unreadable parts are skipped, never fatal.
pub fn walk_folder(folder: &str) -> BTreeSet<String> {
    WalkDir::new(folder)
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            // Skips macOS "._" companions and archive leftovers.
            e.depth() == 0 || !(name.starts_with('.') || name == "__MACOSX")
        })
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && has_extension(e.path(), &["cbz", "cbr", "cb7"]))
        .map(|e| absolute(e.path()))
        .collect()
}
