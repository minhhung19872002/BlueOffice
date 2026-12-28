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

const LAST = 'bluedoc.pageSetup.lastMargins';
const MARGIN_KEYS = ['marginTop', 'marginBottom', 'marginLeft', 'marginRight'] as const;
export type LastMargins = Pick<PageSetupSpec, (typeof MARGIN_KEYS)[number] | 'mirrorMargins'>;

/** Margins › Last Custom Setting: the margins last typed in Page Setup (this device). */
export function loadLastMargins(): LastMargins | null {
  try {
    const v = JSON.parse(localStorage.getItem(LAST) ?? 'null') as Partial<LastMargins> | null;
    if (!v || !MARGIN_KEYS.every((k) => Number.isFinite(v[k]))) return null;
    return { ...(v as LastMargins), mirrorMargins: v.mirrorMargins === true };
  } catch {
    return null;
  }
}

export function saveLastMargins(m: LastMargins): void {
  try {
    localStorage.setItem(
      LAST,
      JSON.stringify({
        ...Object.fromEntries(MARGIN_KEYS.map((k) => [k, m[k]])),
        mirrorMargins: m.mirrorMargins === true,
      }),
    );
  } catch {
    // Storage unavailable: nothing is kept.
  }
}
