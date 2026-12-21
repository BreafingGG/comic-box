//! Comic Box engine: library, progress and page access. See docs/CONTRACT.md.
//! Comic files are only ever read.

mod archive;
mod images;
mod library;
mod meta;

// unrar_sys does not declare that its C++ needs advapi32 (registry, crypto, tokens).
#[cfg(windows)]
#[link(name = "advapi32")]
extern "system" {}

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use archive::{guard, lock, Kind, Opened, Stamp};
use library::{Parsed, Record, State};

/// Opened archives kept in memory, so page turns don't re-read the directory.
const OPEN_ARCHIVES: usize = 4;
/// Unpacked RAR/7z books kept on disk.
const EXTRACTED_BOOKS: usize = 6;
const SCAN_THREADS: usize = 4;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: String,
    pub path: String,
    pub title: String,
    pub series: Option<String>,
    pub issue: Option<String>,
    pub volume: Option<String>,
    pub authors: Option<String>,
    pub shelf: Option<String>,
    pub page_count: u32,
    /// 0-based.
    pub current_page: u32,
    pub started: bool,
    pub finished: bool,
    /// Unix seconds.
    pub added_at: i64,
    pub last_read_at: Option<i64>,
    pub bookmarks: Vec<u32>,
    pub missing: bool,
    pub error: Option<String>,
    pub manga: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub books: Vec<Book>,
    pub folders: Vec<String>,
    pub days: Vec<DayStat>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DayStat {
    /// YYYY-MM-DD, supplied by the UI.
    pub date: String,
    pub seconds: u32,
}

/// 0,0 when unknown.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BookDetail {
    pub book: Book,
    pub pages: Vec<PageInfo>,
}

#[derive(Serialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub done: u32,
    pub total: u32,
}

/// Describes an unpacked book in `cache_dir/books/<id>/manifest.json`.
#[derive(Serialize, Deserialize)]
struct Manifest {
    size: u64,
    mtime: u64,
    /// Last opened, in nanoseconds.
    used: u64,
    files: Vec<String>,
}

type Locks = Mutex<HashMap<String, Arc<Mutex<()>>>>;

fn book_lock(locks: &Locks, id: &str) -> Arc<Mutex<()>> {
    lock(locks).entry(id.to_owned()).or_default().clone()
}

pub struct Engine {
    state_file: PathBuf,
    cache: PathBuf,
    state: Mutex<State>,
    saving: Mutex<()>,
    scanning: Mutex<()>,
    open: Mutex<Vec<(String, Arc<Opened>)>>,
    extracting: Locks,
    thumbing: Locks,
    extractions: AtomicUsize,
}

impl Engine {
    pub fn open(data_dir: &Path, cache_dir: &Path) -> Result<Engine> {
        fs::create_dir_all(data_dir).context("The library folder could not be created.")?;
        fs::create_dir_all(cache_dir.join("books")).context("The cache folder could not be created.")?;
        // Half-unpacked books left behind by a crash.
        for entry in fs::read_dir(cache_dir.join("books"))?.flatten() {
            if entry.file_name().to_string_lossy().ends_with(".tmp") {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let state_file = data_dir.join("library.json");
        Ok(Engine {
            state: Mutex::new(State::load(&state_file)),
            state_file,
            cache: cache_dir.to_owned(),
            saving: Mutex::new(()),
            scanning: Mutex::new(()),
            open: Mutex::new(Vec::new()),
            extracting: Locks::default(),
            thumbing: Locks::default(),
            extractions: AtomicUsize::new(0),
        })
    }

    pub fn library(&self) -> Library {
        let state = lock(&self.state);
        let mut books: Vec<Book> = state.books.keys().filter_map(|id| state.book(id)).collect();
        let folders = state.folders.clone();
        let days = state
            .days
            .iter()
            .map(|(date, &seconds)| DayStat { date: date.clone(), seconds })
            .collect();
        drop(state);
        books.sort_by(|a, b| archive::natural_cmp(&a.path, &b.path));
        Library { books, folders, days }
    }

    fn save(&self) -> Result<()> {
        // Taken before the snapshot, so an older one can never land last.
        let _writing = lock(&self.saving);
        let bytes = serde_json::to_vec(&*lock(&self.state))?;
        library::write_atomic(&self.state_file, &bytes, true).context("Your library could not be saved.")
    }

    /// Changes one book under the state lock, saves, and returns it.
    fn update(&self, id: &str, change: impl FnOnce(&Record, &mut library::Progress)) -> Result<Book> {
        let book = {
            let mut guard = lock(&self.state);
            let state = &mut *guard;
            let record = state.books.get(id).ok_or_else(unknown)?;
            change(record, state.progress.entry(id.to_owned()).or_default());
            state.book(id).ok_or_else(unknown)?
        };
        self.save()?;
        Ok(book)
    }

    pub fn add_folder(&self, folder: &Path) -> Result<()> {
        if !folder.is_dir() {
            bail!("That folder could not be opened.");
        }
        let folder = library::absolute(folder);
        {
            let mut state = lock(&self.state);
            let key = library::normalise(&folder);
            if !state.folders.iter().any(|f| library::normalise(f) == key) {
                state.folders.push(folder);
            }
        }
        self.save()
    }

    pub fn remove_folder(&self, folder: &str) -> Result<()> {
        {
            let mut guard = lock(&self.state);
            let state = &mut *guard;
            let key = library::normalise(folder);
            state.folders.retain(|f| library::normalise(f) != key);
            let folders = &state.folders;
            state.books.retain(|_, r| {
                if r.folder.as_deref().is_none_or(|f| library::normalise(f) != key) {
                    return true;
                }
                // Another library folder may still cover it.
                r.folder = folders.iter().find(|f| library::is_inside(&r.path, f)).cloned();
                r.shelf = r.folder.as_deref().and_then(|f| library::shelf(&r.path, f));
                r.folder.is_some() || r.single
            });
            // Re-adding the folder brings back everything in it.
            state.hidden.retain(|_, path| !library::is_inside(path, &key));
        }
        self.save()
    }

    pub fn add_files(&self, files: &[PathBuf]) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        for file in files {
            if !file.is_file() || !library::has_extension(file, &["cbz", "cbr", "cb7", "zip", "rar", "7z"]) {
                continue;
            }
            let path = library::absolute(file);
            let id = library::book_id(&path);
            let known = {
                let mut state = lock(&self.state);
                state.hidden.remove(&id);
                match state.books.get_mut(&id) {
                    Some(r) => {
                        r.missing = false;
                        true
                    }
                    None => false,
                }
            };
            if !known {
                let parsed = parse(&path);
                let mut state = lock(&self.state);
                let folder = state.folders.iter().find(|f| library::is_inside(&path, f)).cloned();
                let shelf = folder.as_deref().and_then(|f| library::shelf(&path, f));
                state.books.entry(id.clone()).or_insert_with(|| {
                    let mut record = Record {
                        single: folder.is_none(),
                        folder,
                        shelf,
                        path,
                        added_at: library::now(),
                        ..Record::default()
                    };
                    record.set_parsed(parsed);
                    record
                });
            }
            ids.push(id);
        }
        self.save()?;
        Ok(ids)
    }

    pub fn remove_book(&self, id: &str) -> Result<()> {
        {
            let mut state = lock(&self.state);
            let record = state.books.remove(id).ok_or_else(unknown)?;
            state.hidden.insert(id.to_owned(), library::normalise(&record.path));
        }
        self.forget_open(id);
        self.drop_cache(id);
        self.save()
    }

    pub fn scan(&self, progress: &(dyn Fn(ScanProgress) + Sync)) -> Result<()> {
        let _one_at_a_time = lock(&self.scanning);
        let (folders, known) = {
            let state = lock(&self.state);
            let known: BTreeMap<String, Record> = state.books.clone();
            (state.folders.clone(), known)
        };

        // id -> (path, folder it was found in)
        let mut found: BTreeMap<String, (String, String)> = BTreeMap::new();
        for folder in &folders {
            for path in library::walk_folder(folder) {
                found
                    .entry(library::book_id(&path))
                    .or_insert_with(|| (path, folder.clone()));
            }
        }

        let mut work: Vec<(String, String)> = Vec::new();
        let mut present: BTreeMap<&str, bool> = BTreeMap::new();
        for (id, record) in &known {
            let path = found.get(id).map_or(&record.path, |f| &f.0);
            let stamp = Stamp::of(Path::new(path)).ok();
            present.insert(id, stamp.is_some());
            if stamp.is_some_and(|s| s != record.stamp() || record.error.is_some()) {
                work.push((id.clone(), path.clone()));
            }
        }
        {
            let state = lock(&self.state);
            for (id, (path, _)) in &found {
                if !known.contains_key(id) && !state.hidden.contains_key(id) {
                    work.push((id.clone(), path.clone()));
                }
            }
        }

        // Missing flags and folder membership first: they are quick and the UI can show them.
        {
            let mut guard = lock(&self.state);
            let state = &mut *guard;
            for (id, record) in state.books.iter_mut() {
                if let Some(&there) = present.get(id.as_str()) {
                    record.missing = !there;
                }
                if let Some((path, folder)) = found.get(id) {
                    if state.folders.contains(folder) {
                        record.path = path.clone();
                        record.shelf = library::shelf(path, folder);
                        record.folder = Some(folder.clone());
                    }
                }
            }
        }

        let total = work.len() as u32;
        progress(ScanProgress { done: 0, total });
        let next = AtomicUsize::new(0);
        let done = Mutex::new(0u32);
        std::thread::scope(|scope| {
            for _ in 0..SCAN_THREADS.min(work.len()) {
                scope.spawn(|| {
                    while let Some((id, path)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let parsed = parse(path);
                        self.merge(id, path, found.get(id).map(|f| f.1.as_str()), known.contains_key(id), parsed);
                        let mut done = lock(&done);
                        *done += 1;
                        progress(ScanProgress { done: *done, total });
                    }
                });
            }
        });
        self.save()
    }

    /// Puts one scanned file into the library, respecting changes made meanwhile.
    fn merge(&self, id: &str, path: &str, folder: Option<&str>, was_known: bool, parsed: Parsed) {
        let mut state = lock(&self.state);
        let changed = match state.books.get(id) {
            Some(r) => r.stamp() != parsed.stamp,
            None => {
                let folder_gone = folder.is_none_or(|f| !state.folders.iter().any(|x| x == f));
                if was_known || folder_gone || state.hidden.contains_key(id) {
                    return;
                }
                let folder = folder.unwrap_or_default();
                state.books.insert(
                    id.to_owned(),
                    Record {
                        path: path.to_owned(),
                        folder: Some(folder.to_owned()),
                        shelf: library::shelf(path, folder),
                        added_at: library::now(),
                        ..Record::default()
                    },
                );
                false
            }
        };
        if let Some(record) = state.books.get_mut(id) {
            record.set_parsed(parsed);
        }
        drop(state);
        if changed {
            self.forget_open(id);
            self.drop_cache(id);
        }
    }

    fn record(&self, id: &str) -> Result<Record> {
        lock(&self.state).books.get(id).cloned().ok_or_else(unknown)
    }

    fn forget_open(&self, id: &str) {
        lock(&self.open).retain(|(i, _)| i != id);
    }

    fn drop_cache(&self, id: &str) {
        let _ = fs::remove_dir_all(self.cache.join("thumbs").join(id));
        let extract = book_lock(&self.extracting, id);
        let _busy = lock(&extract);
        let _ = fs::remove_dir_all(self.cache.join("books").join(id));
    }

    /// The opened archive for a book, from the small LRU if the file is unchanged.
    fn opened(&self, id: &str, path: &Path) -> Result<Arc<Opened>> {
        let stamp = Stamp::of(path)?;
        {
            let mut open = lock(&self.open);
            if let Some(at) = open.iter().position(|(i, o)| i == id && o.stamp == stamp) {
                let hit = open.remove(at);
                let opened = hit.1.clone();
                open.insert(0, hit);
                return Ok(opened);
            }
        }
        // Built outside the lock so a slow archive blocks nobody else.
        let opened = Arc::new(Opened::new(path)?);
        let mut open = lock(&self.open);
        open.retain(|(i, _)| i != id);
        open.insert(0, (id.to_owned(), opened.clone()));
        open.truncate(OPEN_ARCHIVES);
        Ok(opened)
    }

    fn book_dir(&self, id: &str) -> PathBuf {
        self.cache.join("books").join(id)
    }

    /// The manifest of an already unpacked, still current copy.
    fn manifest(&self, id: &str, stamp: Stamp) -> Option<Manifest> {
        let bytes = fs::read(self.book_dir(id).join("manifest.json")).ok()?;
        let m: Manifest = serde_json::from_slice(&bytes).ok()?;
        (m.size == stamp.size && m.mtime == stamp.mtime).then_some(m)
    }

    fn write_manifest(&self, dir: &Path, manifest: &Manifest) -> Result<()> {
        library::write_atomic(&dir.join("manifest.json"), &serde_json::to_vec(manifest)?, false)
            .context(archive::DISK)
    }

    /// Unpacks a RAR/7z book unless that is already done. Caller holds its extract lock.
    fn unpack(&self, id: &str, path: &Path, kind: Kind, stamp: Stamp) -> Result<Manifest> {
        let dir = self.book_dir(id);
        if let Some(m) = self.manifest(id, stamp) {
            if m.files.iter().all(|f| dir.join(f).is_file()) {
                return Ok(m);
            }
        }
        self.extractions.fetch_add(1, Ordering::Relaxed);
        let tmp = self.cache.join("books").join(format!("{id}.tmp"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).context(archive::DISK)?;
        let result = archive::extract(path, kind, &tmp, &archive::is_page).and_then(|files| {
            let manifest = Manifest { size: stamp.size, mtime: stamp.mtime, used: nanos(), files };
            self.write_manifest(&tmp, &manifest)?;
            let _ = fs::remove_dir_all(&dir);
            library::rename_retry(&tmp, &dir).context(archive::DISK)?;
            Ok(manifest)
        });
        match result {
            Ok(manifest) => {
                self.prune(id);
                Ok(manifest)
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp);
                Err(e)
            }
        }
    }

    /// Deletes all but the most recently opened unpacked books.
    fn prune(&self, keep: &str) {
        let Ok(entries) = fs::read_dir(self.cache.join("books")) else {
            return;
        };
        let mut books: Vec<(u64, String)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                if name == keep || name.ends_with(".tmp") {
                    return None;
                }
                let used = fs::read(e.path().join("manifest.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Manifest>(&b).ok())
                    .map_or(0, |m| m.used);
                Some((used, name))
            })
            .collect();
        books.sort_by(|a, b| b.cmp(a));
        for (_, id) in books.into_iter().skip(EXTRACTED_BOOKS - 1) {
            // A book that is busy right now is left alone.
            let extract = book_lock(&self.extracting, &id);
            let guard = extract.try_lock();
            if !matches!(guard, Err(TryLockError::WouldBlock)) {
                let _ = fs::remove_dir_all(self.book_dir(&id));
            }
        }
    }

    pub fn open_book(&self, id: &str) -> Result<BookDetail> {
        let record = self.record(id)?;
        let path = Path::new(&record.path);
        let opened = self.opened(id, path)?;
        let count = opened.page_count();

        let pages = if opened.kind == Kind::Zip {
            let mut dims = lock(&opened.dims);
            dims.get_or_insert_with(|| (0..count).map(|i| opened.zip_probe(i).info()).collect())
                .clone()
        } else {
            let extract = book_lock(&self.extracting, id);
            let _mine = lock(&extract);
            let mut manifest = self.unpack(id, path, opened.kind, opened.stamp)?;
            manifest.used = nanos();
            let dir = self.book_dir(id);
            self.write_manifest(&dir, &manifest)?;
            lock(&opened.dims)
                .get_or_insert_with(|| {
                    manifest
                        .files
                        .iter()
                        .map(|f| match fs::File::open(dir.join(f)) {
                            Ok(mut f) => images::probe_reader(&mut f as &mut dyn Read).info(),
                            Err(_) => PageInfo { width: 0, height: 0 },
                        })
                        .collect()
                })
                .clone()
        };

        // The file may have changed, or been repaired, since it was last scanned.
        let stale = record.stamp() != opened.stamp
            || record.error.is_some()
            || record.missing
            || record.page_count != pages.len() as u32;
        if stale {
            let parsed = parse(&record.path);
            if let Some(r) = lock(&self.state).books.get_mut(id) {
                r.set_parsed(parsed);
                r.page_count = pages.len() as u32;
                r.error = None;
                r.missing = false;
            }
            self.save()?;
        }
        let book = lock(&self.state).book(id).ok_or_else(unknown)?;
        Ok(BookDetail { book, pages })
    }

    fn page_bytes(&self, id: &str, path: &Path, index: u32) -> Result<Vec<u8>> {
        // Page turns in an unpacked RAR/7z book: no lock and no archive access.
        // Anything unexpected (pruned, replaced) falls through to the full path.
        if let Some(m) = self.manifest(id, Stamp::of(path)?) {
            if let Some(file) = m.files.get(index as usize) {
                if let Ok(bytes) = fs::read(self.book_dir(id).join(file)) {
                    return Ok(bytes);
                }
            }
        }
        let opened = self.opened(id, path)?;
        if opened.kind == Kind::Zip {
            return opened.zip_page(index as usize);
        }
        let extract = book_lock(&self.extracting, id);
        let _mine = lock(&extract);
        let manifest = self.unpack(id, path, opened.kind, opened.stamp)?;
        let file = manifest
            .files
            .get(index as usize)
            .ok_or_else(|| anyhow!("That page does not exist."))?;
        fs::read(self.book_dir(id).join(file)).context("This page could not be read.")
    }

    /// Original bytes and their mime type.
    pub fn page(&self, id: &str, index: u32) -> Result<(Vec<u8>, &'static str)> {
        let record = self.record(id)?;
        let bytes = self.page_bytes(id, Path::new(&record.path), index)?;
        let mime = images::mime(&bytes);
        Ok((bytes, mime))
    }

    /// The first page, without unpacking a whole RAR/7z book just for its cover.
    fn first_page(&self, id: &str, path: &Path) -> Result<Vec<u8>> {
        let opened = self.opened(id, path)?;
        match opened.inner_name(0) {
            Some(name) if self.manifest(id, opened.stamp).is_none() => {
                archive::read_entry(path, opened.kind, name)
            }
            _ => self.page_bytes(id, path, 0),
        }
    }

    fn cached_jpeg(
        &self,
        id: &str,
        name: &str,
        height: u32,
        source: impl FnOnce(&Path) -> Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let record = self.record(id)?;
        let path = Path::new(&record.path);
        // With the file gone, what was cached for it is still good.
        let stamp = Stamp::of(path).unwrap_or_else(|_| record.stamp());
        let dir = self.cache.join("thumbs").join(id);
        let file = dir.join(format!("{name}-{}.jpg", stamp.tag()));
        if let Ok(bytes) = fs::read(&file) {
            return Ok(bytes);
        }
        let thumbs = book_lock(&self.thumbing, id);
        let _mine = lock(&thumbs);
        if let Ok(bytes) = fs::read(&file) {
            return Ok(bytes);
        }
        let original = source(path)?;
        let jpeg = guard(|| images::jpeg(&original, height))?;
        // A cache that cannot be written is not a reason to show nothing.
        if fs::create_dir_all(&dir).is_ok() {
            let _ = library::write_atomic(&file, &jpeg, false);
        }
        Ok(jpeg)
    }

    /// JPEG, 240 px tall.
    pub fn thumb(&self, id: &str, index: u32) -> Result<Vec<u8>> {
        self.cached_jpeg(id, &format!("p{index}"), 240, |path| self.page_bytes(id, path, index))
    }

    /// JPEG of the first page, at most 720 px tall.
    pub fn cover(&self, id: &str) -> Result<Vec<u8>> {
        self.cached_jpeg(id, "cover", 720, |path| self.first_page(id, path))
    }

    pub fn save_progress(&self, id: &str, page: u32) -> Result<Book> {
        self.update(id, |record, p| {
            let last = record.page_count.saturating_sub(1);
            p.current_page = page.min(last);
            p.started = true;
            p.last_read_at = Some(library::now());
            if record.page_count > 0 && p.current_page == last {
                p.finished = true;
            }
        })
    }

    pub fn set_finished(&self, id: &str, finished: bool) -> Result<Book> {
        self.update(id, |_, p| {
            p.finished = finished;
            if !finished {
                p.current_page = 0;
                p.started = false;
            }
        })
    }

    pub fn toggle_bookmark(&self, id: &str, page: u32) -> Result<Book> {
        self.update(id, |record, p| {
            let page = page.min(record.page_count.saturating_sub(1));
            if !p.bookmarks.remove(&page) {
                p.bookmarks.insert(page);
            }
        })
    }

    pub fn log_reading(&self, date: &str, seconds: u32) -> Result<()> {
        let well_formed = date.len() == 10
            && date.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b'-',
                _ => b.is_ascii_digit(),
            });
        if !well_formed {
            bail!("The date must look like 2025-01-31.");
        }
        {
            let mut state = lock(&self.state);
            let day = state.days.entry(date.to_owned()).or_default();
            *day = day.saturating_add(seconds);
        }
        self.save()
    }

    pub fn settings(&self) -> serde_json::Value {
        lock(&self.state).settings.clone()
    }

    pub fn save_settings(&self, v: serde_json::Value) -> Result<()> {
        lock(&self.state).settings = v;
        self.save()
    }
}

fn unknown() -> anyhow::Error {
    anyhow!("That book is no longer in the library.")
}

fn nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// Reads what the library needs to know about one file. Never fails.
fn parse(path: &str) -> Parsed {
    let file = Path::new(path);
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stamp = Stamp::of(file).unwrap_or_default();
    match Opened::new(file) {
        Ok(opened) => {
            let info = opened.comicinfo(file).map(|x| meta::parse_comicinfo(&x));
            Parsed {
                meta: meta::describe(&stem, info),
                page_count: opened.page_count() as u32,
                error: None,
                stamp,
            }
        }
        Err(e) => Parsed {
            meta: meta::describe(&stem, None),
            page_count: 0,
            error: Some(e.to_string()),
            stamp,
        },
    }
}

#[cfg(test)]
mod tests;
