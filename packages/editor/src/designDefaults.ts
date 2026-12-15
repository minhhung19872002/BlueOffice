/**
 * Design › Set as Default: the theme and style set new blank documents start with
 * (kept on this device; absent: the built-in ones).
 */
export interface DesignDefaults {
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
    return theme || styleSet || documentStyleSet ? { theme, styleSet, documentStyleSet } : null;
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
