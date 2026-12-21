import type { Api } from "./api";
import type { Book, Settings } from "./types";
import { dayKey } from "./logic";

const now = Date.now() / 1000;
const mk = (art: string, title: string, issue: string, shelf: string, count: number, at: number, o: Partial<Book> = {}): Book => ({
  id: art + issue, path: `C:/Comics/${shelf}/${title} ${issue}.cbz`, title, series: title, issue, volume: null, authors: null, shelf, pageCount: count,
  currentPage: at, started: at > 0, finished: false, addedAt: now - 9e5, lastReadAt: at ? now - 86400 * (1 + count % 5) : null, bookmarks: [], missing: false, error: null, manga: false, ...o,
});
const empty = new URLSearchParams(location.search).has("empty");
let books: Book[] = empty ? [] : [
  mk("moth", "Moth Signal", "3", "Mystery", 40, 11, { lastReadAt: now - 7e4, volume: "1", authors: "Marcus Vance, Elena Thorne", bookmarks: [4, 11] }),
  mk("moth", "Moth Signal", "4", "Mystery", 24, 0), mk("fox", "Paper Fox", "2", "Mystery", 18, 5), mk("bus", "Night Bus", "5", "Sci-Fi", 26, 3),
  mk("crow", "Kettle & Crow", "2", "Mystery", 22, 9), mk("tide", "Low Tide", "3", "Adventure", 30, 12), mk("glass", "The Glass Desert", "1", "Adventure", 20, 6),
  mk("iron", "Ironwood", "7", "Indie Manga", 250, 90, { manga: true }), mk("orbit", "Red Orbit", "1", "Sci-Fi", 20, 19, { finished: true }),
  mk("bad", "Broken", "1", "Sci-Fi", 0, 0, { error: "This file is damaged and can't be opened." }),
];
let allowed = false;
const find = (id: string) => books.find((b) => b.id === id)!;
const wait = () => new Promise<void>((r) => setTimeout(r, 20));
export const mock: Api = {
  library: async () => ({ books: structuredClone(books), folders: empty ? [] : ["C:/Comics"], days: empty ? [] : [1500, 2400, 900, 0, 3100, 2700, 4300].map((seconds, i) => ({ date: dayKey(new Date(Date.now() - (6 - i) * 864e5)), seconds })) }),
  addFolder: wait, removeFolder: wait, addFiles: async () => [books[0].id], removeBook: async (id) => void (books = books.filter((b) => b.id !== id)), rescan: wait,
  openBook: async (id) => ({ book: structuredClone(find(id)), pages: Array.from({ length: find(id).pageCount }, (_, i) => (i === 20 ? { width: 1600, height: 1200 } : { width: 800, height: 1200 })) }),
  saveProgress: async (id, page) => ({ ...Object.assign(find(id), { currentPage: page, started: true, lastReadAt: Date.now() / 1000 }) }),
  setFinished: async (id, finished) => ({ ...Object.assign(find(id), finished ? { finished } : { finished, started: false, currentPage: 0 }) }),
  toggleBookmark: async (id, page) => { const b = find(id); b.bookmarks = b.bookmarks.includes(page) ? b.bookmarks.filter((x) => x !== page) : [...b.bookmarks, page].sort((a, c) => a - c); return structuredClone(b); },
  panels: async (_id, page) => page === 0 ? [] : page % 2 ? [{ x: .04, y: .03, w: .92, h: .29 }, { x: .04, y: .33, w: .56, h: .32 }, { x: .62, y: .33, w: .34, h: .32 }, { x: .04, y: .67, w: .92, h: .3 }]
    : [{ x: .04, y: .03, w: .92, h: .39 }, { x: .04, y: .43, w: .45, h: .26 }, { x: .51, y: .43, w: .45, h: .26 }, { x: .04, y: .7, w: .92, h: .27 }],
  logReading: async () => {}, settings: async () => JSON.parse(localStorage.getItem("s") ?? "{}") as Partial<Settings>, saveSettings: async (s) => localStorage.setItem("s", JSON.stringify(s)),
  takeOpenedFiles: async () => [],
  image: (kind, id, page) => `/fixtures/out/${kind === "cover" || page === 0 ? id.replace(/\d+$/, "") : `p${(((page ?? 1) - 1) % 6) + 1}`}.jpg`,
  pickFolder: async () => null, pickFiles: async () => [], onLibraryChanged: () => {}, onScan: () => {}, onOpenFiles: () => {}, onDrop: () => {},
  storageAccess: async () => allowed, askStorage: async () => { allowed = true; document.dispatchEvent(new Event("visibilitychange")); },
  storageRoots: async () => [{ name: "This device", path: "/phone" }],
  listFolder: async (path) => ({ folders: path.split("/").length > 3 ? [] : ["Comics", "Documents", "Download", "Pictures"].map((name) => ({ name, path: `${path}/${name}` })), comics: path.endsWith("Comics") ? 8 : 0 }),
  setBars: async () => {}, onBack: (f) => { window.addEventListener("keydown", (e) => { if (e.key === "Backspace") f(); }); }, exit: wait,
  minimize: wait, toggleMaximize: wait, close: wait, isFullscreen: async () => !!document.fullscreenElement,
  setFullscreen: async (on) => void (on ? await document.documentElement.requestFullscreen() : await document.exitFullscreen()),
};
