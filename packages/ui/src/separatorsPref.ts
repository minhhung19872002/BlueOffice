import { useSyncExternalStore } from 'react';

/**
 * The person's own number separators (File › Options › Advanced › Use system separators off),
 * remembered per browser like the theme. `null`: those of the system's region.
 */
export interface Separators {
  decimal: string;
  thousands: string;
}

const KEY = 'bo.separators';
const listeners = new Set<() => void>();

/** One sign each, no digit or sign of a number, and not the same one. */
export function validSeparators(s: Separators): boolean {
  const sign = (v: unknown) =>
    typeof v === 'string' && [...v].length === 1 && !/[\p{L}\d+\-=%$()"'\t\r\n]/u.test(v);
  return sign(s.decimal) && sign(s.thousands) && s.decimal !== s.thousands;
}

function load(): Separators | null {
  try {
    const v = JSON.parse(globalThis.localStorage?.getItem(KEY) ?? 'null') as Separators | null;
    if (v && validSeparators(v)) return { decimal: v.decimal, thousands: v.thousands };
  } catch {
    // Storage blocked or not ours: the system's separators.
  }
  return null;
}

let current: Separators | null = load();

export function getSeparatorsPref(): Separators | null {
  return current;
}

/** Set and remember own separators (`null`: the system's again). */
export function setSeparatorsPref(s: Separators | null) {
  current = s;
  try {
    if (s) globalThis.localStorage?.setItem(KEY, JSON.stringify(s));
    else globalThis.localStorage?.removeItem(KEY);
  } catch {
    // Not persisted; still applied for this session.
  }
  for (const f of listeners) f();
}

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => listeners.delete(f);
};

/** The person's own separators, `null` = the system's. */
export function useSeparatorsPref(): Separators | null {
  return useSyncExternalStore(subscribe, getSeparatorsPref, getSeparatorsPref);
}
