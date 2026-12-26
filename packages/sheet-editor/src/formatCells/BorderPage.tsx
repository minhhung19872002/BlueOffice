import { useTranslation } from '@blueoffice/i18n';
import type { EdgeLine, EdgeName } from '@blueoffice/platform';
import { DialogField, DialogGroup } from '@blueoffice/ui';
import { useRef, useState, type MouseEvent } from 'react';
import styles from './formatCells.module.css';
import { BorderLine, LINE_STYLES } from './parts';
import { SheetColorDrop } from '../themeColor';

export type Edges = Record<EdgeName, EdgeLine | null>;

const NONE: EdgeLine = { style: '', color: '' };
const same = (a: EdgeLine | null, b: EdgeLine) =>
  !!a && a.style === b.style && (a.style === '' || a.color === b.color);

/** Ends of each line in a box of 1 × 1. */
const PLACE: Record<EdgeName, [number, number, number, number]> = {
  top: [0, 0, 1, 0],
  innerHorizontal: [0, 0.5, 1, 0.5],
  bottom: [0, 1, 1, 1],
  left: [0, 0, 0, 1],
  innerVertical: [0.5, 0, 0.5, 1],
  right: [1, 0, 1, 1],
  diagonalUp: [0, 1, 1, 0],
  diagonalDown: [0, 0, 1, 1],
};
const OUTER: readonly EdgeName[] = ['top', 'bottom', 'left', 'right'];
const ALL = Object.keys(PLACE) as EdgeName[];

/** A small box with some of its lines dark. */
function BoxPicture({ on, size }: { on: readonly EdgeName[]; size: number }) {
  const at = (v: number) => 3.5 + v * (size - 7);
  return (
    <svg width={size} height={size} aria-hidden="true">
      {ALL.filter((e) => !e.startsWith('diagonal')).map((e) => {
        const [x1, y1, x2, y2] = PLACE[e];
        return (
          <line
            key={e}
            x1={at(x1)}
            y1={at(y1)}
            x2={at(x2)}
            y2={at(y2)}
            stroke="#9a9a9a"
            strokeDasharray="1 2"
          />
        );
      })}
      {on.map((e) => {
        const [x1, y1, x2, y2] = PLACE[e];
        return (
          <line
            key={e}
            x1={at(x1)}
            y1={at(y1)}
            x2={at(x2)}
            y2={at(y2)}
            stroke="#1b1b1b"
            strokeWidth={size > 30 ? 2 : 1.6}
          />
        );
      })}
    </svg>
  );
}

export function BorderPage({
  edges,
  hasRows,
  hasCols,
  onChange,
}: {
  edges: Edges;
  hasRows: boolean;
  hasCols: boolean;
  onChange: (changed: Partial<Record<EdgeName, EdgeLine>>) => void;
}) {
  const { t } = useTranslation();
  const [line, setLine] = useState<EdgeLine>({ style: 'thin', color: '' });
  const list = useRef<HTMLDivElement>(null);
  const usable = (e: EdgeName) =>
    e === 'innerHorizontal' ? hasRows : e === 'innerVertical' ? hasCols : true;
  const inner = (['innerHorizontal', 'innerVertical'] as const).filter(usable);
  const put = (names: readonly EdgeName[], to: EdgeLine) =>
    onChange(Object.fromEntries(names.map((n) => [n, to])));
  // The same line again takes it away.
  const toggle = (e: EdgeName) => put([e], same(edges[e], line) ? NONE : line);

  const [w, h, pad] = [200, 128, 16];
  const point = (x: number, y: number) =>
    [pad + x * (w - 2 * pad), pad + y * (h - 2 * pad)] as const;
  const press = (e: MouseEvent<SVGSVGElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - box.left - pad) / (w - 2 * pad);
    const y = (e.clientY - box.top - pad) / (h - 2 * pad);
    const far: [EdgeName, number][] = [
      ['top', Math.abs(y)],
      ['bottom', Math.abs(y - 1)],
      ['left', Math.abs(x)],
      ['right', Math.abs(x - 1)],
      ['innerHorizontal', Math.abs(y - 0.5)],
      ['innerVertical', Math.abs(x - 0.5)],
    ];
    const near = far.filter(([n]) => usable(n)).sort((a, b) => a[1] - b[1])[0];
    if (near && near[1] < 0.2) toggle(near[0]);
  };
  const button = (e: EdgeName) => (
    <button
      key={e}
      type="button"
      className={styles.edge}
      data-testid={`format-cells-edge-${e}`}
      aria-label={t(`sheetDlg.fc.edges.${e}`)}
      title={t(`sheetDlg.fc.edges.${e}`)}
      data-line={edges[e]?.style ?? ''}
      aria-pressed={edges[e] === null ? 'mixed' : !!edges[e]?.style}
      disabled={!usable(e)}
      onClick={() => toggle(e)}
    >
      <BoxPicture on={[e]} size={22} />
    </button>
  );
  const preset = (id: string, names: readonly EdgeName[], on: readonly EdgeName[]) => (
    <button
      type="button"
      className={styles.preset}
      data-testid={`format-cells-preset-${id}`}
      disabled={names.length === 0}
      onClick={() => put(names, id === 'none' ? NONE : line)}
    >
      <BoxPicture on={on} size={38} />
      {t(`sheetFc.${id}`)}
    </button>
  );
  // Text of the picture: one block, or a block per cell.
  const cells = [0, 1]
    .slice(0, hasRows ? 2 : 1)
    .flatMap((r) => [0, 1].slice(0, hasCols ? 2 : 1).map((c) => [r, c] as const));

  return (
    <>
      <div className={styles.columns}>
        <DialogGroup title={t('sheetFc.line')}>
          <span>{t('sheetFc.style')}</span>
          <div
            ref={list}
            role="radiogroup"
            aria-label={t('sheetFc.style')}
            className={styles.lines}
            onKeyDown={(e) => {
              const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 7, ArrowLeft: -7 }[e.key];
              if (!step) return;
              e.preventDefault();
              const next = LINE_STYLES.indexOf(line.style as (typeof LINE_STYLES)[number]) + step;
              const to = LINE_STYLES[next];
              if (to === undefined) return;
              setLine({ ...line, style: to });
              list.current?.querySelector<HTMLElement>(`[data-line="${to || 'none'}"]`)?.focus();
            }}
          >
            {LINE_STYLES.map((s) => (
              <button
                key={s}
                type="button"
                role="radio"
                aria-checked={line.style === s}
                tabIndex={line.style === s ? 0 : -1}
                data-line={s || 'none'}
                data-testid={`format-cells-line-${s || 'none'}`}
                aria-label={t(`sheetDlg.fc.lines.${s || 'none'}`)}
                title={t(`sheetDlg.fc.lines.${s || 'none'}`)}
                onClick={() => setLine({ ...line, style: s })}
              >
                {s ? (
                  <svg width="56" height="8" aria-hidden="true">
                    <BorderLine style={s} color={line.color} x1={0} y1={4} x2={56} y2={4} />
                  </svg>
                ) : (
                  t('sheetFc.none')
                )}
              </button>
            ))}
          </div>
          <DialogField text={t('sheetDlg.fc.color')} above>
            <SheetColorDrop
              value={line.color || null}
              onChange={(c) => setLine({ ...line, color: c ?? '' })}
              testId="format-cells-line-color"
              label={t('sheetFc.color')}
            />
          </DialogField>
        </DialogGroup>
        <div className={`${styles.stack} ${styles.grow}`}>
          <DialogGroup title={t('sheetFc.presets')}>
            <div className={styles.presets}>
              {preset('none', ALL, [])}
              {preset('outline', OUTER, OUTER)}
              {preset('inside', inner, ['innerHorizontal', 'innerVertical'])}
            </div>
          </DialogGroup>
          <DialogGroup title={t('sheetFc.border')}>
            <div className={styles.edgeGrid}>
              <div className={styles.edgeSide}>
                {(['top', 'innerHorizontal', 'bottom'] as const).map(button)}
              </div>
              <svg
                width={w}
                height={h}
                className={styles.picture}
                data-testid="format-cells-border-picture"
                role="img"
                aria-label={t('sheetFc.preview')}
                onClick={press}
              >
                {cells.map(([r, c]) => {
                  const [x, y] = point(
                    (c + 0.5) / (hasCols ? 2 : 1),
                    (r + 0.5) / (hasRows ? 2 : 1),
                  );
                  return (
                    <text key={`${r}${c}`} x={x} y={y + 4} textAnchor="middle" fontSize="12">
                      {t('sheetFc.text')}
                    </text>
                  );
                })}
                {ALL.filter(usable).map((e) => {
                  const [x1, y1] = point(PLACE[e][0], PLACE[e][1]);
                  const [x2, y2] = point(PLACE[e][2], PLACE[e][3]);
                  const l = edges[e];
                  // Different lines in the selection: a grey band.
                  return l ? (
                    <BorderLine key={e} {...l} x1={x1} y1={y1} x2={x2} y2={y2} />
                  ) : (
                    <line
                      key={e}
                      x1={x1}
                      y1={y1}
                      x2={x2}
                      y2={y2}
                      stroke="#b5b5b5"
                      strokeWidth="4"
                      strokeDasharray="1 1"
                    />
                  );
                })}
              </svg>
              <span />
              <div className={styles.edgeUnder}>
                {(['diagonalUp', 'left', 'innerVertical', 'right', 'diagonalDown'] as const).map(
                  button,
                )}
              </div>
            </div>
          </DialogGroup>
        </div>
      </div>
      <p className={`${styles.note} ${styles.last}`}>{t('sheetDlg.fc.borderNote')}</p>
    </>
  );
}
