/** A key kept for later. */
export interface HeldKey {
  key: string;
  shift: boolean;
}

/** Keys with a name that wait as the characters do: they would overtake them. */
const NAMED = new Set([
  'Backspace',
  'Delete',
  'Enter',
  'ArrowLeft',
  'ArrowRight',
  'ArrowUp',
  'ArrowDown',
  'Tab',
]);

/**
 * Keys typed right after a click in a text, while the engine still finds where the click put the
 * caret (or which word a double-click chose): they wait and go there, not to the caret before.
 * The same after Tab in a table, until the next cell is open.
 */
export class HeldKeys {
  private waiting = 0;
  private keys: HeldKey[] = [];
  private leaving = false;

  /** A click asks the engine for its place. */
  wait(): void {
    this.waiting += 1;
  }

  /** The engine answered one of them. */
  answered(): void {
    this.waiting = Math.max(0, this.waiting - 1);
  }

  /** Keeps a typed key; `false`: nothing is awaited, it goes the usual way. */
  hold(e: {
    key: string;
    ctrlKey: boolean;
    metaKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
  }): boolean {
    if (this.waiting === 0 || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key.length !== 1 && !NAMED.has(e.key)) return false;
    this.keys.push({ key: e.key, shift: e.shiftKey });
    return true;
  }

  /** What was typed, once every click has its place. */
  take(): HeldKey[] {
    return this.waiting > 0 ? [] : this.keys.splice(0);
  }

  /** Waits again with the rest of what was taken: a key before it asks the engine. */
  giveBack(rest: HeldKey[]): void {
    this.keys.unshift(...rest);
    this.waiting += 1;
  }

  /** Tab in a table: the keys from here on (first `rest`) are for the next cell. */
  leaveCell(rest: HeldKey[] = []): void {
    this.giveBack(rest);
    this.leaving = true;
  }

  /** The next cell is open, or there is none: its keys may be taken. */
  inCell(): void {
    if (!this.leaving) return;
    this.leaving = false;
    this.answered();
  }

  /** The text was left. */
  clear(): void {
    this.leaving = false;
    this.waiting = 0;
    this.keys = [];
  }
}

/** Does in `ta` what the browser does for `key` (not Up, Down and Tab); `true`: the text changed. */
export function pressKey(ta: HTMLTextAreaElement, { key, shift }: HeldKey): boolean {
  const [start, end, text] = [ta.selectionStart, ta.selectionEnd, ta.value];
  // Whole characters: one outside the basic plane has two places.
  const before = (at: number) => at - ([...text.slice(0, at)].pop()?.length ?? 0);
  const after = (at: number) => at + ([...text.slice(at, at + 2)][0]?.length ?? 0);
  if (key === 'ArrowLeft' || key === 'ArrowRight') {
    const step = key === 'ArrowLeft' ? before : after;
    if (shift) {
      const back = ta.selectionDirection === 'backward';
      const [anchor, to] = [back ? end : start, step(back ? start : end)];
      ta.setSelectionRange(
        Math.min(anchor, to),
        Math.max(anchor, to),
        to < anchor ? 'backward' : 'forward',
      );
    } else {
      const to = start < end ? (key === 'ArrowLeft' ? start : end) : step(start);
      ta.setSelectionRange(to, to);
    }
    return false;
  }
  if (key === 'Backspace' || key === 'Delete') {
    const only = start === end;
    const from = only && key === 'Backspace' ? before(start) : start;
    const to = only && key === 'Delete' ? after(end) : end;
    ta.setRangeText('', from, to, 'end');
    return from < to;
  }
  ta.setRangeText(key === 'Enter' ? '\n' : key, start, end, 'end');
  return true;
}
