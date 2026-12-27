/**
 * The margins over the page of the Print page: a dotted line at each, moved with the pointer or
 * the arrow keys. ECMA-376 Part 1, §18.3.1.62 pageMargins.
 */
import { useTranslation } from '@blueoffice/i18n';
import { useState, type KeyboardEvent, type PointerEvent } from 'react';
import styles from './PrintMargins.module.css';

export const MARGIN_SIDES = ['left', 'right', 'top', 'bottom', 'header', 'footer'] as const;
export type MarginSide = (typeof MARGIN_SIDES)[number];

/** The margins of the page in points and what to do when one was moved. */
export interface PageMargins {
  values: Readonly<Partial<Record<MarginSide, number>>>;
  onChange: (side: MarginSide, points: number) => void;
}

/** A step of the arrow keys: a sixteenth of an inch. */
const STEP = 4.5;
const upright = (side: MarginSide) => side === 'left' || side === 'right';
/** Measured from the far edge of the page. */
const far = (side: MarginSide) => side === 'right' || side === 'bottom' || side === 'footer';

export function PrintMargins({
  page,
  margins,
}: {
  /** Size of the page in points. */
  page: { width: number; height: number };
  margins: PageMargins;
}) {
  const { t, i18n } = useTranslation();
  const [moving, setMoving] = useState<{ side: MarginSide; points: number } | null>(null);
  const extent = (side: MarginSide) => (upright(side) ? page.width : page.height);
  const fit = (side: MarginSide, points: number) =>
    Math.min(Math.max(0, points), extent(side) * 0.45);
  const at = (side: MarginSide, e: PointerEvent<HTMLElement>) => {
    const box = e.currentTarget.parentElement?.getBoundingClientRect();
    if (!box || box.width === 0 || box.height === 0) return 0;
    const part = upright(side)
      ? (e.clientX - box.left) / box.width
      : (e.clientY - box.top) / box.height;
    return fit(side, (far(side) ? 1 - part : part) * extent(side));
  };
  const key = (side: MarginSide, points: number) => (e: KeyboardEvent) => {
    const way =
      e.key === (upright(side) ? 'ArrowRight' : 'ArrowDown')
        ? 1
        : e.key === (upright(side) ? 'ArrowLeft' : 'ArrowUp')
          ? -1
          : 0;
    if (way === 0) return;
    e.preventDefault();
    margins.onChange(side, fit(side, points + way * (far(side) ? -STEP : STEP)));
  };
  return (
    <div className={styles.over}>
      {MARGIN_SIDES.map((side) => {
        const set = margins.values[side];
        if (set === undefined) return null;
        const points = moving?.side === side ? moving.points : set;
        const part = `${((far(side) ? extent(side) - points : points) / extent(side)) * 100}%`;
        const inches = (points / 72).toLocaleString(i18n.language, { maximumFractionDigits: 2 });
        return (
          <div
            key={side}
            role="slider"
            tabIndex={0}
            aria-label={t(`print.margins.${side}`)}
            aria-orientation={upright(side) ? 'horizontal' : 'vertical'}
            aria-valuemin={0}
            aria-valuemax={Math.round(extent(side) * 0.45)}
            aria-valuenow={Math.round(points)}
            aria-valuetext={`${inches}″`}
            title={`${t(`print.margins.${side}`)}: ${inches}″`}
            data-testid={`print-margin-${side}`}
            className={upright(side) ? styles.upright : styles.level}
            style={upright(side) ? { left: part } : { top: part }}
            onKeyDown={key(side, points)}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture?.(e.pointerId);
              setMoving({ side, points });
            }}
            onPointerMove={(e) => moving?.side === side && setMoving({ side, points: at(side, e) })}
            onPointerUp={(e) => {
              if (moving?.side !== side) return;
              setMoving(null);
              const now = at(side, e);
              if (Math.abs(now - set) > 0.5) margins.onChange(side, now);
            }}
            onPointerCancel={() => setMoving(null)}
          />
        );
      })}
    </div>
  );
}
