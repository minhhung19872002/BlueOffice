/** The rows of the Home and Open pages made from the pinned and recent files. */
import type { FolderContents, RecentFile } from '@blueoffice/platform';
import type { FolderList, PinnedFile, RecentRow } from '@blueoffice/ui';

const APP_FILES: Readonly<Record<string, RegExp>> = {
  doc: /\.(docx?|docm|dotx?|dotm|odt|rtf|txt)$/i,
  sheet: /\.(xls[xmb]?|xlt[xm]?|ods|csv|slk|dif|prn|dbf)$/i,
  slide: /\.(pptx?|pptm|pot[xm]?|pps[xm]?|odp)$/i,
};

/** Not a file of one of the other apps (the web keeps one list for all). */
export function belongsTo(app: string, name: string): boolean {
  return (
    !!APP_FILES[app]?.test(name) ||
    !Object.entries(APP_FILES).some(([other, x]) => other !== app && x.test(name))
  );
}

/** The folder of a path, with its root; `''` when it names none. */
export function folderOf(path: string): string {
  const at = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  if (at < 0) return '';
  const folder = path.slice(0, at);
  return folder === '' || /^[a-z]:$/i.test(folder) ? path.slice(0, at + 1) : folder;
}

export type DayGroup = 'today' | 'yesterday' | 'week' | 'older';

/** Under which heading a time belongs, seen from `now`. */
export function dayGroup(at: number, now: number): DayGroup {
  const midnight = new Date(now).setHours(0, 0, 0, 0);
  if (at >= midnight) return 'today';
  const day = 86_400_000;
  if (at >= midnight - day) return 'yesterday';
  return at >= midnight - 7 * day ? 'week' : 'older';
}

/** Pinned files and the recent ones of the app, the newest first; pinned ones lead the groups. */
export function recentRows(
  app: string,
  recent: readonly RecentFile[],
  pinned: readonly PinnedFile[],
  now: number,
  text: { time: (at: number) => string; group: (g: DayGroup | 'pinned') => string },
): RecentRow[] {
  const opened = new Map(recent.map((r) => [r.path, r.openedAt]));
  const pins = new Set(pinned.map((p) => p.path));
  const row = (f: { name: string; path: string }, group: DayGroup | 'pinned'): RecentRow => {
    const at = opened.get(f.path);
    return {
      id: f.path,
      name: f.name,
      detail: folderOf(f.path),
      time: at === undefined ? '' : text.time(at),
      group: text.group(group),
      pinned: group === 'pinned',
    };
  };
  return [
    ...pinned.map((f) => row(f, 'pinned')),
    ...recent
      .filter((r) => !pins.has(r.path) && belongsTo(app, r.name))
      .sort((a, b) => b.openedAt - a.openedAt)
      .map((r) => row(r, dayGroup(r.openedAt, now))),
  ];
}

/** The folders the files lie in, in their order. */
export function foldersOf(rows: readonly RecentRow[]): { name: string; path: string }[] {
  const paths = [...new Set(rows.map((r) => folderOf(r.id)).filter(Boolean))];
  return paths.map((path) => ({ path, name: path.split(/[\\/]/).filter(Boolean).pop() ?? path }));
}

/** A folder as the list shows it. */
export function folderList(
  c: FolderContents,
  pinned: readonly PinnedFile[],
  time: (at: number) => string,
): FolderList {
  const pins = new Set(pinned.map((p) => p.path));
  return {
    path: c.path,
    up: c.up,
    folders: c.folders,
    files: c.files.map((f) => ({
      id: f.path,
      name: f.name,
      time: f.modified === null ? '' : time(f.modified),
      pinned: pins.has(f.path),
    })),
  };
}
