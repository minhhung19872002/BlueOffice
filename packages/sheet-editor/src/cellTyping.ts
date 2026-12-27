import type { KeyboardEvent as ReactKeyboardEvent } from 'react';
import { flushSync } from 'react-dom';

/**
 * Order of what is typed in a cell. An edit that starts with the content of the cell (F2, a
 * double click, the formula bar) has to ask the engine for it: keys pressed until the answer
 * is there wait and are played back into the edit. And a caret is put in place once, right
 * away; doing it again on a later frame would move it before letters typed in between.
 */
export interface HeldKey {
  key: string;
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

const MODIFIERS = new Set(['Shift', 'Control', 'Alt', 'AltGraph', 'Meta', 'CapsLock']);
/** Keys an input method handles itself; their text arrives as input. */
const METHOD_KEYS = new Set(['Process', 'Dead', 'Unidentified']);

/** The edit that waits for the content of its cell, with the keys pressed meanwhile. */
export class EditOpening {
  private keys: HeldKey[] | null = null;

  get waiting(): boolean {
    return this.keys !== null;
  }

  /** The keys pressed until {@link done}; `null` when an edit is opening already. */
  begin(): readonly HeldKey[] | null {
    if (this.keys) return null;
    this.keys = [];
    return this.keys;
  }

  /** Ends the wait; `false` when it was given up meanwhile. */
  done(keys: readonly HeldKey[]): boolean {
    if (this.keys !== keys) return false;
    this.keys = null;
    return true;
  }

  /** The person went elsewhere (a click). */
  cancel(): void {
    this.keys = null;
  }

  /** Keeps the key for the edit that is opening; `false` when none is. */
  hold(e: ReactKeyboardEvent): boolean {
    if (!this.keys || e.nativeEvent.isComposing || METHOD_KEYS.has(e.key)) return false;
    if (MODIFIERS.has(e.key)) return true;
    e.preventDefault();
    const { key, code, ctrlKey, shiftKey, altKey, metaKey } = e;
    this.keys.push({ key, code, ctrlKey, shiftKey, altKey, metaKey });
    return true;
  }
}

/** Writes `text` in the editor and selects `from..to`, now. */
export function putText(
  editor: () => HTMLTextAreaElement | null,
  text: string,
  from: number,
  to = from,
): void {
  const el = editor();
  if (el) {
    if (el.value !== text) el.value = text;
    el.setSelectionRange(from, to);
  }
  // The update may put another editor in its place (on a page): it gets the caret too,
  // unless something was typed in it already.
  requestAnimationFrame(() => {
    const now = editor();
    if (now && now !== el && now.value === text) now.setSelectionRange(from, to);
  });
}

/** Sets the value as typing does: past the setter React watches, so that it sees a change. */
function setValue(el: HTMLTextAreaElement, value: string): void {
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')?.set?.call(el, value);
}

/** What the browser does with a key nobody handled, in a text box. */
function defaultAction(el: HTMLTextAreaElement, k: HeldKey): void {
  const a = el.selectionStart ?? el.value.length;
  const b = el.selectionEnd ?? a;
  const input = (start: number, end: number, text: string, inputType: string) => {
    setValue(el, el.value.slice(0, start) + text + el.value.slice(end));
    el.setSelectionRange(start + text.length, start + text.length);
    el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType, data: text || null }));
  };
  const move = (to: number) =>
    k.shiftKey
      ? el.setSelectionRange(Math.min(a, to), Math.max(b, to))
      : el.setSelectionRange(to, to);
  if (k.metaKey || k.ctrlKey !== k.altKey) return;
  if (k.key.length === 1) input(a, b, k.key, 'insertText');
  else if (k.key === 'Backspace' && b > 0)
    input(a === b ? before(el.value, a) : a, b, '', 'deleteContentBackward');
  else if (k.key === 'Delete' && (a < b || b < el.value.length))
    input(a, a === b ? after(el.value, b) : b, '', 'deleteContentForward');
  else if (k.key === 'ArrowLeft') move(a < b && !k.shiftKey ? a : before(el.value, a));
  else if (k.key === 'ArrowRight') move(a < b && !k.shiftKey ? b : after(el.value, b));
  else if (k.key === 'Home') move(el.value.lastIndexOf('\n', a - 1) + 1);
  else if (k.key === 'End') {
    const end = el.value.indexOf('\n', b);
    move(end < 0 ? el.value.length : end);
  }
}

/** Offsets of the character before / after `at` (surrogate pairs are one character). */
const before = (text: string, at: number) =>
  Math.max(0, at - (/[\uD800-\uDBFF][\uDC00-\uDFFF]$/.test(text.slice(0, at)) ? 2 : 1));
const after = (text: string, at: number) =>
  Math.min(text.length, at + (/^[\uD800-\uDBFF][\uDC00-\uDFFF]/.test(text.slice(at)) ? 2 : 1));

/** Plays the keys back, each one after the update of the one before it. */
export function playKeys(editor: () => HTMLTextAreaElement | null, keys: readonly HeldKey[]): void {
  for (const k of keys) {
    const el = editor();
    if (!el) return;
    flushSync(() => {
      const free = el.dispatchEvent(
        new KeyboardEvent('keydown', { ...k, bubbles: true, cancelable: true }),
      );
      if (free) defaultAction(el, k);
    });
  }
}
