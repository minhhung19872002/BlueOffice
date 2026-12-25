/**
 * Insert › Table › Insert Table…, and Table Layout › Properties: the table, its row, column
 * and cell at the caret (§17.4 tblPr, trPr, tcPr) and the alternative text.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  Alignment,
  EditCommand,
  FormatState,
  TableEdit,
  TableFloat,
  TableState,
} from '@blueoffice/platform';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogPicks,
  DialogTabs,
  lengthUnit,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useId, useState } from 'react';
import { sendSteps, type Run, type RunSteps } from './dialogControls';
import own from './dialogControls.module.css';

const COUNT: SpinUnit = { suffix: '', per: 1, step: 1 };
const PERCENT: SpinUnit = { suffix: '%', per: 1, step: 1 };

/** What Insert Table remembers for the next table. */
const REMEMBER = 'blueoffice.doc.insertTable';
type AutoFit = 'fixed' | 'contents' | 'window';
interface TableSize {
  cols: number;
  rows: number;
  fit: AutoFit;
}

function remembered(): TableSize | null {
  try {
    const v = JSON.parse(localStorage.getItem(REMEMBER) ?? 'null') as Partial<TableSize> | null;
    if (!v?.cols || !v.rows) return null;
    return { cols: v.cols, rows: v.rows, fit: v.fit ?? 'fixed' };
  } catch {
    return null;
  }
}

function remember(v: TableSize | null): void {
  try {
    if (v) localStorage.setItem(REMEMBER, JSON.stringify(v));
    else localStorage.removeItem(REMEMBER);
  } catch {
    // Private mode: nothing is remembered.
  }
}

/** The commands of Insert Table. `width`: twips of a fixed column, null = the text width. */
export function insertTableCommands(size: TableSize, width: number | null): EditCommand[] {
  const out: EditCommand[] = [{ cmd: 'insertTable', rows: size.rows, cols: size.cols }];
  if (size.fit !== 'fixed') {
    out.push({ cmd: 'tableEdit', edit: { kind: 'autoFit', mode: size.fit } });
  } else if (width !== null) {
    out.push(
      { cmd: 'tableEdit', edit: { kind: 'select', part: 'table' } },
      { cmd: 'tableEdit', edit: { kind: 'columnWidth', twips: width } },
      // The caret goes to one cell again.
      { cmd: 'tableEdit', edit: { kind: 'select', part: 'cell' } },
    );
  }
  return out;
}

export function InsertTableDialog({
  run,
  steps,
  language,
  onClose,
}: {
  run: Run;
  steps?: RunSteps;
  language: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const name = useId();
  const [saved] = useState(remembered);
  const [v, setV] = useState<TableSize>(saved ?? { cols: 5, rows: 2, fit: 'fixed' });
  const [width, setWidth] = useState<number | null>(null);
  const [keep, setKeep] = useState(false);
  const unit = lengthUnit(language);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.insertTable.title')}
      testId="insert-table-dialog"
      width={300}
      dense
      footer={
        <DialogButtons
          testId="insert-table-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            if (keep) remember(v);
            onClose();
            void sendSteps(run, steps, insertTableCommands(v, width));
          }}
        />
      }
    >
      <DialogGroup title={t('dlg.insertTable.size')}>
        {(
          [
            ['cols', 63],
            ['rows', 32767],
          ] as const
        ).map(([k, max]) => (
          <DialogField key={k} text={t(`dlg.insertTable.${k}`)} width={150}>
            <Spin
              testId={`insert-table-${k}`}
              autoFocus={k === 'cols'}
              unit={COUNT}
              min={1}
              max={max}
              value={v[k]}
              onChange={(n) => setV((s) => ({ ...s, [k]: n }))}
            />
          </DialogField>
        ))}
      </DialogGroup>
      <DialogGroup title={t('dlg.insertTable.autoFit')}>
        {(['fixed', 'contents', 'window'] as const).map((fit) => (
          <div key={fit} className={own.columns} style={{ gap: 8, alignItems: 'center' }}>
            <DialogField text={t(`dlg.insertTable.${fit}`)} reverse>
              <input
                type="radio"
                name={name}
                data-testid={`insert-table-${fit}`}
                checked={v.fit === fit}
                onChange={() => setV((s) => ({ ...s, fit }))}
              />
            </DialogField>
            {fit === 'fixed' && (
              <Spin
                testId="insert-table-width"
                label={accelText(t('dlg.insertTable.fixed'))}
                unit={unit}
                min={200}
                emptyAt={0}
                placeholder={t('dlg.insertTable.auto')}
                disabled={v.fit !== 'fixed'}
                value={width}
                onChange={setWidth}
              />
            )}
          </div>
        ))}
      </DialogGroup>
      <DialogCheck
        text={t('dlg.insertTable.remember')}
        testId="insert-table-remember"
        checked={keep}
        onChange={setKeep}
      />
    </Dialog>
  );
}

const TABS = ['table', 'row', 'column', 'cell', 'alt'] as const;
type Tab = (typeof TABS)[number];

const DEFAULT_FLOAT: TableFloat = {
  left_from_text: 180,
  right_from_text: 180,
  top_from_text: 0,
  bottom_from_text: 0,
  horz_anchor: 'text',
  vert_anchor: 'text',
  x: 0,
  x_align: null,
  y: 0,
  y_align: null,
};

const TextLines = ({ x, y, w, n }: { x: number; y: number; w: number; n: number }) => (
  <>
    {Array.from({ length: n }, (_, i) => (
      <rect key={i} x={x} y={y + i * 5} width={w} height="1.6" fill="#a8a8a8" />
    ))}
  </>
);

/** A page with a table at `x`; `around`: the text goes on beside it. */
const TablePicture = ({ x, around }: { x: number; around?: boolean }) => (
  <svg viewBox="0 0 48 42" width="48" height="42">
    <TextLines x={5} y={4} w={38} n={2} />
    {around && <TextLines x={26} y={15} w={17} n={3} />}
    <g transform={`translate(${x} 14)`} stroke="#1A5FCC" fill="none">
      <path d="M.5.5h16v13h-16zM.5 5h16M.5 9.5h16M8.5.5v13" />
    </g>
    <TextLines x={5} y={31} w={38} n={2} />
  </svg>
);

const CellPicture = ({ y }: { y: number }) => (
  <svg viewBox="0 0 48 42" width="48" height="42">
    <rect x="6" y="4" width="36" height="34" fill="none" stroke="#444" />
    <TextLines x={11} y={y} w={26} n={3} />
  </svg>
);

export function TablePropertiesDialog({
  format,
  run,
  steps,
  language,
  onBorders,
  onClose,
}: {
  format: FormatState | null | undefined;
  run: Run;
  steps?: RunSteps;
  language: string;
  /** Borders and Shading…: the changes are applied and that dialog opens. */
  onBorders?: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>('table');
  const [sub, setSub] = useState<'options' | 'position' | null>(null);
  const [edits, setEdits] = useState<Partial<TableForm>>({});
  const ts = format?.table;
  if (!ts) return null;
  const now = tableForm(ts);
  const v: TableForm = { ...now, ...edits };
  const set = (p: Partial<TableForm>) => setEdits((e) => ({ ...e, ...p }));
  const unit = lengthUnit(language);

  const send = async () => {
    const cmds = tableCommands(ts, edits).map((edit) => ({ cmd: 'tableEdit' as const, edit }));
    setEdits({});
    await sendSteps(run, steps, cmds);
  };
  /** Previous / Next Row and Column keep what was typed and go on. */
  const go = async (part: 'prevRow' | 'nextRow' | 'prevColumn' | 'nextColumn') => {
    await send();
    await run({ cmd: 'tableEdit', edit: { kind: 'select', part } });
  };

  if (sub === 'options')
    return <TableOptions v={v} unit={unit} onOk={(p) => set(p)} onClose={() => setSub(null)} />;
  if (sub === 'position')
    return (
      <TablePositioning
        float={v.float ?? DEFAULT_FLOAT}
        overlap={v.overlap}
        unit={unit}
        onOk={(float, overlap) => set({ float, overlap, wrap: true })}
        onClose={() => setSub(null)}
      />
    );

  const width = (
    <div className={own.columns} style={{ gap: 10, alignItems: 'center' }}>
      <DialogCheck
        text={t('dlg.table.prefWidth')}
        testId="tp-width-on"
        checked={v.width !== null}
        onChange={(on) => set({ width: on ? { pct: false, value: 9360 } : null })}
      />
      <Spin
        testId="tp-width"
        label={accelText(t('dlg.table.prefWidth'))}
        unit={v.width?.pct ? PERCENT : unit}
        min={1}
        max={v.width?.pct ? 500 : 31680}
        disabled={!v.width}
        value={v.width?.value ?? 0}
        onChange={(value) => set({ width: { pct: !!v.width?.pct, value } })}
      />
      <DialogField text={t('dlg.table.measure')}>
        <select
          data-testid="tp-measure"
          style={{ width: 100 }}
          disabled={!v.width}
          value={v.width?.pct ? 'pct' : 'length'}
          onChange={(e) =>
            set({
              width:
                e.target.value === 'pct' ? { pct: true, value: 100 } : { pct: false, value: 9360 },
            })
          }
        >
          <option value="length">
            {t(language === 'en-US' ? 'dlg.table.inches' : 'dlg.table.centimetres')}
          </option>
          <option value="pct">{t('dlg.table.percent')}</option>
        </select>
      </DialogField>
    </div>
  );
  const nav = (a: 'prevRow' | 'prevColumn', b: 'nextRow' | 'nextColumn') => (
    <div className={own.columns} style={{ gap: 8 }}>
      <DialogButton text={t(`dlg.table.${a}`)} testId={`tp-${a}`} onClick={() => void go(a)} />
      <DialogButton text={t(`dlg.table.${b}`)} testId={`tp-${b}`} onClick={() => void go(b)} />
    </div>
  );

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.table.title')}
      testId="table-properties"
      width={464}
      dense
      footer={
        <DialogButtons
          testId="table-properties-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            onClose();
            void send();
          }}
        />
      }
    >
      <DialogTabs
        label={t('dlg.table.title')}
        testId="tp-tab"
        value={tab}
        onChange={setTab}
        tabs={TABS.map((id) => ({ id, label: t(`dlg.table.tabs.${id}`) }))}
      />
      <div role="tabpanel" className={own.page} style={{ minHeight: 335 }}>
        {tab === 'table' && (
          <>
            <DialogGroup title={t('dlg.table.size')}>{width}</DialogGroup>
            <DialogGroup title={t('dlg.table.alignment')}>
              <div className={own.columns}>
                <DialogPicks
                  label={t('dlg.table.alignment')}
                  testId="tp-align"
                  value={v.align}
                  onChange={(align) => set({ align })}
                  options={(['Left', 'Center', 'Right'] as const).map((id, i) => ({
                    id,
                    label: t(`dlg.table.aligns.${id}`),
                    picture: <TablePicture x={[5, 15.5, 26][i]!} />,
                  }))}
                />
                <DialogField text={t('dlg.table.indent')} above>
                  <Spin
                    testId="tp-indent"
                    unit={unit}
                    min={-31680}
                    disabled={v.align !== 'Left' || v.wrap}
                    value={v.indent}
                    onChange={(indent) => set({ indent })}
                  />
                </DialogField>
              </div>
            </DialogGroup>
            <DialogGroup title={t('dlg.table.wrapping')}>
              <div className={own.columns} style={{ alignItems: 'flex-end' }}>
                <DialogPicks
                  label={t('dlg.table.wrapping')}
                  testId="tp-wrap"
                  value={v.wrap ? 'around' : 'none'}
                  onChange={(w) => set({ wrap: w === 'around' })}
                  options={[
                    { id: 'none', label: t('dlg.table.wrapNone'), picture: <TablePicture x={5} /> },
                    {
                      id: 'around',
                      label: t('dlg.table.wrapAround'),
                      picture: <TablePicture x={5} around />,
                    },
                  ]}
                />
                <DialogButton
                  text={t('dlg.table.positioning')}
                  testId="tp-positioning"
                  disabled={!v.wrap}
                  onClick={() => setSub('position')}
                />
              </div>
            </DialogGroup>
            <div className={own.columns} style={{ gap: 8, justifyContent: 'flex-end' }}>
              {onBorders && (
                <DialogButton
                  text={t('dlg.table.borders')}
                  testId="tp-borders"
                  onClick={() => void send().then(onBorders)}
                />
              )}
              <DialogButton
                text={t('dlg.table.options')}
                testId="tp-options"
                onClick={() => setSub('options')}
              />
            </div>
          </>
        )}
        {tab === 'row' && (
          <>
            <span data-testid="tp-row">{t('dlg.table.rowN', { n: ts.row + 1 })}</span>
            <DialogGroup title={t('dlg.table.size')}>
              <div className={own.columns} style={{ gap: 10, alignItems: 'center' }}>
                <DialogCheck
                  text={t('dlg.table.height')}
                  testId="tp-height-on"
                  checked={v.rowHeight !== null}
                  onChange={(on) => set({ rowHeight: on ? 288 : null })}
                />
                <Spin
                  testId="tp-height"
                  label={accelText(t('dlg.table.height'))}
                  unit={unit}
                  disabled={v.rowHeight === null}
                  value={v.rowHeight ?? 0}
                  onChange={(rowHeight) => set({ rowHeight })}
                />
                <DialogField text={t('dlg.table.heightIs')}>
                  <select
                    data-testid="tp-height-rule"
                    disabled={v.rowHeight === null}
                    value={v.rowExact ? 'exact' : 'atLeast'}
                    onChange={(e) => set({ rowExact: e.target.value === 'exact' })}
                  >
                    <option value="atLeast">{t('dlg.para.spacings.atLeast')}</option>
                    <option value="exact">{t('dlg.para.spacings.exactly')}</option>
                  </select>
                </DialogField>
              </div>
            </DialogGroup>
            <DialogGroup title={t('dlg.table.optionsTitle')}>
              <DialogCheck
                text={t('dlg.table.breakRow')}
                testId="tp-break"
                checked={v.breakRow}
                onChange={(breakRow) => set({ breakRow })}
              />
              <DialogCheck
                text={t('dlg.table.headerRow')}
                testId="tp-header"
                checked={v.headerRow}
                onChange={(headerRow) => set({ headerRow })}
              />
            </DialogGroup>
            {nav('prevRow', 'nextRow')}
          </>
        )}
        {tab === 'column' && (
          <>
            <span data-testid="tp-column">{t('dlg.table.columnN', { n: ts.col + 1 })}</span>
            <DialogGroup title={t('dlg.table.size')}>
              <DialogField text={t('dlg.table.colWidth')}>
                <Spin
                  testId="tp-col-width"
                  unit={unit}
                  min={20}
                  value={v.colWidth}
                  onChange={(colWidth) => set({ colWidth })}
                />
              </DialogField>
            </DialogGroup>
            {nav('prevColumn', 'nextColumn')}
          </>
        )}
        {tab === 'cell' && (
          <DialogGroup title={t('dlg.table.vAlign')}>
            <DialogPicks
              label={t('dlg.table.vAlign')}
              testId="tp-v-align"
              value={v.vAlign}
              onChange={(vAlign) => set({ vAlign })}
              options={(['Top', 'Center', 'Bottom'] as const).map((id, i) => ({
                id,
                label: t(`dlg.table.vAligns.${id}`),
                picture: <CellPicture y={[7, 15, 23][i]!} />,
              }))}
            />
          </DialogGroup>
        )}
        {tab === 'alt' && (
          <>
            <DialogField text={t('dlg.table.altTitle')} above>
              <input
                type="text"
                data-testid="tp-alt-title"
                value={v.caption}
                onChange={(e) => set({ caption: e.target.value })}
              />
            </DialogField>
            <DialogField text={t('dlg.table.altDescription')} above>
              <textarea
                rows={5}
                data-testid="tp-alt-description"
                value={v.description}
                onChange={(e) => set({ description: e.target.value })}
              />
            </DialogField>
            <p className={own.note}>{t('dlg.table.altHint')}</p>
          </>
        )}
      </div>
    </Dialog>
  );
}

export interface TableForm {
  /** Preferred width in twips or percent; null = automatic. */
  width: { pct: boolean; value: number } | null;
  align: Alignment;
  indent: number;
  wrap: boolean;
  float: TableFloat | null;
  overlap: boolean;
  margins: { left: number; right: number; top: number; bottom: number };
  /** Automatically resize to fit contents. */
  resize: boolean;
  /** Twips between cells (0 = none). */
  spacing: number;
  rowHeight: number | null;
  rowExact: boolean;
  breakRow: boolean;
  headerRow: boolean;
  colWidth: number;
  vAlign: 'Top' | 'Center' | 'Bottom';
  caption: string;
  description: string;
}

export function tableForm(ts: TableState): TableForm {
  return {
    width:
      ts.widthPct != null
        ? { pct: true, value: ts.widthPct }
        : ts.width
          ? { pct: false, value: ts.width }
          : null,
    align: ts.align,
    indent: ts.indent ?? 0,
    wrap: ts.wrap,
    float: ts.float ?? null,
    overlap: ts.overlap !== false,
    margins: {
      left: ts.cellMargin[0],
      right: ts.cellMargin[1],
      top: ts.cellMarginV?.[0] ?? 0,
      bottom: ts.cellMarginV?.[1] ?? 0,
    },
    resize: !ts.fixedLayout,
    spacing: ts.cellSpacing ?? 0,
    rowHeight: ts.rowHeight || null,
    rowExact: !!ts.rowExact,
    breakRow: !ts.cantSplit,
    headerRow: ts.headerRow,
    colWidth: ts.colWidth,
    vAlign: ts.vAlign ?? 'Top',
    caption: ts.caption ?? '',
    description: ts.description ?? '',
  };
}

/** The edits for the fields that differ from the table's. */
export function tableCommands(ts: TableState, edits: Partial<TableForm>): TableEdit[] {
  const from = tableForm(ts);
  const v: TableForm = { ...from, ...edits };
  const has = (k: keyof TableForm) =>
    k in edits && JSON.stringify(edits[k]) !== JSON.stringify(from[k]);
  const out: TableEdit[] = [];
  if (has('resize')) out.push({ kind: 'autoFit', mode: v.resize ? 'contents' : 'fixed' });
  if (has('width') || has('align'))
    out.push({
      kind: 'properties',
      widthPct: v.width?.pct ? v.width.value : null,
      width: v.width && !v.width.pct ? v.width.value : null,
      align: v.align,
    });
  if (has('indent') && v.align === 'Left') out.push({ kind: 'indent', twips: v.indent });
  if (has('wrap')) out.push({ kind: 'wrap', around: v.wrap });
  if (v.wrap && v.float && (has('float') || has('overlap')))
    out.push({ kind: 'position', float: v.float, overlap: v.overlap });
  if (has('margins')) {
    const { left, right, top, bottom } = v.margins;
    out.push({ kind: 'cellMargins', left, right }, { kind: 'cellMarginsVertical', top, bottom });
  }
  if (has('spacing')) out.push({ kind: 'cellSpacing', twips: v.spacing });
  if (has('rowHeight')) out.push({ kind: 'rowHeight', twips: v.rowHeight });
  if (has('rowExact') && v.rowHeight !== null)
    out.push({ kind: 'rowHeightRule', exact: v.rowExact });
  if (has('breakRow')) out.push({ kind: 'allowRowBreak', on: v.breakRow });
  if (has('headerRow')) out.push({ kind: 'headerRow', on: v.headerRow });
  if (has('colWidth')) out.push({ kind: 'columnWidth', twips: v.colWidth });
  if (has('vAlign')) out.push({ kind: 'cellAlign', vertical: v.vAlign, horizontal: ts.cellHAlign });
  if (has('caption') || has('description'))
    out.push({ kind: 'altText', title: v.caption, description: v.description });
  return out;
}

const SIDES = ['top', 'left', 'bottom', 'right'] as const;

/** Table Options: default cell margins and resizing (§17.4.42 tblCellMar, §17.4.52 tblLayout). */
function TableOptions({
  v,
  unit,
  onOk,
  onClose,
}: {
  v: TableForm;
  unit: SpinUnit;
  onOk: (p: Pick<TableForm, 'margins' | 'resize' | 'spacing'>) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [margins, setMargins] = useState(v.margins);
  const [resize, setResize] = useState(v.resize);
  const [spaced, setSpaced] = useState(v.spacing > 0);
  const [spacing, setSpacing] = useState(v.spacing);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.table.optionsDialog')}
      testId="table-options"
      width={314}
      dense
      footer={
        <DialogButtons
          testId="table-options-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            onOk({ margins, resize, spacing: spaced ? spacing : 0 });
            onClose();
          }}
        />
      }
    >
      <DialogGroup title={t('dlg.table.cellMargins')}>
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
            gap: '2px 8px',
          }}
        >
          {SIDES.map((k, i) => (
            <DialogField key={k} text={t(`dlg.borders.space.${k}`)} width={44}>
              <Spin
                testId={`tp-margin-${k}`}
                autoFocus={i === 0}
                unit={unit}
                value={margins[k]}
                onChange={(n) => setMargins((m) => ({ ...m, [k]: n }))}
              />
            </DialogField>
          ))}
        </div>
      </DialogGroup>
      <DialogGroup title={t('dlg.table.cellSpacing')}>
        <div className={own.columns} style={{ gap: 8, alignItems: 'center' }}>
          <DialogCheck
            text={t('dlg.table.allowSpacing')}
            testId="tp-spacing-on"
            checked={spaced}
            onChange={(on) => {
              setSpaced(on);
              // 0.02", the usual distance, to start with.
              if (on && spacing === 0) setSpacing(30);
            }}
          />
          <Spin
            testId="tp-spacing"
            label={accelText(t('dlg.table.allowSpacing'))}
            unit={unit}
            value={spaced ? spacing : null}
            onChange={(n) => {
              setSpaced(n > 0);
              setSpacing(n);
            }}
          />
        </div>
      </DialogGroup>
      <DialogGroup title={t('dlg.table.optionsTitle')}>
        <DialogCheck
          text={t('dlg.table.resize')}
          testId="tp-resize"
          checked={resize}
          onChange={setResize}
        />
      </DialogGroup>
    </Dialog>
  );
}

const H_ALIGNS = ['left', 'center', 'right', 'inside', 'outside'] as const;
const V_POS = ['top', 'center', 'bottom', 'inside', 'outside'] as const;

/** Table Positioning (§17.4.57 tblpPr, §17.4.56 tblOverlap). */
function TablePositioning({
  float,
  overlap,
  unit,
  onOk,
  onClose,
}: {
  float: TableFloat;
  overlap: boolean;
  unit: SpinUnit;
  onOk: (float: TableFloat, overlap: boolean) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [f, setF] = useState(float);
  const [over, setOver] = useState(overlap);
  const set = (p: Partial<TableFloat>) => setF((s) => ({ ...s, ...p }));
  const axis = (
    title: string,
    testId: string,
    choices: readonly string[],
    align: string | null,
    at: number,
    anchor: string,
    onAlign: (a: string | null) => void,
    onAt: (n: number) => void,
    onAnchor: (a: 'margin' | 'page' | 'text') => void,
    anchors: string,
  ) => (
    <DialogGroup title={t(title)}>
      <div className={own.columns} style={{ gap: 10, alignItems: 'flex-end' }}>
        <DialogField text={t('dlg.table.position')} above>
          <select
            data-testid={`${testId}-align`}
            style={{ width: 96 }}
            value={align ?? ''}
            onChange={(e) => onAlign(e.target.value || null)}
          >
            <option value="">{t('dlg.table.absolute')}</option>
            {choices.map((c) => (
              <option key={c} value={c}>
                {t(`dlg.table.places.${c}`)}
              </option>
            ))}
          </select>
        </DialogField>
        <Spin
          testId={`${testId}-at`}
          label={t(title)}
          unit={unit}
          min={-31680}
          disabled={align !== null}
          value={align === null ? at : null}
          onChange={onAt}
        />
        <DialogField text={t('dlg.table.relativeTo')} above>
          <select
            data-testid={`${testId}-anchor`}
            style={{ width: 100 }}
            value={anchor}
            onChange={(e) => onAnchor(e.target.value as 'margin' | 'page' | 'text')}
          >
            {(['margin', 'page', 'text'] as const).map((a) => (
              <option key={a} value={a}>
                {t(`dlg.table.anchors.${a === 'text' ? anchors : a}`)}
              </option>
            ))}
          </select>
        </DialogField>
      </div>
    </DialogGroup>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.table.positioningTitle')}
      testId="table-positioning"
      width={380}
      dense
      footer={
        <DialogButtons
          testId="table-positioning-ok"
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
          onCancel={onClose}
          onOk={() => {
            onOk(f, over);
            onClose();
          }}
        />
      }
    >
      {axis(
        'dlg.table.horizontal',
        'tp-x',
        H_ALIGNS,
        f.x_align,
        f.x,
        f.horz_anchor ?? 'text',
        (x_align) => set({ x_align }),
        (x) => set({ x }),
        (horz_anchor) => set({ horz_anchor }),
        'column',
      )}
      {axis(
        'dlg.table.vertical',
        'tp-y',
        V_POS,
        f.y_align,
        f.y,
        f.vert_anchor ?? 'text',
        (y_align) => set({ y_align }),
        (y) => set({ y }),
        (vert_anchor) => set({ vert_anchor }),
        'paragraph',
      )}
      <DialogGroup title={t('dlg.table.distance')}>
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
            gap: '2px 8px',
          }}
        >
          {SIDES.map((k) => {
            const field = `${k}_from_text` as const;
            return (
              <DialogField key={k} text={t(`dlg.borders.space.${k}`)} width={52}>
                <Spin
                  testId={`tp-from-${k}`}
                  unit={unit}
                  value={f[field]}
                  onChange={(n) => set({ [field]: n })}
                />
              </DialogField>
            );
          })}
        </div>
      </DialogGroup>
      <DialogCheck
        text={t('dlg.table.overlap')}
        testId="tp-overlap"
        checked={over}
        onChange={setOver}
      />
    </Dialog>
  );
}
