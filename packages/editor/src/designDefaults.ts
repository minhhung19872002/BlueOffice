/** Theme colours (12 hex values, §20.1.6.2 clrScheme) and fonts (§20.1.4.1.24 majorFont /
 * minorFont) picked apart from a whole theme. */
export interface ThemeParts {
  colors?: string[];
  major?: string;
  minor?: string;
}

/**
 * Design › Set as Default: the theme and style set new blank documents start with
 * (kept on this device; absent: the built-in ones).
 */
export interface DesignDefaults extends ThemeParts {
  theme: string | null;
  /** Paragraph spacing set (Design › Paragraph Spacing). */
  styleSet: string | null;
  /** Document style set (Design › Document Formatting) chosen in this session. */
  documentStyleSet?: string | null;
}

const KEY = 'bluedoc.design.default';

export function loadDesignDefaults(): DesignDefaults | null {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<DesignDefaults> | null;
    if (!v) return null;
    const theme = typeof v.theme === 'string' ? v.theme : null;
    const styleSet = typeof v.styleSet === 'string' ? v.styleSet : null;
    const documentStyleSet = typeof v.documentStyleSet === 'string' ? v.documentStyleSet : null;
    const hex = /^[0-9A-Fa-f]{6}$/;
    const colors =
      Array.isArray(v.colors) &&
      v.colors.length === 12 &&
      v.colors.every((c) => hex.test(String(c)))
        ? v.colors.map(String)
        : undefined;
    const font = (f: unknown) =>
      typeof f === 'string' && f.length > 0 && f.length < 64 ? f : undefined;
    const major = font(v.major);
    const minor = major ? font(v.minor) : undefined;
    const parts: ThemeParts = {
      ...(colors ? { colors } : {}),
      ...(major && minor ? { major, minor } : {}),
    };
    return theme || styleSet || documentStyleSet || parts.colors || parts.major
      ? { theme, styleSet, documentStyleSet, ...parts }
      : null;
  } catch {
    return null;
  }
}

export function saveDesignDefaults(d: DesignDefaults): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(d));
  } catch {
    // Storage unavailable: nothing is kept.
  }
}
