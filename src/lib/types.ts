export interface Book {
  id: string; path: string; title: string; series: string | null; issue: string | null; volume: string | null;
  authors: string | null; shelf: string | null; pageCount: number; currentPage: number; started: boolean; finished: boolean;
  addedAt: number; lastReadAt: number | null; bookmarks: number[]; missing: boolean; error: string | null; manga: boolean;
}
export interface DayStat { date: string; seconds: number }
export interface Library { books: Book[]; folders: string[]; days: DayStat[] }
export interface PageInfo { width: number; height: number }
export interface BookDetail { book: Book; pages: PageInfo[] }
export interface Rect { x: number; y: number; w: number; h: number }
export interface ScanProgress { done: number; total: number }

export type Mode = "color" | "ink" | "soft" | "night" | "sepia";
export type EyeMode = Exclude<Mode, "color">;
export type Layout = "single" | "double" | "scroll";
export type Fit = "page" | "width";
export interface Settings {
  mode: Mode; eyeMode: EyeMode; brightness: number; layout: Layout; fit: Fit; pace: number;
  /** Reading direction chosen by hand, per book. Otherwise the file's own setting applies. */
  rtl: Record<string, boolean>;
}
export interface Place { name: string; path: string }
export interface Listing { folders: Place[]; comics: number }
