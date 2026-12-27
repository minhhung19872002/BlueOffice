/**
 * Rows in whole pixels of the screen, as the reference has them (Calibri 11: 20 px at 100 %,
 * 24 px at 125 %): the engine is told the scale of the screen, without the zoom of the sheet.
 */
import { useEffect } from 'react';
import { pxPerPt } from '@blueoffice/canvas-host';
import { onTextScaleChange, type SheetHost } from '@blueoffice/platform';

<<<<<<< HEAD
/** Calls `take` with the device pixels a CSS pixel has, now and when the window gets others. */
export function watchPixelRatio(take: (ratio: number) => void): () => void {
=======
/** Calls `tell` with the device pixels a CSS pixel has, now and when the window gets others. */
export function watchPixelRatio(tell: (ratio: number) => void): () => void {
>>>>>>> merge/next4
  let media: MediaQueryList | null = null;
  const changed = () => {
    media?.removeEventListener('change', changed);
    const ratio = window.devicePixelRatio || 1;
    media =
      typeof window.matchMedia === 'function'
        ? window.matchMedia(`(resolution: ${ratio}dppx)`)
        : null;
    media?.addEventListener('change', changed);
<<<<<<< HEAD
    take(ratio);
=======
    tell(ratio);
>>>>>>> merge/next4
  };
  changed();
  return () => media?.removeEventListener('change', changed);
}

/** Tells the engine the scale of the screen; `onChange` runs when rows got another height. */
export function useScreenScale(host: SheetHost | undefined, onChange: () => void): void {
  useEffect(() => {
    if (!host) return;
    let gone = false;
    // Larger text of the system is zoom of the window: in its pixels, not in the sheet's points.
    const tell = (ratio: number) => {
      void host
        .exec<{ changed?: boolean } | undefined>({ cmd: 'displayScale', ppp: pxPerPt() * ratio })
        .then((r) => {
          if (!gone && r?.changed) onChange();
        })
        .catch(() => {});
    };
    const stop = watchPixelRatio(tell);
    const stopText = onTextScaleChange(() => tell(window.devicePixelRatio || 1));
    return () => {
      gone = true;
      stop();
      stopText();
    };
  }, [host, onChange]);
}
