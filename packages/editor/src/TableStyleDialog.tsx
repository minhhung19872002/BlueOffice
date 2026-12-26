/**
 * Modify Style of a table style (DOC-STYLE-001): the formatting of each part — whole table,
 * header and total rows, first and last columns, bands and corner cells (ECMA-376 Part 1,
 * §17.7.6.6 tblStylePr) — with a preview table.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { TablePartName, TablePartSpec } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState, type CSSProperties } from 'react';
import { cssColor } from './DocColorPalette';
import { ColorDrop } from './dialogControls';
import styles from './Editor.module.css';

const LINES = ['none', 'outside', 'all'] as const;
const LINE_STYLES = ['single', 'double', 'dotted', 'dashed', 'thick'] as const;
const N = 5;

/** The parts that format cell (`row`, `col`) of the 5 × 5 preview, lowest first. */
export function previewParts(row: number, col: number): TablePartName[] {
  const out: TablePartName[] = ['wholeTable'];
  const inner = row > 0 && row < N - 1;
  if (inner) out.push(row % 2 === 1 ? 'band1Horz' : 'band2Horz');
  if (col > 0 && col < N - 1) out.push(col % 2 === 1 ? 'band1Vert' : 'band2Vert');
  if (col === 0) out.push('firstCol');
  if (col === N - 1) out.push('lastCol');
  if (row === N - 1) out.push('lastRow');
  if (row === 0) out.push('firstRow');
  if (row === 0 && col === 0) out.push('nwCell');
  if (row === 0 && col === N - 1) out.push('neCell');
  if (row === N - 1 && col === 0) out.push('swCell');
  if (row === N - 1 && col === N - 1) out.push('seCell');
  return out;
}

export function cellCss(parts: TablePartSpec[], row: number, col: number): CSSProperties {
  const css: CSSProperties = { padding: '2px 8px', fontSize: 11 };
  for (const name of previewParts(row, col)) {
    const p = parts.find((x) => x.part === name);
    if (!p) continue;
    if (p.fill) css.background = cssColor(p.fill);
    if (p.color) css.color = cssColor(p.color);
    if (p.bold !== null) css.fontWeight = p.bold ? 700 : 400;
    if (p.italic !== null) css.fontStyle = p.italic ? 'italic' : 'normal';
    if (p.font) css.fontFamily = `"${p.font}", serif`;
    if (p.vAlign) css.verticalAlign = p.vAlign === 'center' ? 'middle' : p.vAlign;
    if (p.lines === 'all' && p.border) {
      css.border = `${Math.max(1, Math.round(p.border.size / 6))}px solid ${cssColor(
        p.border.color,
        'currentColor',
      )}`;
    } else if (p.lines === 'custom' && p.border) {
      // Some of the lines: those between the rows stand for them.
      css.borderTop = `1px solid ${cssColor(p.border.color, 'currentColor')}`;
      css.borderBottom = css.borderTop;
    } else if (p.lines === 'none') css.border = 'none';
  }
  return css;
}

export function TableStyleDialog({
  name,
  initial,
  error,
  naming,
  onOk,
  onCancel,
}: {
  name: string;
  /** Every part, in the list's order. */
  initial: TablePartSpec[];
  error?: string | null;
  /** The changed parts. */
  onOk: (parts: TablePartSpec[], name: string) => void;
  /** A new style: its name is asked for (`name` is the one it starts from). */
  naming?: boolean;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const [parts, setParts] = useState(initial);
  const [newName, setNewName] = useState('');
  const [sel, setSel] = useState<TablePartName>('wholeTable');
  const p = parts.find((x) => x.part === sel) ?? parts[0];
  if (!p) return null;
  const set = (patch: Partial<TablePartSpec>) =>
    setParts((all) => all.map((x) => (x.part === sel ? { ...x, ...patch } : x)));
  const line = p.border ?? { style: 'single', size: 4, color: null };
  const tri = (key: 'bold' | 'italic') => (
    <label className={styles.field}>
      <span>{t(`docStyles.dialog.${key}`)}</span>
      <select
        data-testid={`table-part-${key}`}
        value={p[key] === null ? '' : String(p[key])}
        onChange={(e) => set({ [key]: e.target.value === '' ? null : e.target.value === 'true' })}
      >
        <option value="">{t('tableStyleDialog.notSet')}</option>
        <option value="true">{t('tableStyleDialog.on')}</option>
        <option value="false">{t('tableStyleDialog.off')}</option>
      </select>
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onCancel()}
      title={naming ? t('tableStyleDialog.newTitle') : t('tableStyleDialog.title', { name })}
      testId="table-style-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onCancel}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="table-style-ok"
            disabled={naming && !newName.trim()}
            onClick={() =>
              onOk(
                parts.filter((x, i) => x !== initial[i]),
                newName.trim(),
              )
            }
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      {naming && (
        <>
          <label className={styles.field}>
            <span>{t('tableStyleDialog.name')}</span>
            <input
              data-testid="table-style-name"
              data-autofocus
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
            />
          </label>
          {name && <p className={styles.hint}>{t('tableStyleDialog.basedOn', { name })}</p>}
        </>
      )}
      <label className={styles.field}>
        <span>{t('tableStyleDialog.applyTo')}</span>
        <select
          data-testid="table-part"
          value={sel}
          onChange={(e) => setSel(e.target.value as TablePartName)}
        >
          {parts.map((x) => (
            <option key={x.part} value={x.part}>
              {t(`tableStyleDialog.parts.${x.part}`)}
            </option>
          ))}
        </select>
      </label>
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('docStyles.dialog.font')}</span>
          <input
            data-testid="table-part-font"
            value={p.font ?? ''}
            onChange={(e) => set({ font: e.target.value || null })}
          />
        </label>
        <label className={styles.field}>
          <span>{t('docStyles.dialog.size')}</span>
          <input
            type="number"
            min={1}
            max={1638}
            step={0.5}
            data-testid="table-part-size"
            value={p.size === null ? '' : p.size / 2}
            onChange={(e) => {
              const v = Math.round(Number(e.target.value) * 2);
              set({ size: e.target.value !== '' && v > 0 ? v : null });
            }}
          />
        </label>
        {tri('bold')}
        {tri('italic')}
        <label className={styles.field}>
          <span>{t('docStyles.dialog.color')}</span>
          <ColorDrop
            value={p.color}
            testId="table-part-color"
            label={t('docStyles.dialog.color')}
            onChange={(color) => set({ color })}
          />
        </label>
        <label className={styles.field}>
          <span>{t('docStyles.dialog.shading')}</span>
          <ColorDrop
            kind="shading"
            value={p.fill}
            testId="table-part-fill"
            label={t('docStyles.dialog.shading')}
            onChange={(fill) => set({ fill })}
          />
        </label>
        <label className={styles.field}>
          <span>{t('tableStyleDialog.borders')}</span>
          <select
            data-testid="table-part-lines"
            value={p.lines ?? ''}
            onChange={(e) => {
              const v = e.target.value as '' | (typeof LINES)[number];
              if (v === '') set({ lines: null, border: null });
              else set({ lines: v, border: v === 'none' ? null : line });
            }}
          >
            <option value="">{t('tableStyleDialog.notSet')}</option>
            {LINES.map((l) => (
              <option key={l} value={l}>
                {t(`tableStyleDialog.lines.${l}`)}
              </option>
            ))}
            {p.lines === 'custom' && (
              <option value="custom">{t('tableStyleDialog.lines.custom')}</option>
            )}
          </select>
        </label>
        {p.lines && p.lines !== 'none' && (
          <>
            <label className={styles.field}>
              <span>{t('tableStyleDialog.lineStyle')}</span>
              <select
                data-testid="table-part-line-style"
                value={line.style}
                onChange={(e) => set({ border: { ...line, style: e.target.value } })}
              >
                {!LINE_STYLES.some((x) => x === line.style) && (
                  <option value={line.style}>{line.style}</option>
                )}
                {LINE_STYLES.map((x) => (
                  <option key={x} value={x}>
                    {t(`tableStyleDialog.lineStyles.${x}`)}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.field}>
              <span>{t('tableStyleDialog.lineWidth')}</span>
              <input
                type="number"
                min={0.25}
                max={12}
                step={0.25}
                data-testid="table-part-line-width"
                value={line.size / 8}
                onChange={(e) => {
                  const v = Math.round(Number(e.target.value) * 8);
                  if (v > 0) set({ border: { ...line, size: Math.min(96, v) } });
                }}
              />
            </label>
            <label className={styles.field}>
              <span>{t('tableStyleDialog.lineColor')}</span>
              <ColorDrop
                value={line.color ?? null}
                testId="table-part-line-color"
                label={t('tableStyleDialog.lineColor')}
                onChange={(color) => set({ border: { ...line, color } })}
              />
            </label>
          </>
        )}
        <label className={styles.field}>
          <span>{t('tableStyleDialog.vAlign')}</span>
          <select
            data-testid="table-part-valign"
            value={p.vAlign ?? ''}
            onChange={(e) => set({ vAlign: (e.target.value || null) as TablePartSpec['vAlign'] })}
          >
            <option value="">{t('tableStyleDialog.notSet')}</option>
            {(['top', 'center', 'bottom'] as const).map((v) => (
              <option key={v} value={v}>
                {t(`tableStyleDialog.vAligns.${v}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <table
        aria-hidden="true"
        data-testid="table-style-preview"
        style={{ borderCollapse: 'collapse', background: '#fff', color: '#000', marginTop: 8 }}
      >
        <tbody>
          {Array.from({ length: N }, (_, r) => (
            <tr key={r}>
              {Array.from({ length: N }, (_, c) => (
                <td key={c} style={cellCss(parts, r, c)}>
                  {r * N + c + 1}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {error && (
        <div className={styles.hint} role="alert" data-testid="table-style-error">
          {t(`docStyles.errors.${error}`, { defaultValue: t('docStyles.errors.failed') })}
        </div>
      )}
    </Dialog>
  );
}
