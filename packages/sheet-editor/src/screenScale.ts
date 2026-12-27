/**
 * Rows in whole pixels of the screen, as the reference has them (Calibri 11: 20 px at 100 %,
 * 24 px at 125 %): the engine is told the scale of the screen, without the zoom of the sheet.
 */
import { useEffect } from 'react';
import { PX_PER_PT } from '@blueoffice/canvas-host';
import type { SheetHost } from '@blueoffice/platform';

/** Calls `use` with the device pixels a CSS pixel has, now and when the window gets others. */
export function watchPixelRatio(use: (ratio: number) => void): () => void {
  let media: MediaQueryList | null = null;
  const changed = () => {
    media?.removeEventListener('change', changed);
    const ratio = window.devicePixelRatio || 1;
    media =
      typeof window.matchMedia === 'function'
        ? window.matchMedia(`(resolution: ${ratio}dppx)`)
        : null;
    media?.addEventListener('change', changed);
    use(ratio);
  };
  changed();
  return () => media?.removeEventListener('change', changed);
}

/** Tells the engine the scale of the screen; `onChange` runs when rows got another height. */
export function useScreenScale(host: SheetHost | undefined, onChange: () => void): void {
  useEffect(() => {
    if (!host) return;
    let gone = false;
    const stop = watchPixelRatio((ratio) => {
      void host
        .exec<{ changed?: boolean } | undefined>({ cmd: 'displayScale', ppp: PX_PER_PT * ratio })
        .then((r) => {
          if (!gone && r?.changed) onChange();
        })
        .catch(() => {});
    });
    return () => {
      gone = true;
      stop();
    };
  }, [host, onChange]);
}
