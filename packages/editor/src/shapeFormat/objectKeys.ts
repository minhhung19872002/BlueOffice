import type { DrawingInfo } from '@blueoffice/platform';

/** Points an arrow key moves or sizes an object by; with Ctrl one CSS pixel. */
export const KEY_STEP = 6;
export const KEY_FINE_STEP = 0.75;
/** Degrees Alt + ← / → turn it by. */
export const KEY_TURN = 15;
/** Smallest side the keys leave, points. */
const LEAST = 8;

export interface ObjectKey {
  key: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
}

/** What a key does with the selected object: the keyboard's way to drag it and its handles. */
export type ObjectKeyAction =
  | { do: 'move'; dx: number; dy: number }
  /** Growth of the right and bottom sides. */
  | { do: 'size'; dw: number; dh: number }
  | { do: 'turn'; by: number }
  /** Edit the text of a text box. */
  | { do: 'text' }
  /** Back to the text beside the object. */
  | { do: 'leave' };

const ARROWS: Record<string, readonly [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/**
 * What `k` does with a floating object: arrows move it, Shift + arrows size it (up: taller),
 * Alt + ← / → turn it, Enter edits its text, Esc leaves it; `null` for other keys.
 */
export function objectKey(k: ObjectKey): ObjectKeyAction | null {
  const plain = !k.ctrl && !k.shift && !k.alt;
  if (k.key === 'Escape' && plain) return { do: 'leave' };
  if (k.key === 'Enter' && plain) return { do: 'text' };
  const arrow = ARROWS[k.key];
  if (!arrow) return null;
  if (k.alt) {
    if (k.ctrl || k.shift || arrow[0] === 0) return null;
    return { do: 'turn', by: arrow[0] * KEY_TURN };
  }
  const step = k.ctrl ? KEY_FINE_STEP : KEY_STEP;
  return k.shift
    ? { do: 'size', dw: arrow[0] * step, dh: arrow[1] ? -arrow[1] * step : 0 }
    : { do: 'move', dx: arrow[0] * step, dy: arrow[1] ? arrow[1] * step : 0 };
}

/** The size of `d` after a `size` key; with locked proportions the other side follows. */
export function keySize(d: DrawingInfo, dw: number, dh: number): { width: number; height: number } {
  const width = Math.max(Math.min(LEAST, d.w), d.w + dw);
  const height = Math.max(Math.min(LEAST, d.h), d.h + dh);
  if (!d.picture || d.w <= 0 || d.h <= 0) return { width, height };
  return dw !== 0
    ? { width, height: (d.h * width) / d.w }
    : { width: (d.w * height) / d.h, height };
}
