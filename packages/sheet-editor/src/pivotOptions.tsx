/** PivotTable Options, Show Report Filter Pages and the name of the report on the ribbon. */
import { useTranslation } from '@blueoffice/i18n';
import type { PivotInfo, PivotLabels, PivotOptions, SheetHost } from '@blueoffice/platform';
import { Dialog, DialogButtons, DialogField, DialogGroup, DialogTabs } from '@blueoffice/ui';
import { useState } from 'react';
import { areasOf } from './pivot-dialogs';
import { detailFields } from './pivotCommands';
import styles from './SheetEditor.module.css';

type Tab = 'layout' | 'totals' | 'display' | 'print' | 'alt';

/** The switches of each page: option, text. */
const SWITCHES = {
  format: [
    ['autofit', 'optAutofit'],
    ['preserveFormatting', 'optPreserve'],
  ],
  filters: [
    ['subtotalHiddenItems', 'optSubHidden'],
    ['multipleFieldFilters', 'optMultiFilters'],
  ],
  sorting: [['customListSort', 'optCustomLists']],
  display: [
    ['showDrill', 'optDrill'],
    ['showDataTips', 'optTips'],
    ['showHeaders', 'optHeaders'],
    ['gridDropZones', 'optClassic'],
  ],
  print: [
    ['printDrill', 'optPrintDrill'],
    ['itemPrintTitles', 'optItemTitles'],
    ['fieldPrintTitles', 'optFieldTitles'],
  ],
} as const satisfies Record<string, readonly (readonly [keyof PivotOptions, string])[]>;

interface Props {
  host: SheetHost;
  sheet: number;
  pivot: PivotInfo;
  labels: PivotLabels;
  onClose: () => void;
  onDone: () => Promise<void>;
}

export function PivotOptionsDialog({ host, sheet, pivot: p, labels, onClose, onDone }: Props) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>('layout');
  const [name, setName] = useState(p.name);
  const [o, setO] = useState<PivotOptions>(p.options!);
  const [rows, setRows] = useState(p.rowGrandTotals);
  const [cols, setCols] = useState(p.colGrandTotals);
  const [error, setError] = useState('');
  const text = (key: string) => t(`sheetPvt.${key}`);
  const change = (part: Partial<PivotOptions>) => setO({ ...o, ...part });

  const ok = async () => {
    try {
      await host.exec({
        cmd: 'pivotUpdate',
        sheet,
        index: p.index,
        labels,
        ...areasOf(p),
        ...(name.trim() && name.trim() !== p.name ? { name: name.trim() } : {}),
        rowGrandTotals: rows,
        colGrandTotals: cols,
        options: o,
      });
      await onDone();
      onClose();
    } catch (e) {
      setError(
        String(e).includes('already exists')
          ? t('sheetEditor.pivot.nameTaken')
          : e instanceof Error
            ? e.message
            : String(e),
      );
    }
  };
  const check = (label: string, on: boolean, set: (on: boolean) => void, testId: string) => (
    <label key={testId} className={styles.check}>
      <input
        type="checkbox"
        data-testid={testId}
        checked={on}
        onChange={(e) => set(e.target.checked)}
      />
      {label}
    </label>
  );
  const switches = (group: keyof typeof SWITCHES) =>
    SWITCHES[group].map(([key, label]) =>
      check(text(label), o[key], (on) => change({ [key]: on }), `pivot-opt-${key}`),
    );
  const count = (key: 'indent' | 'pageWrap', label: string, max: number) => (
    <DialogField text={text(label)}>
      <input
        type="number"
        min={0}
        max={max}
        data-testid={`pivot-opt-${key}`}
        value={o[key]}
        onChange={(e) =>
          change({ [key]: Math.min(max, Math.max(0, Math.floor(Number(e.target.value)) || 0)) })
        }
      />
    </DialogField>
  );
  /** A switch with the text that then stands in the cells. */
  const caption = (
    on: 'showError' | 'showMissing',
    value: 'errorCaption' | 'missingCaption',
    label: string,
  ) => (
    <div className={styles.row}>
      {check(text(label), o[on], (v) => change({ [on]: v }), `pivot-opt-${on}`)}
      <input
        type="text"
        aria-label={text(label)}
        data-testid={`pivot-opt-${value}`}
        disabled={!o[on]}
        value={o[value]}
        onChange={(e) => change({ [value]: e.target.value })}
      />
    </div>
  );

  return (
    <Dialog
      open
      width={520}
      onOpenChange={(v) => !v && onClose()}
      title={text('optTitle')}
      testId="pivot-options-dialog"
      footer={<DialogButtons testId="pivot-options-ok" onOk={() => void ok()} onCancel={onClose} />}
    >
      <DialogField text={text('optName')}>
        <input
          type="text"
          data-testid="pivot-opt-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
      </DialogField>
      <DialogTabs<Tab>
        label={text('optTitle')}
        testId="pivot-options-tab"
        value={tab}
        onChange={setTab}
        tabs={[
          { id: 'layout', label: text('optLayoutTab') },
          { id: 'totals', label: text('optTotalsTab') },
          { id: 'display', label: text('optDisplayTab') },
          { id: 'print', label: text('optPrintingTab') },
          { id: 'alt', label: text('optAltTab') },
        ]}
      />
      <div className={styles.form} role="tabpanel">
        {tab === 'layout' && (
          <>
            <DialogGroup title={text('optLayout')}>
              {check(
                text('optMerge'),
                o.mergeItem,
                (v) => change({ mergeItem: v }),
                'pivot-opt-mergeItem',
              )}
              {count('indent', 'optIndent', 127)}
              <DialogField text={text('optPageOrder')}>
                <select
                  data-testid="pivot-opt-pageOrder"
                  value={o.pageOverThenDown ? 'over' : 'down'}
                  onChange={(e) => change({ pageOverThenDown: e.target.value === 'over' })}
                >
                  <option value="down">{text('optDownOver')}</option>
                  <option value="over">{text('optOverDown')}</option>
                </select>
              </DialogField>
              {count('pageWrap', 'optWrap', 255)}
            </DialogGroup>
            <DialogGroup title={text('optFormat')}>
              {caption('showError', 'errorCaption', 'optErrors')}
              {caption('showMissing', 'missingCaption', 'optEmpty')}
              {switches('format')}
            </DialogGroup>
          </>
        )}
        {tab === 'totals' && (
          <>
            <DialogGroup title={text('optGrand')}>
              {check(text('optGrandRows'), rows, setRows, 'pivot-row-grand-totals')}
              {check(text('optGrandCols'), cols, setCols, 'pivot-col-grand-totals')}
            </DialogGroup>
            <DialogGroup title={text('optFilters')}>{switches('filters')}</DialogGroup>
            <DialogGroup title={text('optSorting')}>{switches('sorting')}</DialogGroup>
          </>
        )}
        {tab === 'display' && (
          <>
            <DialogGroup title={text('optDisplay')}>{switches('display')}</DialogGroup>
            <DialogGroup title={text('optFieldList')}>
              {([true, false] as const).map((asc) => (
                <label key={String(asc)} className={styles.check}>
                  <input
                    type="radio"
                    name="pivot-field-order"
                    checked={o.fieldListSortAscending === asc}
                    onChange={() => change({ fieldListSortAscending: asc })}
                  />
                  {text(asc ? 'optSortAZ' : 'optSortSource')}
                </label>
              ))}
            </DialogGroup>
          </>
        )}
        {tab === 'print' && <DialogGroup title={text('optPrint')}>{switches('print')}</DialogGroup>}
        {tab === 'alt' && (
          <>
            <DialogField text={text('optAltTitle')} above>
              <input
                type="text"
                data-testid="pivot-opt-altText"
                value={o.altText}
                onChange={(e) => change({ altText: e.target.value })}
              />
            </DialogField>
            <DialogField text={text('optAltDesc')} above>
              <textarea
                rows={5}
                data-testid="pivot-opt-altTextSummary"
                value={o.altTextSummary}
                onChange={(e) => change({ altTextSummary: e.target.value })}
              />
            </DialogField>
            <p>{text('optAltNote')}</p>
          </>
        )}
        {error && (
          <p role="alert" className={styles.error}>
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** A list of fields to pick one from. */
function FieldPick({
  pivot: p,
  fields,
  title,
  label,
  testId,
  run,
  onClose,
  onDone,
}: {
  pivot: PivotInfo;
  fields: number[];
  title: string;
  label: string;
  testId: string;
  run: (field: number) => Promise<unknown>;
  onClose: () => void;
  onDone: () => Promise<void>;
}) {
  const [field, setField] = useState(fields[0] ?? 0);
  const [error, setError] = useState('');
  const ok = async () => {
    try {
      await run(field);
      await onDone();
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <Dialog
      open
      dense
      width={360}
      onOpenChange={(v) => !v && onClose()}
      title={title}
      testId={`${testId}-dialog`}
      footer={<DialogButtons testId={`${testId}-ok`} onOk={() => void ok()} onCancel={onClose} />}
    >
      <DialogField text={label} above>
        <select
          size={Math.max(4, Math.min(8, fields.length))}
          data-autofocus
          data-testid={`${testId}-field`}
          value={field}
          onChange={(e) => setField(Number(e.target.value))}
          onDoubleClick={() => void ok()}
        >
          {fields.map((f) => (
            <option key={f} value={f}>
              {p.fields[f]?.name}
            </option>
          ))}
        </select>
      </DialogField>
      {error && (
        <p role="alert" className={styles.error}>
          {error}
        </p>
      )}
    </Dialog>
  );
}

/** Expand Field on the innermost field: the field that gives its items details. */
export function PivotDetailDialog({
  host,
  sheet,
  pivot: p,
  labels,
  axis,
  onClose,
  onDone,
}: Props & { axis: 'rows' | 'cols' }) {
  const { t } = useTranslation();
  return (
    <FieldPick
      pivot={p}
      fields={detailFields(p)}
      title={t('sheetPvt.detailTitle')}
      label={t('sheetPvt.detailOf')}
      testId="pivot-detail"
      run={(field) => {
        const areas = areasOf(p);
        return host.exec({
          cmd: 'pivotUpdate',
          sheet,
          index: p.index,
          labels,
          ...areas,
          filters: areas.filters.filter((f) => f.field !== field),
          [axis]: [...areas[axis], field],
        });
      }}
      onClose={onClose}
      onDone={onDone}
    />
  );
}

/** Show Report Filter Pages: the report filter whose items get a sheet each. */
export function PivotPagesDialog({ host, sheet, pivot: p, labels, onClose, onDone }: Props) {
  const { t } = useTranslation();
  return (
    <FieldPick
      pivot={p}
      fields={p.filters.map((f) => f.field)}
      title={t('sheetRibbon.cmd.pivot.showPages')}
      label={t('sheetEditor.pivot.pagesOf')}
      testId="pivot-pages"
      run={(field) => host.exec({ cmd: 'pivotShowPages', sheet, index: p.index, field, labels })}
      onClose={onClose}
      onDone={onDone}
    />
  );
}
