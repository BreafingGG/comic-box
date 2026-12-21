import { api, isAndroid } from "./api";
import type { Book, BookDetail, Library, Mode, ScanProgress, Settings } from "./types";

export type View = "home" | "library" | "shelves";
export type Filter = "all" | "unread" | "reading" | "finished";

// A phone is too small for two pages side by side; a tablet is not.
const small = isAndroid && Math.min(screen.width, screen.height) < 600;
const defaults: Settings = { mode: "color", eyeMode: "soft", brightness: 1, layout: small ? "single" : "double", fit: "page", pace: 5, rtl: {} };

export const app = $state({
  ready: false,
  library: { books: [], folders: [], days: [] } as Library,
  settings: { ...defaults },
  view: "home" as View,
  filter: "all" as Filter,
  shelf: null as string | null,
  query: "",
  reading: null as BookDetail | null,
  scan: null as ScanProgress | null,
  dropping: false,
  settingsOpen: false,
  notice: "",
  /** Set while the phone's folder list is open; call it with the folder that was chosen. */
  picker: null as ((path: string | null) => void) | null,
});

/** Android's back button asks the newest screen first. A handler returns false when it has nothing to close. */
const backs: (() => boolean)[] = [];
export function onBack(f: () => boolean) {
  backs.push(f);
  return () => void backs.splice(backs.indexOf(f), 1);
}
export function goBack() { if (![...backs].reverse().some((f) => f())) void api.exit(); }

let noticeTimer = 0;
export function notify(text: unknown) {
  app.notice = String(text).replace(/^Error: /, "");
  clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => (app.notice = ""), 5000);
}
/** Runs something the reader asked for and shows a message if it fails. */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try { return await work(); } catch (e) { notify(e); }
}

let saveTimer = 0;
export function saveSettings() {
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => void api.saveSettings($state.snapshot(app.settings)).catch(notify), 250);
}
export function setMode(mode: Mode) {
  app.settings.mode = mode;
  if (mode !== "color") app.settings.eyeMode = mode;
  saveSettings();
}
export const toggleReadingMode = () => setMode(app.settings.mode === "color" ? app.settings.eyeMode : "color");

export async function refresh() { app.library = await api.library(); }
export function patch(book: Book) {
  const i = app.library.books.findIndex((b) => b.id === book.id);
  if (i >= 0) app.library.books[i] = book;
  if (app.reading?.book.id === book.id) app.reading.book = book;
}

let opening = 0;
export async function openBook(id: string) {
  const turn = ++opening;
  const detail = await attempt(() => api.openBook(id));
  if (detail && turn === opening) app.reading = detail;
}
export async function closeBook() { opening++; app.reading = null; await attempt(refresh); }

export async function addFolder(path?: string | null) {
  path ??= isAndroid ? await new Promise<string | null>((done) => (app.picker = done)) : await attempt(api.pickFolder);
  if (path) await attempt(() => api.addFolder(path!));
  await attempt(refresh);
}
const isComic = (p: string) => /\.(cbz|cbr|cb7|zip|rar|7z)$/i.test(p);
export async function openPaths(paths: string[]) {
  const files = paths.filter(isComic);
  // Anything without a comic extension that was dropped is treated as a folder; the app says so if it isn't one.
  for (const folder of paths.filter((p) => !isComic(p))) await addFolder(folder);
  if (!files.length) return;
  const ids = await attempt(() => api.addFiles(files));
  await attempt(refresh);
  if (ids?.length === 1 || (ids?.length && files.length === 1)) await openBook(ids[0]);
}

export async function start() {
  const [settings] = await Promise.all([api.settings().catch(() => ({})), attempt(refresh)]);
  Object.assign(app.settings, defaults, settings);
  app.ready = true;
  api.onLibraryChanged(() => void attempt(refresh));
  api.onScan((p) => (app.scan = p.done < p.total ? p : null));
  api.onOpenFiles((paths) => void openPaths(paths));
  const takeOpened = async () => { const files = (await attempt(api.takeOpenedFiles)) ?? []; if (files.length) await openPaths(files); };
  if (isAndroid) {
    api.onBack(goBack);
    // Comics opened from another app, and ones added while we were away.
    document.addEventListener("visibilitychange", () => { if (!document.hidden) { void takeOpened(); if (!app.reading) void api.rescan().catch(() => {}); } });
  } else api.onDrop((on) => (app.dropping = on), (paths) => void openPaths(paths));
  await takeOpened();
}
