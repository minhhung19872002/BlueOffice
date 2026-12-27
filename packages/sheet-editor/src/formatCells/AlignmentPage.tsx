import { useTranslation } from '@blueoffice/i18n';
import { DialogCheck, DialogField, DialogGroup, Spin } from '@blueoffice/ui';
import type { PointerEvent } from 'react';
import { VERTICAL_TEXT, degreesToRotation, rotationToDegrees } from '../orientation';
import type { PageProps } from './FormatCellsDialog';
import styles from './formatCells.module.css';

const COUNT = { suffix: '', per: 1, step: 1 };
const H_ALIGN: readonly [string, string][] = [
  ['', 'hGeneral'],
  ['left', 'hLeft'],
  ['center', 'hCenter'],
  ['right', 'hRight'],
  ['fill', 'hFill'],
  ['justify', 'hJustify'],
  ['centerContinuous', 'hCenterAcross'],
  ['distributed', 'hDistributed'],
];
const V_ALIGN: readonly [string, string][] = [
  ['top', 'vTop'],
  ['center', 'vCenter'],
  ['', 'vBottom'],
  ['justify', 'vJustify'],
  ['distributed', 'vDistributed'],
];
const INDENTED = ['left', 'right', 'distributed'];

export function AlignmentPage({ get, set }: PageProps) {
  const { t } = useTranslation();
  const h = get('hAlign');
  const v = get('vAlign');
  const wrap = get('wrap');
  const rotation = get('rotation');
  const stacked = rotation === VERTICAL_TEXT;
  const degrees = rotation === null ? null : rotationToDegrees(rotation);
  // Text that fills or breaks into lines has nothing to shrink.
  const noShrink = wrap === true || ['fill', 'justify', 'distributed'].includes(h ?? '');
  const choose = (list: readonly [string, string][], value: string | null) => (
    <>
      {value === null && <option value="mixed" />}
      {list.map(([id, key]) => (
        <option key={id} value={id}>
          {t(`sheetFc.${key}`)}
        </option>
      ))}
    </>
  );
  return (
    <div className={styles.columns}>
      <div className={`${styles.stack} ${styles.grow}`}>
        <DialogGroup title={t('sheetFc.textAlignment')}>
          <div className={styles.columns}>
            <div className={styles.stack}>
              <DialogField text={t('sheetDlg.fc.horizontal')} above>
                <select
                  data-testid="format-cells-halign"
                  data-autofocus
                  value={h ?? 'mixed'}
                  onChange={(e) => {
                    const to = e.target.value;
                    set({
                      hAlign: to,
                      ...(INDENTED.includes(to) ? {} : { indent: 0 }),
                      ...(to === 'distributed' ? {} : { justifyLastLine: false }),
                    });
                  }}
                >
                  {choose(H_ALIGN, h)}
                </select>
              </DialogField>
              <DialogField text={t('sheetDlg.fc.vertical')} above>
                <select
                  data-testid="format-cells-valign"
                  value={v ?? 'mixed'}
                  onChange={(e) => set({ vAlign: e.target.value })}
                >
                  {choose(V_ALIGN, v)}
                </select>
              </DialogField>
            </div>
            <DialogField text={t('sheetDlg.fc.indent')} above>
              <Spin
                value={get('indent')}
                onChange={(indent) =>
                  // An indent needs a side to start from.
                  set({
                    indent,
                    ...(indent > 0 && !INDENTED.includes(h ?? '') ? { hAlign: 'left' } : {}),
                  })
                }
                unit={COUNT}
                max={250}
                testId="format-cells-indent"
                label={t('sheetFc.indent')}
              />
            </DialogField>
          </div>
          <DialogCheck
            text={t('sheetDlg.fc.justifyDistributed')}
            testId="format-cells-justify"
            checked={get('justifyLastLine')}
            disabled={h !== 'distributed'}
            onChange={(justifyLastLine) => set({ justifyLastLine, indent: 0 })}
          />
        </DialogGroup>
        <DialogGroup title={t('sheetFc.textControl')}>
          <DialogCheck
            text={t('sheetDlg.fc.wrap')}
            testId="format-cells-wrap"
            checked={wrap}
            onChange={(on) => set({ wrap: on, ...(on ? { shrink: false } : {}) })}
          />
          <DialogCheck
            text={t('sheetDlg.fc.shrink')}
            testId="format-cells-shrink"
            checked={get('shrink')}
            disabled={noShrink}
            onChange={(shrink) => set({ shrink })}
          />
          <DialogCheck
            text={t('sheetDlg.fc.merge')}
            testId="format-cells-merge"
            checked={get('merged')}
            onChange={(merged) => set({ merged })}
          />
        </DialogGroup>
        <DialogGroup title={t('sheetFc.rtl')}>
          <DialogField text={t('sheetDlg.fc.direction')} above>
            <select
              data-testid="format-cells-direction"
              value={get('readingOrder') ?? 'mixed'}
              onChange={(e) => set({ readingOrder: Number(e.target.value) })}
            >
              {get('readingOrder') === null && <option value="mixed" />}
              <option value={0}>{t('sheetFc.dirContext')}</option>
              <option value={1}>{t('sheetFc.dirLtr')}</option>
              <option value={2}>{t('sheetFc.dirRtl')}</option>
            </select>
          </DialogField>
        </DialogGroup>
      </div>
      <div className={styles.stack}>
        <DialogGroup title={t('sheetFc.orientation')}>
          <div className={styles.orientation}>
            <button
              type="button"
              className={styles.stacked}
              data-testid="format-cells-vertical"
              aria-label={t('sheetEditor.fmt.verticalText')}
              aria-pressed={stacked}
              onClick={() => set({ rotation: degreesToRotation(0, !stacked) })}
            >
              {[...t('sheetFc.text')].join('\n')}
            </button>
            <Dial
              degrees={stacked ? null : degrees}
              text={t('sheetFc.text')}
              label={t('sheetFc.orientation')}
              onChange={(d) => set({ rotation: degreesToRotation(d, false) })}
            />
          </div>
          <DialogField text={t('sheetDlg.fc.degrees')} reverse>
            <Spin
              value={degrees}
              onChange={(d) => set({ rotation: degreesToRotation(d, false) })}
              unit={COUNT}
              min={-90}
              max={90}
              testId="format-cells-rotation"
              label={t('sheetFc.degrees')}
            />
          </DialogField>
        </DialogGroup>
      </div>
    </div>
  );
}

/** Half a clock face: the hand shows the direction of the text. */
function Dial({
  degrees,
  text,
  label,
  onChange,
}: {
  degrees: number | null;
  text: string;
  label: string;
  onChange: (degrees: number) => void;
}) {
  const [cx, cy, r] = [16, 75, 58];
  const point = (d: number, at: number) => {
    const a = (d * Math.PI) / 180;
    return { x: cx + Math.cos(a) * at, y: cy - Math.sin(a) * at };
  };
  const turn = (e: PointerEvent<SVGSVGElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    const [dx, dy] = [e.clientX - box.left - cx, cy - (e.clientY - box.top)];
    const d = (Math.atan2(dy, Math.max(0, dx)) * 180) / Math.PI;
    // Near a mark: the mark.
    const mark = Math.round(d / 15) * 15;
    onChange(Math.abs(mark - d) < 5 ? mark : Math.round(d));
  };
  const shown = degrees ?? 0;
  return (
    <svg
      width="106"
      height="150"
      className={styles.dial}
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={-90}
      aria-valuemax={90}
      aria-valuenow={shown}
      data-testid="format-cells-dial"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        turn(e);
      }}
      onPointerMove={(e) => e.buttons === 1 && turn(e)}
      onKeyDown={(e) => {
        const step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key];
        const page = { PageUp: 15, PageDown: -15 }[e.key];
        const by = step ?? page;
        if (!by) return;
        e.preventDefault();
        onChange(Math.max(-90, Math.min(90, shown + by)));
      }}
    >
      {Array.from({ length: 13 }, (_, i) => i * 15 - 90).map((d) => {
        const { x, y } = point(d, r);
        const main = d % 45 === 0;
        return (
          <rect
            key={d}
            x={x - (main ? 3 : 1.5)}
            y={y - (main ? 3 : 1.5)}
            width={main ? 6 : 3}
            height={main ? 6 : 3}
            transform={main ? `rotate(45 ${x} ${y})` : undefined}
            fill={d === degrees ? '#c62f36' : 'currentColor'}
          />
        );
      })}
      {degrees !== null && (
        <g transform={`rotate(${-degrees} ${cx} ${cy})`}>
          <text x={cx} y={cy + 4} fontSize="12" fill="currentColor">
            {text}
          </text>
          <line x1={cx + 30} y1={cy} x2={cx + r - 8} y2={cy} stroke="currentColor" />
        </g>
      )}
    </svg>
  );
}
