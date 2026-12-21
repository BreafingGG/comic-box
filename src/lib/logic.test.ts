import { describe, expect, it } from "vitest";
import { buildSpreads, byName, duration, lastRead, matches, nextInSeries, readingWeek, spreadOf, wheelTurner } from "./logic";
import type { Book } from "./types";

const p = (n: number, wide: number[] = []) =>
  Array.from({ length: n }, (_, i) => (wide.includes(i) ? { width: 200, height: 100 } : { width: 100, height: 200 }));
const book = (o: Partial<Book>): Book => ({
  id: o.path ?? "x", path: "x", title: "X", series: null, issue: null, volume: null, authors: null, shelf: null, pageCount: 10,
  currentPage: 0, started: false, finished: false, addedAt: 0, lastReadAt: null, bookmarks: [], missing: false, error: null, manga: false, ...o,
});

describe("spreads", () => {
  it("keeps the cover alone and pairs the rest", () => expect(buildSpreads(p(6), true)).toEqual([[0], [1, 2], [3, 4], [5]]));
  it("shows a wide page alone", () => expect(buildSpreads(p(7, [2]), true)).toEqual([[0], [1], [2], [3, 4], [5, 6]]));
  it("handles unknown sizes, one page and none", () => {
    expect(buildSpreads([{ width: 0, height: 0 }], true)).toEqual([[0]]);
    expect(buildSpreads([], true)).toEqual([]);
  });
  it("finds the spread of a page", () => expect(spreadOf(buildSpreads(p(6), true), 4)).toBe(2));
});

describe("library", () => {
  const run = ["10", "2", "1"].map((issue) => book({ id: issue, title: "Moth", series: "Moth", issue }));
  it("sorts issues as numbers", () => expect([...run].sort(byName).map((b) => b.issue)).toEqual(["1", "2", "10"]));
  it("finds the next issue", () => {
    expect(nextInSeries(run, run[1])?.issue).toBe("10");
    expect(nextInSeries(run, run[0])).toBeNull();
  });
  it("finds the next issue when only one file names a volume, or by volume alone", () => {
    const a = book({ id: "a", series: "M", volume: "1", issue: "3" }), b = book({ id: "b", series: "M", issue: "4" });
    expect(nextInSeries([b, a], a)?.id).toBe("b");
    const v = ["2", "1", "10"].map((volume) => book({ id: volume, series: "B", volume }));
    expect(nextInSeries(v, v[0])?.id).toBe("10");
  });
  it("searches without caring about Turkish letters or case", () => {
    const b = book({ title: "Işık Şehri Öyküsü" });
    for (const q of ["isik", "IŞIK", "ışık şehri", "oyku", "ISIK"]) expect(matches(b, q), q).toBe(true);
    expect(matches(book({ title: "Ironwood" }), "ironwood")).toBe(true);
    expect(matches(book({ title: "INDIGO" }), "indigo")).toBe(true);
    expect(matches(b, "moth")).toBe(false);
  });
});

describe("time", () => {
  const now = new Date(2026, 11, 22, 10);
  it("keeps a streak going before today's reading", () => {
    const r = readingWeek([{ date: "2026-12-21", seconds: 600 }, { date: "2026-12-20", seconds: 60 }, { date: "2026-12-18", seconds: 60 }], now);
    expect(r.streak).toBe(2);
    expect(r.total).toBe(720);
    expect(r.week).toHaveLength(7);
  });
  it("words durations and dates", () => {
    expect(duration(4 * 3600 + 720)).toBe("4 h 12 min");
    expect(lastRead(new Date(2026, 11, 21, 23).getTime() / 1000, now)).toBe("Last read yesterday");
  });
});

describe("wheel", () => {
  const run = (events: [number, number][]) => { const w = wheelTurner(); return events.reduce((n, [t, d]) => n + w(d, t), 0); };
  const swipe = (start: number, peak: number): [number, number][] =>
    Array.from({ length: 63 }, (_, i) => [start + i * 16, i < 5 ? Math.round((peak * (i + 1)) / 5) : peak * Math.pow(0.94, i - 5)]);
  it("turns once for a swipe that coasts for a second", () => {
    for (const peak of [30, 90, 240]) expect(run(swipe(0, peak)), String(peak)).toBe(1);
  });
  it("turns once per mouse notch, also when spinning quickly", () => {
    expect(run([[0, 100], [400, 100], [800, 100]])).toBe(3);
    expect(run([[0, 120], [160, 120], [320, 120]])).toBe(3);
    expect(run([[0, -100], [400, -100]])).toBe(-2);
  });
  it("hears a second swipe during the first one's coasting", () => expect(run([...swipe(0, 120).filter(([t]) => t < 700), ...swipe(700, 120)])).toBe(2));
});
