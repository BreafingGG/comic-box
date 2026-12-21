# Comic Box contract

Desktop comic reader (Windows + macOS). Offline, no account. Comic files are read-only: never write to, move or delete them.
Tauri 2 shell in `src-tauri`, Svelte 5 UI in `src`, plain Rust in `crates/engine` and `crates/panels` (no Tauri dependency there).
All structs crossing to the UI: `#[derive(Serialize, Clone)] #[serde(rename_all = "camelCase")]`.

## crates/engine

```rust
pub struct Engine; // Send + Sync, shared behind Arc, all methods take &self

pub struct Book { id: String, path: String, title: String, series: Option<String>, issue: Option<String>, volume: Option<String>,
  authors: Option<String>, shelf: Option<String>, page_count: u32, current_page: u32 /* 0-based */, started: bool, finished: bool,
  added_at: i64, last_read_at: Option<i64> /* unix seconds */, bookmarks: Vec<u32>, missing: bool, error: Option<String>, manga: bool }
pub struct Library { books: Vec<Book>, folders: Vec<String>, days: Vec<DayStat> }
pub struct DayStat { date: String /* YYYY-MM-DD, supplied by UI */, seconds: u32 }
pub struct PageInfo { width: u32, height: u32 }  // 0,0 when unknown
pub struct BookDetail { book: Book, pages: Vec<PageInfo> }
pub struct ScanProgress { done: u32, total: u32 }

impl Engine {
  pub fn open(data_dir: &Path, cache_dir: &Path) -> anyhow::Result<Engine>;
  pub fn library(&self) -> Library;
  pub fn add_folder(&self, folder: &Path) -> Result<()>;       // records it; caller then runs scan
  pub fn remove_folder(&self, folder: &str) -> Result<()>;     // forgets its books from the library; progress is kept if re-added
  pub fn add_files(&self, files: &[PathBuf]) -> Result<Vec<String>>; // ids; existing book returns same id
  pub fn remove_book(&self, id: &str) -> Result<()>;           // library entry only, never the file
  pub fn scan(&self, progress: &(dyn Fn(ScanProgress) + Sync)) -> Result<()>;
  pub fn open_book(&self, id: &str) -> Result<BookDetail>;
  pub fn page(&self, id: &str, index: u32) -> Result<(Vec<u8>, &'static str)>;  // original bytes, mime by magic bytes
  pub fn thumb(&self, id: &str, index: u32) -> Result<Vec<u8>>; // JPEG, 240px tall
  pub fn cover(&self, id: &str) -> Result<Vec<u8>>;             // JPEG, 720px tall max
  pub fn save_progress(&self, id: &str, page: u32) -> Result<Book>; // sets started, last_read_at, finished when last page reached
  pub fn set_finished(&self, id: &str, finished: bool) -> Result<Book>; // false also resets current_page and started
  pub fn toggle_bookmark(&self, id: &str, page: u32) -> Result<Book>;
  pub fn log_reading(&self, date: &str, seconds: u32) -> Result<()>;
  pub fn settings(&self) -> serde_json::Value;                  // {} by default, opaque to the engine
  pub fn save_settings(&self, v: serde_json::Value) -> Result<()>;
}
```

Rules
- Extensions: cbz cbr cb7 zip rar 7z (last three only via add_files, folders scan cb* only). Real type comes from magic bytes; many .cbr are zips.
- Pages: jpg jpeg png gif webp bmp avif. Skip `__MACOSX`, dotfiles, `Thumbs.db`, directories. Natural, case-insensitive sort on the full inner path (page2 < page10).
- ZIP pages are read directly. RAR and 7z may be solid: on first open extract once, sequentially, to `cache_dir/books/<id>/NNNN.<ext>` (never use inner names as paths: zip-slip), then read from there. Extract to a temp dir and rename so a crash leaves no half cache. Keep the 6 most recently opened extracted books.
- Two concurrent requests for the same book must not extract twice. Slow work on one book must not block `library()` or other books.
- Covers and thumbs cached on disk. Cover = first page. AVIF cannot be decoded: `thumb`/`cover` return Err, the UI falls back.
- id: stable hash of the normalised path (hex, own FNV-1a 64 is fine; std's hasher is not stable across versions).
- scan: walks folders recursively, adds new, marks vanished `missing` (clears when back), re-reads files whose size/mtime changed, parses on up to 4 threads. A corrupt file becomes a Book with `error` (plain sentence for a reader), never aborts the scan. One unavailable folder (unplugged drive) marks missing and does not fail.
- shelf: name of the first subfolder below the library folder; None for files in its root or added singly.
- Metadata: ComicInfo.xml (Title, Series, Number, Volume, Writer+Penciller joined, Manga=Yes|YesAndRightToLeft) else filename: "Moth Signal 003 (2024) (Digital).cbz" -> series "Moth Signal", issue "3"; "Berserk v01" -> volume "1". `title` is what to display as the main name: series if known, else cleaned filename. Unicode filenames must work (Turkish İ ş ğ).
- State: `data_dir/library.json`, written to a temp file then renamed. If unreadable, move aside to library.broken.json and start empty.

## crates/panels

```rust
pub struct Rect { x: f32, y: f32, w: f32, h: f32 } // fractions 0..1 of the page
pub fn detect(image_bytes: &[u8], rtl: bool) -> Vec<Rect>; // reading order; empty when unsure or undecodable
```

## Tauri commands (src-tauri, camelCase args) and events

get_library, add_folder{path}, remove_folder{path}, add_files{paths}->ids, remove_book{id}, rescan, open_book{id}, save_progress{id,page},
set_finished{id,finished}, toggle_bookmark{id,page}, get_panels{id,page,rtl}, log_reading{date,seconds}, get_settings, save_settings{settings}, take_opened_files->paths
Events: `library-changed`, `scan-progress` ScanProgress, `open-files` string[]
Images: `convertFileSrc("page/<id>/<n>" | "thumb/<id>/<n>" | "cover/<id>", "comic")`
