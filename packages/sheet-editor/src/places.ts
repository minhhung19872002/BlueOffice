/**
 * Where each sheet was left: its selection and how far it is scrolled. A sheet comes back as it
 * was; the file says it for each sheet when it is opened and is told when it is saved.
 */
import type {
  SheetHost,
  SheetPlace,
  SheetPlaces,
  SheetRange,
  WorkbookInfo,
} from '@blueoffice/platform';
import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { MAX_COL, MAX_ROW, rangeOf, single, type Selection } from './grid';
import { scrollGrid } from './rtl';

/** How far a sheet is scrolled, in points. */
export interface Scroll {
  x: number;
  y: number;
}

interface Kept {
  selection: Selection;
  /** `null`: not shown since the file was opened; `topLeft` says where it is. */
  scroll: Scroll | null;
  topLeft: [number, number];
}

type PlaceHost = Pick<SheetHost, 'exec' | 'hitTest' | 'rangeRect'>;
type SheetSummary = Pick<
  WorkbookInfo['sheets'][number],
  'name' | 'frozenRows' | 'frozenCols' | 'rtl'
>;

/** The selection of a sheet as the file has it. */
export function selectionOf(p: SheetPlace | undefined): Selection {
  if (!p) return single({ row: 0, col: 0 });
  const [r0, c0, r1, c1] = p.range;
  const active = { row: p.active[0], col: p.active[1] };
  // The active cell is a corner of a range dragged from it; else the range starts at its own.
  const row = active.row === r1 ? r1 : r0;
  const col = active.col === c1 ? c1 : c0;
  return {
    anchor: { row, col },
    focus: { row: row === r1 ? r0 : r1, col: col === c1 ? c0 : c1 },
    active,
  };
}

/** Wider and higher than a sheet of the largest cells, in points. */
const ALL = 1e9;

/** Where a cell starts across the view of `everything`. */
const startOf = (r: { x: number; w: number }, rtl: boolean | undefined) =>
  rtl ? ALL - r.x - r.w : r.x;

const everything = (sheet: number, scroll: Scroll) => ({
  sheet,
  scrollX: scroll.x,
  scrollY: scroll.y,
  width: ALL,
  height: ALL,
});

/** The first cell that scrolls: below and right of the frozen ones. */
const corner = (s: SheetSummary | undefined) => ({
  row: s?.frozenRows ?? 0,
  col: s?.frozenCols ?? 0,
});

/** How far to scroll for the cell `topLeft` to be the first one shown. */
export async function scrollTo(
  host: PlaceHost,
  sheet: number,
  info: SheetSummary | undefined,
  topLeft: [number, number],
): Promise<Scroll> {
  const c = corner(info);
  const [row, col] = [Math.max(topLeft[0], c.row), Math.max(topLeft[1], c.col)];
  if (row === c.row && col === c.col) return { x: 0, y: 0 };
  const all = everything(sheet, { x: 0, y: 0 });
  const [from, to] = await Promise.all([
    host.rangeRect(all, c.row, c.col, c.row, c.col),
    host.rangeRect(all, row, col, row, col),
  ]);
  return from && to
    ? {
        x: Math.max(0, startOf(to, info?.rtl) - startOf(from, info?.rtl)),
        y: Math.max(0, to.y - from.y),
      }
    : { x: 0, y: 0 };
}

/** One way of the least scrolling that shows `from..to`, in a view of `lo..hi`. */
const fit = (from: number, to: number, scroll: number, lo: number, hi: number) =>
  from - scroll < lo || to - from > hi - lo ? from - lo : to - scroll > hi ? to - hi : scroll;

/**
 * How far to scroll for `r` to be seen: the least from `scroll`, and its start when it is larger
 * than the view (`size`, points, with the headers). Whole rows and columns ask for one way only.
 */
export async function showScroll(
  host: Pick<PlaceHost, 'rangeRect'>,
  sheet: number,
  info: SheetSummary | undefined,
  r: SheetRange,
  scroll: Scroll,
  size: { w: number; h: number },
): Promise<Scroll> {
  const c = corner(info);
  const all = everything(sheet, { x: 0, y: 0 });
  const [origin, box] = await Promise.all([
    host.rangeRect(all, c.row, c.col, c.row, c.col),
    host.rangeRect(all, r.r0, r.c0, r.r1, r.c1),
  ]);
  if (!origin || !box) return scroll;
  const [left, start] = [startOf(origin, info?.rtl), startOf(box, info?.rtl)];
  // What is frozen is always there.
  const across = r.c0 >= c.col && !(r.c0 === 0 && r.c1 === MAX_COL);
  const down = r.r0 >= c.row && !(r.r0 === 0 && r.r1 === MAX_ROW);
  return {
    x: across ? Math.max(0, fit(start, start + box.w, scroll.x, left, size.w)) : scroll.x,
    y: down ? Math.max(0, fit(box.y, box.y + box.h, scroll.y, origin.y, size.h)) : scroll.y,
  };
}

/** The first cell shown of a sheet that is scrolled by `scroll`. */
export async function topLeftOf(
  host: PlaceHost,
  sheet: number,
  info: SheetSummary | undefined,
  scroll: Scroll,
): Promise<[number, number] | null> {
  const c = corner(info);
  if (scroll.x <= 0 && scroll.y <= 0) return [c.row, c.col];
  const at = await host.rangeRect(everything(sheet, { x: 0, y: 0 }), c.row, c.col, c.row, c.col);
  if (!at) return null;
  const hit = await host.hitTest(
    everything(sheet, scroll),
    info?.rtl ? at.x + at.w - 1 : at.x + 1,
    at.y + 1,
  );
  return 'row' in hit && 'col' in hit ? [hit.row, hit.col] : null;
}

/** Names after a sheet was renamed: which one became which, else `null`. */
export function renamed(before: string[], after: string[]): [string, string] | null {
  if (before.length !== after.length) return null;
  const changed = before.flatMap((n, i) => (n === after[i] ? [] : [i]));
  const at = changed[0];
  if (at === undefined || changed.length > 1) return null;
  return [before[at]!, after[at]!];
}

export interface PlacesOptions {
  host: PlaceHost | null;
  info: WorkbookInfo | null;
  sheet: number;
  selection: Selection;
  scroll: Scroll;
  /** CSS pixels per point. */
  scale: number;
  scroller: RefObject<HTMLElement | null>;
  /** The sheet whose size the scroller has: it is known some time after the sheet is shown. */
  laidOut: number | null;
  /** Room for a sheet to be scrolled that far (points): its place may be past the used cells. */
  makeRoom: (sheet: number, to: Scroll) => void;
}

export function usePlaces(o: PlacesOptions) {
  const { host, info, sheet, selection, scroll, scale, scroller, laidOut, makeRoom } = o;
  const kept = useRef(new Map<string, Kept>());
  const names = useRef<string[]>([]);
  const [goal, setGoal] = useState<(Scroll & { sheet: number }) | null>(null);
  const latest = useRef(info);
  const room = useRef(makeRoom);
  useEffect(() => {
    room.current = makeRoom;
  }, [makeRoom]);

  useEffect(() => {
    latest.current = info;
    const now = info?.sheets.map((s) => s.name) ?? [];
    const change = renamed(names.current, now);
    const was = change && kept.current.get(change[0]);
    if (change && was) {
      kept.current.delete(change[0]);
      kept.current.set(change[1], was);
    }
    // A new sheet does not take the place of a deleted one that had its name.
    for (const name of names.current) if (!now.includes(name)) kept.current.delete(name);
    names.current = now;
  }, [info]);

  // What the sheet that is shown looks like now.
  useEffect(() => {
    const name = info?.sheets[sheet]?.name;
    if (name === undefined || goal?.sheet === sheet) return;
    kept.current.set(name, { selection, scroll, topLeft: [0, 0] });
  }, [info, sheet, selection, scroll, goal]);

  // The place to scroll to is there once the sheet has its size.
  useEffect(() => {
    if (!goal || (goal.sheet === sheet && laidOut !== sheet)) return;
    const el = scroller.current;
    if (goal.sheet === sheet && el) {
      scrollGrid(el, goal.x * scale, goal.y * scale, latest.current?.sheets[sheet]?.rtl);
    }
    // eslint-disable-next-line react-hooks/set-state-in-effect -- once per sheet shown
    setGoal(null);
  }, [goal, sheet, laidOut, scale, scroller]);

  const bring = useCallback(
    (to: number, at: Kept | undefined, summary: SheetSummary | undefined) => {
      const go = (s: Scroll) => {
        if (s.x > 0 || s.y > 0) room.current(to, s);
        setGoal({ sheet: to, ...s });
      };
      if (!at) {
        go({ x: 0, y: 0 });
      } else if (at.scroll) {
        go(at.scroll);
      } else if (host) {
        void scrollTo(host, to, summary, at.topLeft)
          .then(go)
          .catch(() => {});
      }
    },
    [host],
  );

  /** The sheet `to` is shown: its selection, and it scrolls to where it was. */
  const enter = useCallback(
    (to: number): Selection => {
      const summary = latest.current?.sheets[to];
      const at = summary && kept.current.get(summary.name);
      bring(to, at, summary);
      return at?.selection ?? single({ row: 0, col: 0 });
    },
    [bring],
  );

  /** How far sheet `to` has to be scrolled to show `r`; `size`: of the view, in points. */
  const placeFor = useCallback(
    async (to: number, r: SheetRange, size: { w: number; h: number }): Promise<Scroll> => {
      const summary = latest.current?.sheets[to];
      const at = summary && kept.current.get(summary.name);
      let from: Scroll = { x: 0, y: 0 };
      if (to === sheet) from = scroll;
      else if (at?.scroll) from = at.scroll;
      else if (host && at) from = await scrollTo(host, to, summary, at.topLeft);
      return host ? showScroll(host, to, summary, r, from, size) : from;
    },
    [host, sheet, scroll],
  );
  /** Scrolls sheet `to` there, once it is shown. */
  const scrollSheet = useCallback((to: number, at: Scroll) => setGoal({ sheet: to, ...at }), []);

  /** Another workbook: the places of its file. Returns the sheet to show and its selection. */
  const opened = useCallback(
    (wb: WorkbookInfo, places: SheetPlaces | null): { sheet: number; selection: Selection } => {
      kept.current = new Map();
      names.current = wb.sheets.map((s) => s.name);
      places?.sheets?.forEach((p, i) => {
        const name = wb.sheets[i]?.name;
        if (name !== undefined)
          kept.current.set(name, { selection: selectionOf(p), scroll: null, topLeft: p.topLeft });
      });
      const active = places?.active ?? 0;
      const to = active < wb.sheets.length ? active : 0;
      const summary = wb.sheets[to];
      const at = summary && kept.current.get(summary.name);
      bring(to, at, summary);
      return { sheet: to, selection: at?.selection ?? single({ row: 0, col: 0 }) };
    },
    [bring],
  );

  /** Tells the workbook where its sheets are, for the file that is written next. */
  const store = useCallback(
    async (group: readonly number[]) => {
      if (!host || !info) return;
      const sheets = await Promise.all(
        info.sheets.map(async (s, i) => {
          const at = kept.current.get(s.name);
          if (!at?.scroll) return null;
          const r = rangeOf(at.selection);
          const topLeft = await topLeftOf(host, i, s, at.scroll);
          return {
            sheet: i,
            active: [at.selection.active.row, at.selection.active.col] as [number, number],
            range: [r.r0, r.c0, r.r1, r.c1] as [number, number, number, number],
            ...(topLeft ? { topLeft } : {}),
          };
        }),
      );
      const known = sheets.filter((p) => p !== null);
      await host.exec({ cmd: 'setPlaces', active: sheet, group: [...group], sheets: known });
    },
    [host, info, sheet],
  );

  return { enter, opened, store, placeFor, scrollSheet };
}
