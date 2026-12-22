import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import type { Book, BookDetail, Library, Listing, Place, Rect, ScanProgress, Settings } from "./types";

const real = {
  library: () => invoke<Library>("get_library"),
  addFolder: (path: string) => invoke<void>("add_folder", { path }),
  removeFolder: (path: string) => invoke<void>("remove_folder", { path }),
  addFiles: (paths: string[]) => invoke<string[]>("add_files", { paths }),
  removeBook: (id: string) => invoke<void>("remove_book", { id }),
  rescan: () => invoke<void>("rescan"),
  openBook: (id: string) => invoke<BookDetail>("open_book", { id }),
  saveProgress: (id: string, page: number) => invoke<Book>("save_progress", { id, page }),
  setFinished: (id: string, finished: boolean) => invoke<Book>("set_finished", { id, finished }),
  toggleBookmark: (id: string, page: number) => invoke<Book>("toggle_bookmark", { id, page }),
  panels: (id: string, page: number, rtl: boolean) => invoke<Rect[]>("get_panels", { id, page, rtl }),
  logReading: (date: string, seconds: number) => invoke<void>("log_reading", { date, seconds }),
  settings: () => invoke<Partial<Settings>>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  takeOpenedFiles: () => invoke<string[]>("take_opened_files"),
  image: (kind: "page" | "thumb" | "cover", id: string, page?: number) =>
    convertFileSrc(page === undefined ? `${kind}/${id}` : `${kind}/${id}/${page}`, "comic"),
  pickFolder: async () => (await open({ directory: true, title: "Choose your comics folder" })) as string | null,
  pickFiles: async () =>
    ((await open({ multiple: true, title: "Open comics", filters: [{ name: "Comics", extensions: ["cbz", "cbr", "cb7", "zip", "rar", "7z"] }] })) ?? []) as string[],
  onLibraryChanged: (f: () => void) => void listen("library-changed", f),
  onScan: (f: (p: ScanProgress) => void) => void listen<ScanProgress>("scan-progress", (e) => f(e.payload)),
  onOpenFiles: (f: (paths: string[]) => void) => void listen<string[]>("open-files", (e) => f(e.payload)),
  onDrop: (hover: (on: boolean) => void, drop: (paths: string[]) => void) =>
    void getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter") hover(true);
      else if (payload.type === "leave") hover(false);
      else if (payload.type === "drop") { hover(false); drop(payload.paths); }
    }),
  storageAccess: () => invoke<boolean>("storage_access"),
  askStorage: () => invoke<void>("ask_storage"),
  storageRoots: () => invoke<Place[]>("storage_roots"),
  listFolder: (path: string) => invoke<Listing>("list_folder", { path }),
  setBars: (color: string, light: boolean, hidden: boolean) => invoke<void>("set_bars", { color, light, hidden }),
  /** MainActivity.kt calls this when Android's Back is used. False means there was nothing to close. */
  onBack: (f: () => boolean) => void ((window as unknown as { comicBoxBack: () => boolean }).comicBoxBack = f),
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
  isFullscreen: () => getCurrentWindow().isFullscreen(),
  setFullscreen: (on: boolean) => getCurrentWindow().setFullscreen(on),
};
export type Api = typeof real;

/** `npm run dev` in a plain browser gets sample data, so screens can be worked on without the app. */
export const api: Api = isTauri() || !import.meta.env.DEV ? real : (await import("./mock")).mock;
export const isMac = navigator.userAgent.includes("Mac");
export const isAndroid = navigator.userAgent.includes("Android");
