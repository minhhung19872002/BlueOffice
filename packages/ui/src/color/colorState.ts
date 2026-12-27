/** What the colour pickers of a window share: the recent colours and the More Colors dialog. */
import { useSyncExternalStore } from 'react';

const MAX_RECENT = 10;

function store<T>(initial: T) {
  let value = initial;
  const watchers = new Set<() => void>();
  return {
    get: () => value,
    set: (next: T) => {
      value = next;
      for (const w of [...watchers]) w();
    },
    watch: (w: () => void) => {
      watchers.add(w);
      return () => {
        watchers.delete(w);
      };
    },
  };
}

const recent = store<readonly string[]>([]);

/** Remember a colour of the More Colors dialog (`RRGGBB`), the newest first. */
export function addRecentColor(rgb: string): void {
  const hex = rgb.toUpperCase();
  recent.set([hex, ...recent.get().filter((c) => c !== hex)].slice(0, MAX_RECENT));
}

/** Forget the recent colours (tests, another account). */
export const clearRecentColors = () => recent.set([]);

export const useRecentColors = () => useSyncExternalStore(recent.watch, recent.get, recent.get);

/** A colour asked for with the More Colors dialog. */
export interface MoreColorsRequest {
  /** The colour in use, `RRGGBB`. */
  current: string | null;
  onPick: (rgb: string) => void;
}

const asked = store<MoreColorsRequest | null>(null);

/**
 * Open the More Colors dialog of the window ([`MoreColorsHost`]). It outlives the menu it was
 * chosen in.
 */
export const requestMoreColors = (r: MoreColorsRequest) => asked.set(r);
export const closeMoreColors = () => asked.set(null);
export const useMoreColorsRequest = () => useSyncExternalStore(asked.watch, asked.get, asked.get);
