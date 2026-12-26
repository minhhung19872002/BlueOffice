/**
 * Region of the browser for numbers and dates drawn from number formats (`bo_engine::Region`):
 * they follow it, not the language of the interface, as the desktop follows the Windows region.
 */

/** Regional settings; absent ones are those of `language`. Date patterns as Windows writes them. */
export interface Region {
  /** BCP 47 tag, e.g. `vi-VN`. */
  language: string;
  decimal?: string;
  thousands?: string;
  /** Separator of lists: fields of CSV text. */
  list?: string;
  /** `dd/MM/yyyy`. */
  shortDate?: string;
  /** `HH:mm:ss`. */
  longTime?: string;
}

/** Languages whose separators and patterns the engine knows itself. */
const KNOWN = /^(vi(-|$)|en-US$|en$)/i;

const quoted = (s: string): string => (/\p{L}/u.test(s) ? `'${s}'` : s);

/** The region a language tag stands for. */
export function regionOf(language: string): Region {
  if (KNOWN.test(language)) return { language };
  try {
    const number = new Intl.NumberFormat(language).formatToParts(1234567.5);
    const sign = (type: string) => number.find((p) => p.type === type)?.value;
    // Western digits and calendar: the engine writes no others outside a format code asking for them.
    const at = new Date(2001, 1, 3, 4, 5, 6);
    const date = new Intl.DateTimeFormat(`${language}-u-ca-gregory-nu-latn`).formatToParts(at);
    const time = new Intl.DateTimeFormat(`${language}-u-nu-latn`, {
      timeStyle: 'medium',
    }).formatToParts(at);
    const twelve = time.some((p) => p.type === 'dayPeriod');
    const pattern = (parts: Intl.DateTimeFormatPart[]) =>
      parts
        .map(({ type, value }) => {
          const two = value.length > 1;
          switch (type) {
            case 'day':
              return two ? 'dd' : 'd';
            case 'month':
              return two ? 'MM' : 'M';
            case 'year':
              return value.length > 2 ? 'yyyy' : 'yy';
            case 'hour':
              return (twelve ? 'h' : 'H').repeat(two ? 2 : 1);
            case 'minute':
              return 'mm';
            case 'second':
              return 'ss';
            case 'dayPeriod':
              return 'tt';
            case 'literal':
              return quoted(value.replace(/[\u00a0\u202f]/g, ' '));
            default:
              return '';
          }
        })
        .join('')
        // Direction marks stand between the parts in some scripts.
        .replace(/[\u200e\u200f]/g, '')
        .trim();
    return {
      language,
      decimal: sign('decimal'),
      thousands: sign('group'),
      // Browsers do not name it: a comma, a semicolon where the comma is the decimal sign.
      list: sign('decimal') === ',' ? ';' : ',',
      shortDate: pattern(date),
      longTime: pattern(time),
    };
  } catch {
    // Not a tag the browser knows.
    return { language: 'en-US' };
  }
}

/** Key of a region chosen for this browser: a tag, or `interface` = the interface's language. */
export const REGION_KEY = 'blueoffice.region';

/** The browser's region; `null` = numbers follow the language of the interface. */
export function browserRegion(): Region | null {
  let chosen: string | null = null;
  try {
    chosen = window.localStorage.getItem(REGION_KEY);
  } catch {
    // Storage is blocked: the browser's own region.
  }
  if (chosen === 'interface') return null;
  return regionOf(chosen || navigator.language || 'en-US');
}
