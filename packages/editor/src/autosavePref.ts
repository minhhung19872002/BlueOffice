/**
 * File › Options › Save: whether the AutoRecover copy is kept and how often (minutes).
 * Absent: the editor's default interval.
 */
export interface AutosavePref {
  on: boolean;
  minutes: number;
}

const KEY = 'bluedoc.autosave.pref';
const EVENT = 'bluedoc-autosave-pref';

export function loadAutosavePref(): AutosavePref | null {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<AutosavePref> | null;
    if (!v || typeof v.on !== 'boolean' || typeof v.minutes !== 'number') return null;
    return { on: v.on, minutes: clampMinutes(v.minutes) };
  } catch {
    return null;
  }
}

export function saveAutosavePref(pref: AutosavePref): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ on: pref.on, minutes: clampMinutes(pref.minutes) }));
  } catch {
    // Storage unavailable: the choice lasts for this session only.
  }
  window.dispatchEvent(new Event(EVENT));
}

/** Changes to the preference (this window). */
export function onAutosavePref(listener: () => void): () => void {
  window.addEventListener(EVENT, listener);
  return () => window.removeEventListener(EVENT, listener);
}

/** 1 to 120 minutes, as word processors allow. */
export function clampMinutes(m: number): number {
  return Math.min(120, Math.max(1, Math.round(Number.isFinite(m) ? m : 10)));
}

/** The autosave interval in ms: 0 when off, `fallback` when never chosen. */
export function autosaveInterval(pref: AutosavePref | null, fallback: number): number {
  if (!pref) return fallback;
  return pref.on ? pref.minutes * 60_000 : 0;
}
