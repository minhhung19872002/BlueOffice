import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import styles from './Editor.module.css';

/** A selection on the picture in its own pixels. */
export interface Clip {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The rectangle between two points, kept inside a `width` × `height` picture. */
export function clipBetween(
  a: { x: number; y: number },
  b: { x: number; y: number },
  width: number,
  height: number,
): Clip {
  const cx = (v: number) => Math.min(width, Math.max(0, v));
  const cy = (v: number) => Math.min(height, Math.max(0, v));
  const x0 = cx(Math.min(a.x, b.x));
  const y0 = cy(Math.min(a.y, b.y));
  return {
    x: Math.round(x0),
    y: Math.round(y0),
    w: Math.round(cx(Math.max(a.x, b.x)) - x0),
    h: Math.round(cy(Math.max(a.y, b.y)) - y0),
  };
}

/**
 * Insert › Screenshot › Screen Clipping: drag over the captured screen to keep a part of
 * it; "Insert whole" keeps all of it (the alternative to dragging).
 */
export function ScreenClipDialog({
  png,
  onInsert,
  onClose,
}: {
  png: Uint8Array;
  onInsert: (png: Uint8Array) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [url] = useState(() =>
    URL.createObjectURL(new Blob([png as BlobPart], { type: 'image/png' })),
  );
  useEffect(() => () => URL.revokeObjectURL(url), [url]);
  const img = useRef<HTMLImageElement>(null);
  const start = useRef<{ x: number; y: number } | null>(null);
  const [clip, setClip] = useState<Clip | null>(null);
  /** The selection as drawn over the shown picture (CSS px). */
  const [shownRect, setShownRect] = useState<Clip | null>(null);
  const select = (c: Clip | null) => {
    setClip(c);
    const el = img.current;
    if (!c || !el) return setShownRect(null);
    const sx = el.clientWidth / el.naturalWidth;
    const sy = el.clientHeight / el.naturalHeight;
    setShownRect({ x: c.x * sx, y: c.y * sy, w: c.w * sx, h: c.h * sy });
  };

  /** Pointer position in the picture's own pixels. */
  const at = (e: ReactPointerEvent) => {
    const el = img.current;
    if (!el) return { x: 0, y: 0 };
    const r = el.getBoundingClientRect();
    return {
      x: ((e.clientX - r.left) / r.width) * el.naturalWidth,
      y: ((e.clientY - r.top) / r.height) * el.naturalHeight,
    };
  };
  const crop = async (c: Clip) => {
    const el = img.current;
    if (!el) return;
    const canvas = document.createElement('canvas');
    canvas.width = c.w;
    canvas.height = c.h;
    canvas.getContext('2d')?.drawImage(el, c.x, c.y, c.w, c.h, 0, 0, c.w, c.h);
    const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/png'));
    if (blob) onInsert(new Uint8Array(await blob.arrayBuffer()));
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('screenClip.title')}
      testId="screen-clip-dialog"
      width={760}
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="screen-clip-whole"
            onClick={() => onInsert(png)}
          >
            {t('screenClip.whole')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="screen-clip-insert"
            disabled={!clip || clip.w < 2 || clip.h < 2}
            onClick={() => clip && void crop(clip)}
          >
            {t('screenClip.insert')}
          </button>
        </>
      }
    >
      <p className={styles.hint}>{t('screenClip.hint')}</p>
      <div
        className={styles.clipArea}
        data-testid="screen-clip-area"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          start.current = at(e);
          select(null);
        }}
        onPointerMove={(e) => {
          const s = start.current;
          const i = img.current;
          if (s && i) select(clipBetween(s, at(e), i.naturalWidth, i.naturalHeight));
        }}
        onPointerUp={() => {
          start.current = null;
        }}
      >
        <img ref={img} src={url} alt={t('screenClip.picture')} draggable={false} />
        {shownRect && (
          <span
            className={styles.clipRect}
            data-testid="screen-clip-rect"
            style={{
              left: shownRect.x,
              top: shownRect.y,
              width: shownRect.w,
              height: shownRect.h,
            }}
          />
        )}
      </div>
    </Dialog>
  );
}
