import type { PageSetupSpec } from '@blueoffice/platform';

const KEY = 'bluedoc.pageSetup.default';
const SIZES = [
  'width',
  'height',
  'marginTop',
  'marginBottom',
  'marginLeft',
  'marginRight',
  'header',
  'footer',
  'columns',
  'columnSpace',
] as const;

/** Page Setup › Set As Default: the page new blank documents start with (this device). */
export function loadPageDefaults(): PageSetupSpec | null {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<PageSetupSpec> | null;
    if (!v || !SIZES.every((k) => Number.isFinite(v[k]))) return null;
    return v as PageSetupSpec;
  } catch {
    return null;
  }
}

export function savePageDefaults(setup: PageSetupSpec): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(setup));
  } catch {
    // Storage unavailable: nothing is kept.
  }
}
