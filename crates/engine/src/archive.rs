//! Comic archives: type detection by magic bytes, listing, reading and extraction.
//! Inner names are only ever used for filtering and sorting, never as filesystem paths.

use std::any::Any;
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use anyhow::{anyhow, bail, Result};
use sevenz_rust2::{EncoderMethod, EntryDecision};

use crate::images::{self, Probe};
use crate::PageInfo;

pub const DAMAGED: &str = "This file is damaged or is not a comic archive.";
pub const PASSWORD: &str = "This comic is password protected.";
pub const NO_PAGES: &str = "There are no pictures in this file.";
pub const EMPTY: &str = "This file is empty.";
pub const NOT_FOUND: &str = "The file could not be found. Is its drive connected?";
pub const UNREADABLE: &str = "This file could not be opened.";
pub const TOO_BIG: &str = "This comic contains a file that is too large to open.";
pub const DISK: &str = "The comic could not be unpacked. Is the disk full?";

/// Largest single page we are willing to hold in memory.
const MAX_ENTRY: u64 = 256 << 20;
/// Largest total size of an unpacked RAR/7z book.
const MAX_BOOK: u64 = 8 << 30;

/// The unrar library keeps its error state in a C++ global, so calls are serialised.
static RAR: Mutex<()> = Mutex::new(());

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Turns a panic inside a third-party parser into an ordinary "damaged file" error.
pub fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_: Box<dyn Any + Send>| Err(anyhow!(DAMAGED)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Zip,
    Rar,
    SevenZ,
}

/// Size and modification time, used to notice replaced files.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stamp {
    pub size: u64,
    pub mtime: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> Result<Stamp> {
        let m = fs::metadata(path).map_err(io_error)?;
        if !m.is_file() {
            bail!(NOT_FOUND);
        }
        let mtime = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        Ok(Stamp { size: m.len(), mtime })
    }

    pub fn tag(&self) -> String {
        format!("{:x}-{:x}", self.size, self.mtime)
    }
}

fn io_error(e: io::Error) -> anyhow::Error {
    match e.kind() {
        io::ErrorKind::NotFound => anyhow!(NOT_FOUND),
        _ => anyhow!(UNREADABLE),
    }
}

pub fn detect(path: &Path) -> Result<Kind> {
    let mut head = Vec::with_capacity(8);
    File::open(path)
        .map_err(io_error)?
        .take(8)
        .read_to_end(&mut head)
        .map_err(io_error)?;
    if head.is_empty() {
        bail!(EMPTY);
    }
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        Ok(Kind::Zip)
    } else if head.starts_with(b"Rar!\x1a\x07") {
        Ok(Kind::Rar)
    } else if head.starts_with(b"7z\xbc\xaf\x27\x1c") {
        Ok(Kind::SevenZ)
    } else {
        bail!(DAMAGED)
    }
}

fn components(name: &str) -> impl Iterator<Item = &str> {
    name.split(['/', '\\']).filter(|c| !c.is_empty())
}

fn is_junk(name: &str) -> bool {
    // "." and ".." are only path noise: names are never used as paths.
    let hidden = |c: &str| c.starts_with('.') && c != "." && c != "..";
    components(name).any(|c| hidden(c) || c.eq_ignore_ascii_case("__MACOSX"))
        || components(name)
            .last()
            .is_none_or(|c| c.eq_ignore_ascii_case("Thumbs.db"))
}

/// Lower-case extension of a page entry, if the entry is a page.
pub fn page_ext(name: &str) -> Option<&'static str> {
    if is_junk(name) || name.ends_with(['/', '\\']) {
        return None;
    }
    let ext = name.rsplit_once('.')?.1;
    ["jpg", "jpeg", "png", "gif", "webp", "bmp", "avif"]
        .into_iter()
        .find(|e| ext.eq_ignore_ascii_case(e))
}

pub fn is_page(name: &str) -> bool {
    page_ext(name).is_some()
}

fn is_comicinfo(name: &str) -> bool {
    !is_junk(name)
        && components(name)
            .last()
            .is_some_and(|c| c.eq_ignore_ascii_case("ComicInfo.xml"))
}

/// Natural, case-insensitive order: "page2" before "page10", folders kept together.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    fn key(s: &str) -> Vec<char> {
        s.chars()
            .flat_map(char::to_lowercase)
            .map(|c| if c == '/' || c == '\\' { '\0' } else { c })
            .collect()
    }
    fn digits(s: &[char], from: usize) -> (&[char], usize) {
        let end = from + s[from..].iter().take_while(|c| c.is_ascii_digit()).count();
        let run = &s[from..end];
        let zeros = run.iter().take_while(|c| **c == '0').count();
        (&run[zeros..], end)
    }
    let (x, y) = (key(a), key(b));
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let (m, ni) = digits(&x, i);
            let (n, nj) = digits(&y, j);
            let o = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
            if o != Ordering::Equal {
                return o;
            }
            i = ni;
            j = nj;
        } else {
            if x[i] != y[j] {
                return x[i].cmp(&y[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (x.len() - i).cmp(&(y.len() - j)).then_with(|| a.cmp(b))
}

fn read_capped(r: &mut dyn Read) -> io::Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    r.take(MAX_ENTRY + 1).read_to_end(&mut out)?;
    Ok((out.len() as u64 <= MAX_ENTRY).then_some(out))
}

// ---- RAR -------------------------------------------------------------------

fn rar_error(e: unrar::error::UnrarError) -> anyhow::Error {
    use unrar::error::Code;
    match e.code {
        Code::MissingPassword | Code::BadPassword => anyhow!(PASSWORD),
        Code::EOpen => anyhow!(UNREADABLE),
        _ => anyhow!(DAMAGED),
    }
}

fn rar_list(path: &Path) -> Result<Vec<String>> {
    let _serial = lock(&RAR);
    let mut names = Vec::new();
    let mut locked = false;
    for header in unrar::Archive::new(path).open_for_listing().map_err(rar_error)? {
        let header = header.map_err(rar_error)?;
        if header.is_directory() {
            continue;
        }
        let name = header.filename.to_string_lossy().into_owned();
        if header.is_encrypted() && (is_page(&name) || is_comicinfo(&name)) {
            bail!(PASSWORD);
        }
        locked |= header.is_encrypted();
        names.push(name);
    }
    // An encrypted archive with nothing to show is most usefully called locked.
    if locked && !names.iter().any(|n| is_page(n)) {
        bail!(PASSWORD);
    }
    Ok(names)
}

/// Walks a RAR once; `visit` receives each wanted file and returns false to stop.
fn rar_walk(
    path: &Path,
    want: &dyn Fn(&str) -> bool,
    visit: &mut dyn FnMut(&str, Vec<u8>) -> Result<bool>,
) -> Result<()> {
    let _serial = lock(&RAR);
    let mut archive = unrar::Archive::new(path)
        .open_for_processing()
        .map_err(rar_error)?;
    while let Some(file) = archive.read_header().map_err(rar_error)? {
        let header = file.entry();
        let name = header.filename.to_string_lossy().into_owned();
        archive = if !header.is_directory() && want(&name) {
            if header.is_encrypted() {
                bail!(PASSWORD);
            }
            if header.unpacked_size > MAX_ENTRY {
                bail!(TOO_BIG);
            }
            let (data, next) = file.read().map_err(rar_error)?;
            if !visit(&name, data)? {
                break;
            }
            next
        } else {
            file.skip().map_err(rar_error)?
        };
    }
    Ok(())
}

// ---- 7z --------------------------------------------------------------------

fn sz_error(e: sevenz_rust2::Error) -> anyhow::Error {
    use sevenz_rust2::Error as E;
    match e {
        E::PasswordRequired | E::MaybeBadPassword(_) => anyhow!(PASSWORD),
        E::FileOpen(io, _) => io_error(io),
        _ => anyhow!(DAMAGED),
    }
}

fn sz_list(path: &Path) -> Result<Vec<String>> {
    let archive = sevenz_rust2::Archive::open(path).map_err(sz_error)?;
    let encrypted = archive.blocks.iter().any(|b| {
        b.coders
            .iter()
            .any(|c| c.encoder_method_id() == EncoderMethod::ID_AES256_SHA256)
    });
    if encrypted {
        bail!(PASSWORD);
    }
    Ok(archive
        .files
        .iter()
        .filter(|f| !f.is_directory && !f.is_anti_item)
        .map(|f| f.name.clone())
        .collect())
}

fn sz_walk(
    path: &Path,
    want: &dyn Fn(&str) -> bool,
    visit: &mut dyn FnMut(&str, Vec<u8>) -> Result<bool>,
) -> Result<()> {
    let mut reader = sevenz_rust2::ArchiveReader::open(path, sevenz_rust2::Password::empty())
        .map_err(sz_error)?;
    let mut failure = None;
    let result = reader.for_each_entries_with_decision(|entry, data| {
        if entry.is_directory || entry.is_anti_item || !want(&entry.name) {
            return Ok(EntryDecision::Continue);
        }
        let step = match read_capped(data)? {
            Some(bytes) => visit(&entry.name, bytes),
            None => Err(anyhow!(TOO_BIG)),
        };
        Ok(match step {
            Ok(true) => EntryDecision::Continue,
            Ok(false) => EntryDecision::Stop,
            Err(e) => {
                failure = Some(e);
                EntryDecision::Stop
            }
        })
    });
    if let Some(e) = failure {
        return Err(e);
    }
    result.map_err(sz_error)
}

fn walk(
    path: &Path,
    kind: Kind,
    want: &dyn Fn(&str) -> bool,
    visit: &mut dyn FnMut(&str, Vec<u8>) -> Result<bool>,
) -> Result<()> {
    match kind {
        Kind::Rar => rar_walk(path, want, visit),
        Kind::SevenZ => sz_walk(path, want, visit),
        Kind::Zip => bail!(DAMAGED),
    }
}

/// Reads one named entry of a RAR or 7z archive.
pub fn read_entry(path: &Path, kind: Kind, name: &str) -> Result<Vec<u8>> {
    guard(|| {
        let mut found = None;
        walk(path, kind, &|n| n == name, &mut |_, data| {
            found = Some(data);
            Ok(false)
        })?;
        found.ok_or_else(|| anyhow!(DAMAGED))
    })
}

/// Unpacks every entry accepted by `want` into `dir` in one sequential pass and
/// returns the file names written there ("0000.jpg", ...) in page order.
pub fn extract(
    path: &Path,
    kind: Kind,
    dir: &Path,
    want: &dyn Fn(&str) -> bool,
) -> Result<Vec<String>> {
    guard(|| {
        let mut written: Vec<(String, usize)> = Vec::new();
        let mut total = 0u64;
        walk(path, kind, want, &mut |name, data| {
            total += data.len() as u64;
            if total > MAX_BOOK {
                bail!(TOO_BIG);
            }
            let seq = written.len();
            fs::write(dir.join(format!("part{seq}")), data).map_err(|_| anyhow!(DISK))?;
            written.push((name.to_owned(), seq));
            Ok(true)
        })?;
        written.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let mut names = Vec::with_capacity(written.len());
        for (index, (inner, seq)) in written.iter().enumerate() {
            let ext = page_ext(inner).unwrap_or("bin");
            let file = format!("{index:04}.{ext}");
            fs::rename(dir.join(format!("part{seq}")), dir.join(&file))
                .map_err(|_| anyhow!(DISK))?;
            names.push(file);
        }
        Ok(names)
    })
}

// ---- Opened archive --------------------------------------------------------

/// A file that is only held open while being read. A cached archive must not
/// stop the user renaming its folder or ejecting the drive.
struct LazyFile {
    path: PathBuf,
    slot: Arc<Mutex<Option<File>>>,
    pos: u64,
}

impl LazyFile {
    fn with<T>(&mut self, f: impl FnOnce(&mut File) -> io::Result<T>) -> io::Result<T> {
        let mut slot = lock(&self.slot);
        let file = match &mut *slot {
            Some(file) => file,
            empty => {
                let mut file = File::open(&self.path)?;
                file.seek(SeekFrom::Start(self.pos))?;
                empty.insert(file)
            }
        };
        f(file)
    }
}

impl Read for LazyFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.with(|f| f.read(buf))?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for LazyFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = self.with(|f| f.seek(to))?;
        Ok(self.pos)
    }
}

struct Zip {
    archive: Mutex<zip::ZipArchive<BufReader<LazyFile>>>,
    handle: Arc<Mutex<Option<File>>>,
}

impl Zip {
    /// Runs one operation on the archive and then closes the file.
    fn with<T>(&self, f: impl FnOnce(&mut zip::ZipArchive<BufReader<LazyFile>>) -> Result<T>) -> Result<T> {
        let mut archive = lock(&self.archive);
        let result = guard(|| f(&mut archive));
        *lock(&self.handle) = None;
        result
    }
}

enum Source {
    /// Pages are read straight out of the zip; the central directory is parsed once.
    Zip { zip: Box<Zip>, pages: Vec<usize> },
    /// RAR/7z: inner names in page order.
    Solid { names: Vec<String> },
}

pub struct Opened {
    pub kind: Kind,
    pub stamp: Stamp,
    source: Source,
    comicinfo: Option<String>,
    pub dims: Mutex<Option<Vec<PageInfo>>>,
}

impl Opened {
    pub fn new(path: &Path) -> Result<Opened> {
        guard(|| {
            let stamp = Stamp::of(path)?;
            let kind = detect(path)?;
            let (source, comicinfo) = match kind {
                Kind::Zip => open_zip(path)?,
                Kind::Rar | Kind::SevenZ => {
                    let mut all = if kind == Kind::Rar {
                        rar_list(path)?
                    } else {
                        sz_list(path)?
                    };
                    let comicinfo = all.iter().find(|n| is_comicinfo(n)).cloned();
                    all.retain(|n| is_page(n));
                    all.sort_by(|a, b| natural_cmp(a, b));
                    (Source::Solid { names: all }, comicinfo)
                }
            };
            let opened = Opened {
                kind,
                stamp,
                source,
                comicinfo,
                dims: Mutex::new(None),
            };
            if opened.page_count() == 0 {
                bail!(NO_PAGES);
            }
            Ok(opened)
        })
    }

    pub fn page_count(&self) -> usize {
        match &self.source {
            Source::Zip { pages, .. } => pages.len(),
            Source::Solid { names } => names.len(),
        }
    }

    pub fn inner_name(&self, index: usize) -> Option<&str> {
        match &self.source {
            Source::Solid { names } => names.get(index).map(String::as_str),
            Source::Zip { .. } => None,
        }
    }

    /// The raw ComicInfo.xml, if there is a readable one.
    pub fn comicinfo(&self, path: &Path) -> Option<Vec<u8>> {
        let name = self.comicinfo.as_deref()?;
        match &self.source {
            Source::Zip { zip, .. } => zip.with(|zip| {
                let file = zip.by_name(name)?;
                let mut out = Vec::new();
                file.take(1 << 20).read_to_end(&mut out)?;
                Ok(out)
            })
            .ok(),
            Source::Solid { .. } => read_entry(path, self.kind, name).ok(),
        }
    }

    /// Bytes of a page in a zip.
    pub fn zip_page(&self, index: usize) -> Result<Vec<u8>> {
        let Source::Zip { zip, pages } = &self.source else {
            bail!(DAMAGED);
        };
        let &entry = pages.get(index).ok_or_else(|| anyhow!("That page does not exist."))?;
        zip.with(|zip| {
            let mut file = zip.by_index(entry).map_err(|_| anyhow!("This page is damaged."))?;
            read_capped(&mut file)
                .map_err(|_| anyhow!("This page is damaged."))?
                .ok_or_else(|| anyhow!(TOO_BIG))
        })
    }

    /// Pixel size of a page in a zip, decompressing only as far as the image header.
    pub fn zip_probe(&self, index: usize) -> Probe {
        let Source::Zip { zip, pages } = &self.source else {
            return Probe::Unknown;
        };
        let Some(&entry) = pages.get(index) else {
            return Probe::Unknown;
        };
        zip.with(|zip| {
            let mut file = zip.by_index(entry)?;
            Ok(images::probe_reader(&mut file))
        })
        .unwrap_or(Probe::Unknown)
    }
}

fn open_zip(path: &Path) -> Result<(Source, Option<String>)> {
    let handle = Arc::new(Mutex::new(None));
    let file = LazyFile { path: path.to_owned(), slot: handle.clone(), pos: 0 };
    let zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|_| anyhow!(DAMAGED))?;
    let mut pages: Vec<(String, usize)> = Vec::new();
    let mut comicinfo = None;
    let mut locked = false;
    for i in 0..zip.len() {
        let Some(Ok(name)) = zip.name_for_index(i) else {
            continue;
        };
        let encrypted = zip.by_index_data(i).is_ok_and(|e| e.encrypted());
        locked |= encrypted;
        if is_page(&name) {
            if encrypted {
                bail!(PASSWORD);
            }
            pages.push((name.into_owned(), i));
        } else if comicinfo.is_none() && is_comicinfo(&name) {
            comicinfo = Some(name.into_owned());
        }
    }
    if locked && pages.is_empty() {
        bail!(PASSWORD);
    }
    pages.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    *lock(&handle) = None;
    let source = Source::Zip {
        zip: Box::new(Zip { archive: Mutex::new(zip), handle }),
        pages: pages.into_iter().map(|p| p.1).collect(),
    };
    Ok((source, comicinfo))
}
