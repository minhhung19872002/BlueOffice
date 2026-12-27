import { pressKey } from './heldKeys';

/** Keys without a character of their own that act on what is selected or on the caret. */
const ACTS =
  /^( |F2|Backspace|Delete|Enter|Tab|Escape|Home|End|Page(Up|Down)|Arrow(Left|Right|Up|Down))$/;

/**
 * Is this key for what the last press selects? One typed before the engine has answered that
 * press waits for the answer; `command`: a shortcut of the app.
 */
export const actsOnSelection = (e: { key: string }, command: boolean): boolean =>
  command || ACTS.test(e.key);

/** The same key once more, for the element with the focus; `false`: somebody has handled it. */
export function pressAgain(e: KeyboardEvent, at: Element): boolean {
  return at.dispatchEvent(new KeyboardEvent('keydown', e));
}

/**
 * Does in a text what the browser does for a real key: one sent again has no effect of its own.
 * `false`: it is not a key of a text.
 */
export function typeKey(ta: HTMLTextAreaElement, e: KeyboardEvent): boolean {
  if (e.altKey) return false;
  if (e.ctrlKey || e.metaKey) {
    if (e.key.toLowerCase() !== 'a') return false;
    ta.select();
    return true;
  }
  if (e.key === 'Home' || e.key === 'End') {
    const { value, selectionStart: a, selectionEnd: z } = ta;
    const next = value.indexOf('\n', z);
    const to =
      e.key === 'Home' ? value.lastIndexOf('\n', a - 1) + 1 : next < 0 ? value.length : next;
    if (!e.shiftKey) ta.setSelectionRange(to, to);
    else if (e.key === 'Home') ta.setSelectionRange(to, z, 'backward');
    else ta.setSelectionRange(a, to, 'forward');
    return true;
  }
  const char = Array.from(e.key).length === 1;
  if (!char && !/^(Enter|Backspace|Delete|ArrowLeft|ArrowRight)$/.test(e.key)) return false;
  if (pressKey(ta, { key: e.key, shift: e.shiftKey })) {
    ta.dispatchEvent(
      new InputEvent('input', {
        bubbles: true,
        inputType: char ? 'insertText' : e.key === 'Enter' ? 'insertLineBreak' : 'deleteContent',
        data: char ? e.key : null,
      }),
    );
  }
  return true;
}
