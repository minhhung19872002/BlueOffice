import type { DrawingPreview, EditCommand, EditResult, SelRect } from '@blueoffice/platform';
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import { latestOnly } from '../SmartArtTools';
import styles from './shapeFormat.module.css';

/** Shows the object at the selection after `steps`, or the page after a paste; `null`: as it is. */
export type ShowPreview = (steps: EditCommand[] | null) => void;

const PreviewContext = createContext<ShowPreview | null>(null);

/** The gallery inside previews its choices; closing it ends the preview. */
export function GalleryPreview({ show, children }: { show: ShowPreview; children: ReactNode }) {
  const latest = useRef(show);
  useEffect(() => {
    latest.current = show;
  }, [show]);
  useEffect(() => () => latest.current(null), []);
  const stable = useCallback<ShowPreview>((steps) => latest.current(steps), []);
  return <PreviewContext.Provider value={stable}>{children}</PreviewContext.Provider>;
}

/** Event handlers of a gallery choice that previews `steps` (nothing outside a `GalleryPreview`). */
export function usePreview(): (...steps: EditCommand[]) => {
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  onFocus?: () => void;
  onBlur?: () => void;
} {
  const show = useContext(PreviewContext);
  return useCallback(
    (...steps) => {
      if (!show) return {};
      const on = () => show(steps);
      const off = () => show(null);
      return { onMouseEnter: on, onMouseLeave: off, onFocus: on, onBlur: off };
    },
    [show],
  );
}

type ScreenBox = { left: number; top: number; width: number; height: number };

/** How long the pointer rests on a choice before it is previewed, ms. */
const REST = 90;

/** The live preview over the page of the editor: what shows it and its picture. */
export function useDrawingPreview({
  query,
  boxOnScreen,
  viewport,
  edit,
}: {
  query: (cmd: EditCommand) => Promise<EditResult | null>;
  /** A box of a page on screen (viewport px). */
  boxOnScreen: (b: SelRect) => ScreenBox | null;
  /** The part of the screen that shows pages. */
  viewport: () => DOMRect | null;
  /** Any new result ends the preview. */
  edit: EditResult | null;
}): { show: ShowPreview; overlay: ReactNode } {
  const [shown, setShown] = useState<{ p: DrawingPreview; edit: EditResult | null } | null>(null);
  const latest = useMemo(() => latestOnly(), []);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const now = useRef(edit);
  useEffect(() => {
    now.current = edit;
  }, [edit]);
  const show = useCallback<ShowPreview>(
    (steps) => {
      clearTimeout(timer.current);
      if (!steps) {
        latest(Promise.resolve(null), setShown);
        return;
      }
      timer.current = setTimeout(() => {
        const at = now.current;
        latest(
          query(
            steps[0]?.cmd === 'paste'
              ? { cmd: 'pastePreview', paste: steps[0] }
              : { cmd: 'drawingPreview', steps },
          ).then(
            (r) => (r?.drawingPreview ? { p: r.drawingPreview, edit: at } : null),
            () => null,
          ),
          setShown,
        );
      }, REST);
    },
    [query, latest],
  );
  useEffect(() => () => clearTimeout(timer.current), []);
  const p = shown && shown.edit === edit ? shown.p : null;
  return {
    show,
    overlay: p && <PreviewPicture p={p} boxOnScreen={boxOnScreen} viewport={viewport} />,
  };
}

function PreviewPicture({
  p,
  boxOnScreen,
  viewport,
}: {
  p: DrawingPreview;
  boxOnScreen: (b: SelRect) => ScreenBox | null;
  viewport: () => DOMRect | null;
}) {
  const [at, setAt] = useState<{ box: ScreenBox; clip: string } | null>(null);
  useEffect(() => {
    let raf = 0;
    const place = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const box = boxOnScreen(p);
        const v = viewport();
        if (!box || !v) {
          setAt(null);
          return;
        }
        // Not over the ribbon, the rulers or the panes.
        const cut = [
          v.top - box.top,
          box.left + box.width - v.right,
          box.top + box.height - v.bottom,
          v.left - box.left,
        ].map((n) => `${Math.max(0, n)}px`);
        setAt({ box, clip: `inset(${cut.join(' ')})` });
      });
    };
    place();
    window.addEventListener('scroll', place, true);
    window.addEventListener('resize', place);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('scroll', place, true);
      window.removeEventListener('resize', place);
    };
  }, [p, boxOnScreen, viewport]);
  if (!at) return null;
  return createPortal(
    <img
      className={styles.live}
      style={{ ...at.box, clipPath: at.clip }}
      src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(p.svg)}`}
      alt=""
      aria-hidden="true"
      data-testid="drawing-live-preview"
      draggable={false}
    />,
    document.body,
  );
}
