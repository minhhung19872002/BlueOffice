/** The data sources queries were made from on this device (Data ▸ Recent Sources). */
import type { QuerySourceKind } from './queryModel';

export interface RecentSource {
  kind: QuerySourceKind;
  /** Path or name of the file / folder, or the address of the page. */
  key: string;
}

const KEY = 'blueoffice.sheet.recentSources';
const MAX = 20;
const KINDS: readonly string[] = ['csv', 'json', 'xml', 'workbook', 'folder', 'web'];

export function recentSources(): RecentSource[] {
  let stored: unknown = [];
  try {
    stored = JSON.parse(localStorage.getItem(KEY) ?? '[]');
  } catch {
    // Unreadable or no storage: none.
  }
  if (!Array.isArray(stored)) return [];
  return stored
    .filter((x): x is RecentSource => {
      const s = x as Partial<RecentSource> | null;
      return typeof s?.key === 'string' && s.key !== '' && KINDS.includes(String(s.kind));
    })
    .slice(0, MAX);
}

/** Puts `s` on top of the list. */
export function rememberSource(s: RecentSource): void {
  const list = [s, ...recentSources().filter((x) => x.kind !== s.kind || x.key !== s.key)];
  try {
    localStorage.setItem(KEY, JSON.stringify(list.slice(0, MAX)));
  } catch {
    // No storage: not remembered.
  }
}
