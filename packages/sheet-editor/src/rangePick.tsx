/**
 * A dialog box filled from the sheet: the dialog steps aside, the cells selected on the grid go
 * into a small bar, and the dialog comes back with the reference.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetRange } from '@blueoffice/platform';
import { accelText } from '@blueoffice/ui';
import { useCallback, useEffect, useRef, useState } from 'react';
import { absoluteRef } from './names';
import styles from './sheetDialogs.module.css';

/** Asks for a range; `null` when the person goes back without one. `relative`: as a formula
 *  writes it (`A1:B2`), not as a dialog box does (`=$A$1:$B$2`). */
export type PickRange = (name: string, text: string, relative?: boolean) => Promise<string | null>;

export interface RangeRequest {
  name: string;
  text: string;
  /** The sheet the reference is written for. */
  home: number;
  relative?: boolean;
  done: (text: string | null) => void;
}

/** The reference a picked range is written as: the sheet's name when it is another one. */
export function pickedRef(range: SheetRange, sheet: string, home: string): string {
  const full = absoluteRef(sheet, range);
  return sheet === home ? `=${full.slice(full.lastIndexOf('!') + 1)}` : full;
}

/** What a dialog needs: whether it is out of the way, and the call that sends it there. */
export function useRangePick(pick: PickRange | undefined, relative = false) {
  const [picking, setPicking] = useState(false);
  const start = useCallback(
    async (name: string, text: string, onText: (text: string) => void) => {
      if (!pick) return;
      setPicking(true);
      const got = await pick(accelText(name).replace(/:$/, ''), text, relative);
      setPicking(false);
      if (got !== null) onText(got);
    },
    [pick, relative],
  );
  return { picking, start, available: !!pick };
}

const Arrow = ({ down }: { down?: boolean }) => (
  <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
    <path
      d={down ? 'M6 1v7M3 5.5 6 8.5l3-3M1.5 11h9' : 'M6 9V2M3 4.5 6 1.5l3 3M1.5 11h9'}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
    />
  </svg>
);

/** The button beside a box that takes a reference. */
export function PickButton({ onClick, name }: { onClick: () => void; name: string }) {
  const { t } = useTranslation();
  const label = `${t('sheetDlg.pickRange')} (${accelText(name).replace(/:$/, '')})`;
  return (
    <button
      type="button"
      className={styles.pickButton}
      aria-label={label}
      title={t('sheetDlg.pickRange')}
      onClick={onClick}
    >
      <Arrow />
    </button>
  );
}

/** The bar shown while a dialog waits. `picked`: the selection as a reference; `stamp`: changes
 *  with every selection, the same cells picked again included. */
export function RangePickBar({
  request,
  picked,
  stamp,
}: {
  request: RangeRequest;
  picked: string;
  stamp: unknown;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState(request.text);
  const box = useRef<HTMLInputElement>(null);
  const first = useRef(true);
  useEffect(() => {
    // The selection the bar opened with was not picked for it.
    if (first.current) first.current = false;
    else setText(picked);
    // The grid takes the keyboard with a click: typing belongs here.
    const id = requestAnimationFrame(() => box.current?.focus());
    return () => cancelAnimationFrame(id);
  }, [picked, stamp]);
  return (
    <div
      role="dialog"
      aria-label={t('sheetDlg.pickTitle', { name: request.name })}
      className={styles.pickBar}
      data-testid="range-pick"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'Enter' || e.key === 'Escape') {
          e.preventDefault();
          request.done(e.key === 'Enter' ? text : null);
        }
      }}
    >
      <label>
        <span>{t('sheetDlg.pickTitle', { name: request.name })}</span>
        <input
          ref={box}
          data-testid="range-pick-text"
          autoComplete="off"
          spellCheck={false}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
      </label>
      <button
        type="button"
        className={styles.pickButton}
        data-testid="range-pick-done"
        aria-label={t('sheetDlg.pickDone')}
        title={t('sheetDlg.pickDone')}
        onClick={() => request.done(text)}
      >
        <Arrow down />
      </button>
      <button
        type="button"
        className={styles.pickButton}
        aria-label={t('sheetDlg.pickCancel')}
        title={t('sheetDlg.pickCancel')}
        onClick={() => request.done(null)}
      >
        <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true">
          <path d="m1 1 8 8m0-8-8 8" stroke="currentColor" fill="none" />
        </svg>
      </button>
    </div>
  );
}
