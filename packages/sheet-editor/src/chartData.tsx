/**
 * Chart Design › Data and Location: Select Data (chart data range, series, category labels)
 * and Move Chart, over the engine commands `chartData`, `setChartData` and `moveChartTo`.
 */
import {
  SelectDataDialog as SelectData,
  chartSourceOf,
  type ChartDataDraft,
  type ChartDataInfo,
} from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useCallback, useState } from 'react';
import styles from './SheetEditor.module.css';
import cstyles from './chartData.module.css';

export { draftOf, type ChartDataInfo } from '@blueoffice/editor';

/** The command that gives chart `index` the data of the draft. */
export function chartDataCommand(
  sheet: number,
  index: number,
  d: ChartDataDraft,
  /** Category labels when the dialog opened. */
  labels: string,
): SheetCommand {
  return { cmd: 'setChartData', sheet, index, ...chartSourceOf(d, labels) };
}

function Buttons({
  onCancel,
  onOk,
  testId,
}: {
  onCancel: () => void;
  onOk: () => void;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <>
      <button type="button" className={styles.btn} onClick={onCancel}>
        {t('sheetEditor.dlg.cancel')}
      </button>
      <button type="button" className={styles.btnPrimary} data-testid={testId} onClick={onOk}>
        {t('sheetEditor.dlg.ok')}
      </button>
    </>
  );
}

/** The shared Select Data dialog over a chart of a sheet. */
export function SelectDataDialog({
  host,
  sheet,
  index,
  exec,
  onClose,
}: {
  host: SheetHost;
  sheet: number;
  index: number;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  onClose: () => void;
}) {
  const load = useCallback(
    (range?: string, byRow?: boolean) =>
      host.exec<ChartDataInfo>({
        cmd: 'chartData',
        sheet,
        index,
        ...(range === undefined ? {} : { range }),
        ...(byRow === undefined ? {} : { byRow }),
      }),
    [host, sheet, index],
  );
  return (
    <SelectData
      load={load}
      apply={async (choice) =>
        (await exec({ cmd: 'setChartData', sheet, index, ...choice })) !== null
      }
      onClose={onClose}
    />
  );
}

/** The first free name `<base>1`, `<base>2`, … among the sheets. */
export function freeSheetName(base: string, names: readonly string[]): string {
  const taken = new Set(names.map((n) => n.toLowerCase()));
  let n = 1;
  while (taken.has(`${base}${n}`.toLowerCase())) n += 1;
  return `${base}${n}`;
}

export function MoveChartDialog({
  sheets,
  sheet,
  index,
  exec,
  onMoved,
  onClose,
}: {
  /** The sheets of the workbook a chart can go to. */
  sheets: { index: number; name: string }[];
  sheet: number;
  index: number;
  exec: (cmd: SheetCommand) => Promise<{ sheet: number; index: number } | null>;
  onMoved: (to: { sheet: number; index: number }) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [own, setOwn] = useState(false);
  const [name, setName] = useState(() =>
    freeSheetName(
      t('chartSource.sheetName'),
      sheets.map((s) => s.name),
    ),
  );
  const [to, setTo] = useState(sheet);
  const [error, setError] = useState<string | null>(null);
  const ok = async () => {
    const done = await exec({
      cmd: 'moveChartTo',
      sheet,
      index,
      ...(own ? { newSheet: name.trim() } : { to }),
    });
    if (!done) {
      setError(t(own ? 'chartSource.badName' : 'chartSource.notMoved'));
      return;
    }
    onClose();
    onMoved(done);
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('chartSource.moveTitle')}
      testId="chart-move"
      width={400}
      footer={<Buttons onCancel={onClose} onOk={() => void ok()} testId="chart-move-ok" />}
    >
      <fieldset className={cstyles.where}>
        <legend>{t('chartSource.where')}</legend>
        <label>
          <input
            type="radio"
            name="chart-move"
            data-testid="chart-move-new"
            checked={own}
            onChange={() => setOwn(true)}
          />
          {t('chartSource.newSheet')}
        </label>
        <input
          aria-label={t('chartSource.newSheet')}
          data-testid="chart-move-name"
          value={name}
          onFocus={() => setOwn(true)}
          onChange={(e) => setName(e.target.value)}
        />
        <label>
          <input
            type="radio"
            name="chart-move"
            data-testid="chart-move-in"
            checked={!own}
            onChange={() => setOwn(false)}
          />
          {t('chartSource.objectIn')}
        </label>
        <select
          aria-label={t('chartSource.objectIn')}
          data-testid="chart-move-sheet"
          value={String(to)}
          onFocus={() => setOwn(false)}
          onChange={(e) => setTo(Number(e.target.value))}
        >
          {sheets.map((s) => (
            <option key={s.index} value={String(s.index)}>
              {s.name}
            </option>
          ))}
        </select>
      </fieldset>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
    </Dialog>
  );
}
