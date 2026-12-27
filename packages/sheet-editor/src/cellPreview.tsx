/**
 * Live preview of the galleries on the Home and Table Design tabs: while the pointer or the
 * keyboard rests on a choice the grid is drawn with it. The engine draws it on a copy, so the
 * workbook, its history and what is saved stay as they are.
 */
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { createContext, useCallback, useContext, useEffect, useMemo, useRef } from 'react';

/** Shows the cells as after a change; `null`: as they are. */
export type ShowCells = (edit: SheetCommand | null) => void;

export const CellPreviewContext = createContext<ShowCells | null>(null);

/** How long the pointer rests on a choice before it is shown, ms. */
const REST = 90;

/** What the galleries call; `redraw` paints the grid again. */
export function useShowCells(host: SheetHost | undefined, redraw: () => void): ShowCells {
  const state = useRef<{ timer?: ReturnType<typeof setTimeout>; shown: boolean; turn: number }>({
    shown: false,
    turn: 0,
  });
  return useCallback(
    (edit) => {
      const s = state.current;
      clearTimeout(s.timer);
      const turn = ++s.turn;
      const ask = (next: SheetCommand | null) =>
        host
          ?.exec<{ shown: boolean } | null>({ cmd: 'preview', edit: next })
          .then((r) => {
            const was = s.shown;
            s.shown = r?.shown ?? false;
            if (turn === s.turn && (was || s.shown)) redraw();
          })
          .catch(() => undefined);
      if (edit) s.timer = setTimeout(() => void ask(edit), REST);
      // Also when one is still on its way.
      else void ask(null);
    },
    [host, redraw],
  );
}

export interface PreviewHandlers {
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  onFocus?: () => void;
  onBlur?: () => void;
}

/**
 * Event handlers of a gallery choice. The preview ends when the pointer or the focus leaves
 * the choice and when the gallery closes.
 */
export function useCellPreview(): (edit: SheetCommand | null | undefined) => PreviewHandlers {
  const show = useContext(CellPreviewContext);
  const on = useRef(false);
  useEffect(
    () => () => {
      if (on.current) show?.(null);
    },
    [show],
  );
  return useMemo(() => {
    if (!show) return () => ({});
    const start = (edit: SheetCommand) => () => {
      on.current = true;
      show(edit);
    };
    const end = () => {
      if (!on.current) return;
      on.current = false;
      show(null);
    };
    return (edit) => {
      if (!edit) return {};
      const go = start(edit);
      return { onMouseEnter: go, onMouseLeave: end, onFocus: go, onBlur: end };
    };
  }, [show]);
}
