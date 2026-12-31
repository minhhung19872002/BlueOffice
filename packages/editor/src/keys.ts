import type { EditCommand, Motion } from '@blueoffice/platform';

/** A key press reported by the IME textarea. */
export interface KeyPress {
  key: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
}

const MOTIONS: Record<string, [Motion, Motion]> = {
  // key: [plain, with Ctrl]
  ArrowLeft: ['left', 'wordLeft'],
  ArrowRight: ['right', 'wordRight'],
  // Ctrl+Up / Ctrl+Down: previous / next paragraph.
  ArrowUp: ['up', 'paraUp'],
  ArrowDown: ['down', 'paraDown'],
  Home: ['lineStart', 'docStart'],
  End: ['lineEnd', 'docEnd'],
  PageUp: ['pageUp', 'pageUp'],
  PageDown: ['pageDown', 'pageDown'],
};

/** Block selection extended from the keyboard (Ctrl+Shift+F8 then the arrows): the motion. */
export function blockMotion(k: KeyPress): Motion | null {
  const m = MOTIONS[k.key];
  return m && !k.alt ? (k.ctrl ? m[1] : m[0]) : null;
}

/**
 * Editing keys handled directly by the document (caret movement, deletion,
 * Enter, Tab). Ctrl+letter shortcuts go through the command registry instead.
 */
export function keyToCommand(k: KeyPress): EditCommand | null {
  const m = MOTIONS[k.key];
  // Alt+Shift+arrows are outline commands (registry), not caret motions.
  if (m && k.alt && k.shift) return null;
  if (m) return { cmd: 'move', motion: k.ctrl ? m[1] : m[0], extend: k.shift };
  if (k.alt) return null;
  switch (k.key) {
    // Ctrl+Backspace / Ctrl+Delete delete a word.
    case 'Backspace':
      return { cmd: k.ctrl ? 'deleteWordBackward' : 'deleteBackward' };
    case 'Delete':
      return { cmd: k.ctrl ? 'deleteWordForward' : 'deleteForward' };
    case 'Enter':
      if (k.ctrl) return null; // Ctrl+Enter = page break (registry)
      // Shift+Enter: line break inside the paragraph (§17.3.3.1 br).
      return k.shift ? { cmd: 'insertText', text: ' ' } : { cmd: 'splitParagraph' };
    case 'Tab':
      // In a table Tab moves between cells (a new row after the last one), else a tab character.
      return k.ctrl ? null : { cmd: 'tab', back: k.shift };
    default:
      return null;
  }
}
