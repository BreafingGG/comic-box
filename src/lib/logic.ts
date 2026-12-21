import type { Book, DayStat, PageInfo } from "./types";

/** Groups pages into what is shown at once. The cover and wide pages stand alone. */
export function buildSpreads(pages: PageInfo[], double: boolean): number[][] {
  if (!double) return pages.map((_, i) => [i]);
  const wide = (i: number) => pages[i].width > pages[i].height;
  const out: number[][] = [];
  let i = 0;
  while (i < pages.length) {
    if (i === 0 || wide(i) || i + 1 >= pages.length || wide(i + 1)) { out.push([i]); i += 1; }
    else { out.push([i, i + 1]); i += 2; }
  }
  return out;
}

export const spreadOf = (spreads: number[][], page: number) =>
  Math.max(0, spreads.findIndex((s) => s.includes(page)));

export function subtitle(b: Book): string {
  const parts: string[] = [];
  if (b.volume) parts.push(`Volume ${b.volume}`);
  if (b.issue) parts.push(`Issue ${b.issue}`);
  return parts.join(", ");
}

export const progress = (b: Book) =>
  b.finished ? 1 : b.started && b.pageCount > 1 ? b.currentPage / (b.pageCount - 1) : 0;

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
export const byName = (a: Book, b: Book) =>
  collator.compare(a.title, b.title) || (a.volume && b.volume ? collator.compare(a.volume, b.volume) : 0) ||
  collator.compare(a.issue ?? "", b.issue ?? "") || collator.compare(a.path, b.path);

/** The next issue of the same series, if it is in the library. Files often disagree about naming a volume, so it only counts when both do. */
export function nextInSeries(books: Book[], current: Book): Book | null {
  if (!current.series) return null;
  const order = (a: Book, b: Book) =>
    (a.volume && b.volume ? collator.compare(a.volume, b.volume) : 0) || collator.compare(a.issue ?? "", b.issue ?? "");
  return books
    .filter((b) => b.series === current.series && !b.missing && !b.error && order(b, current) > 0)
    .reduce<Book | null>((best, b) => (!best || order(b, best) < 0 ? b : best), null);
}

const fold = (s: string) =>
  s.toLocaleLowerCase("tr").normalize("NFD").replace(/\p{M}/gu, "").replace(/ı/g, "i");
export function matches(b: Book, query: string): boolean {
  const hay = fold([b.title, b.series, b.issue, b.volume, b.authors, b.shelf].filter(Boolean).join(" "));
  return fold(query).split(/\s+/).filter(Boolean).every((w) => hay.includes(w));
}

export function dayKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** Last seven days, oldest first, and how many days in a row have reading. Today may still be empty. */
export function readingWeek(days: DayStat[], now = new Date()) {
  const by = new Map(days.map((d) => [d.date, d.seconds]));
  const at = (back: number) => by.get(dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - back))) ?? 0;
  const week = Array.from({ length: 7 }, (_, i) => {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (6 - i));
    return { seconds: at(6 - i), label: date.toLocaleDateString(undefined, { weekday: "short" }) };
  });
  let streak = 0;
  for (let back = at(0) > 0 ? 0 : 1; at(back) > 0; back++) streak++;
  return { week, streak, total: week.reduce((s, d) => s + d.seconds, 0) };
}

export function duration(seconds: number): string {
  const m = Math.round(seconds / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h} h ${m % 60} min` : `${h} h`;
}

export function lastRead(unix: number | null, now = new Date()): string {
  if (!unix) return "";
  const then = new Date(unix * 1000);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((start(now) - start(then)) / 86400000);
  if (days <= 0) return "Last read today";
  if (days === 1) return "Last read yesterday";
  if (days < 30) return `Last read ${days} days ago`;
  return `Last read ${then.toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" })}`;
}

/**
 * Turns wheel movement into page turns: one per touchpad swipe, however long it coasts, and one per notch of a mouse wheel.
 * Feed it every wheel event; it answers 1, -1 or 0.
 */
export function wheelTurner() {
  let at = -Infinity, size = 0, sum = 0, armed = true, rest = -Infinity;
  return (delta: number, time: number): 1 | -1 | 0 => {
    const now = Math.abs(delta);
    const pause = time - at > 200;
    const notch = now >= 100 && now === size; // coasting shrinks a little each time, a mouse wheel repeats exactly
    const push = now > 30 && now > size * 1.5;
    at = time; size = now;
    if (pause) { armed = true; sum = 0; }
    else if (!armed && time > rest && (notch || push)) { armed = true; sum = 0; }
    sum += delta;
    if (!armed || Math.abs(sum) < 20) return 0;
    armed = false; rest = time + 150;
    return sum > 0 ? 1 : -1;
  };
}
