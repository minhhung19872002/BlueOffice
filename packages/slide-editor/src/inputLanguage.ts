import type { ShellIntegration } from '@blueoffice/platform';
import { useCallback, useEffect, useRef } from 'react';

/** Keys whose release may have changed the keyboard layout (Alt+Shift, Ctrl+Shift, Win+Space). */
const SWITCHERS = new Set(['Alt', 'Shift', 'Control', 'Meta', 'Process', 'Unidentified']);

/**
 * The input language of the keyboard, where the app knows it (desktop): read when the window
 * gets the focus and after a key that may have changed it. Typing never waits for it.
 */
export function useInputLanguage(
  shell: Pick<ShellIntegration, 'inputLanguage'>,
): () => string | undefined {
  const lang = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (!shell.inputLanguage) return;
    let live = true;
    const read = () =>
      void shell.inputLanguage?.().then(
        (l) => {
          if (live) lang.current = l ?? undefined;
        },
        () => {},
      );
    const onKey = (e: KeyboardEvent) => {
      if (SWITCHERS.has(e.key)) read();
    };
    read();
    window.addEventListener('focus', read);
    window.addEventListener('focusin', read);
    window.addEventListener('keyup', onKey, true);
    return () => {
      live = false;
      window.removeEventListener('focus', read);
      window.removeEventListener('focusin', read);
      window.removeEventListener('keyup', onKey, true);
    };
  }, [shell]);
  return useCallback(() => lang.current, []);
}
