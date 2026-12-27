/**
 * Orientation, paper, margins and scaling on the Print page: they change the page setup of the
 * sheet itself, one undo step each. ECMA-376 Part 1, §18.3.1.63 pageSetup, §18.3.1.62 pageMargins.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { usePageSetup } from './pageControls';
import { MARGIN_PRESETS, PAPER_PRESETS } from './ribbonTabs';

/** Pages across and down of each way to scale (0: as many as it takes). */
const FITS: Readonly<Record<string, [number, number] | null>> = {
  none: null,
  sheet: [1, 1],
  columns: [1, 0],
  rows: [0, 1],
};
const OTHER = 'other';

const same = (a: readonly number[] | null, b: readonly number[] | null) =>
  a === b || (!!a && !!b && a.length === b.length && a.every((n, i) => Math.abs(n - b[i]!) < 1e-6));

export function PrintLayout({
  host,
  sheet,
  revision,
  exec,
  className,
}: {
  host: SheetHost;
  sheet: number;
  revision: number;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  className?: string;
}) {
  const { t } = useTranslation();
  const info = usePageSetup({ host, sheet, revision });
  if (!info) return null;
  const change = (part: object) =>
    void exec({ cmd: 'setPageSetup', sheet, ...part } as SheetCommand);
  const row = (
    id: string,
    label: string,
    value: string,
    options: [string, string][],
    pick: (v: string) => void,
  ) => (
    <label className={className}>
      <span>{label}</span>
      <select data-testid={`print-${id}`} value={value} onChange={(e) => pick(e.target.value)}>
        {options.map(([v, text]) => (
          <option key={v} value={v}>
            {text}
          </option>
        ))}
        {/* What the page setup dialog set, beyond these choices. */}
        {value === OTHER && <option value={OTHER}>{t('sheetEditor.printLayout.other')}</option>}
      </select>
    </label>
  );
  const papers = Object.entries(PAPER_PRESETS);
  const margins = Object.entries(MARGIN_PRESETS);
  const fit =
    info.scale !== 100 && !info.fit
      ? undefined
      : Object.keys(FITS).find((k) => same(FITS[k] ?? null, info.fit));
  return (
    <>
      {row(
        'orientation',
        t('sheetRibbon.cmd.page.orientation'),
        info.orientation,
        (['portrait', 'landscape'] as const).map((o) => [o, t(`sheetRibbon.cmd.page.${o}`)]),
        (orientation) => change({ orientation }),
      )}
      {row(
        'paper-size',
        t('sheetEditor.page.paper'),
        papers.find(([, n]) => n === info.paperSize)?.[0] ?? OTHER,
        papers.map(([id]) => [id, t(`sheetRibbon.cmd.page.${id}`)]),
        (id) => id !== OTHER && change({ paperSize: PAPER_PRESETS[id] }),
      )}
      {row(
        'margins',
        t('sheetRibbon.cmd.page.margins'),
        margins.find(([, m]) => same(m, info.margins))?.[0] ?? OTHER,
        margins.map(([id]) => [id, t(`sheetRibbon.cmd.page.${id}`)]),
        (id) => id !== OTHER && change({ margins: MARGIN_PRESETS[id] }),
      )}
      {row(
        'fit',
        t('sheetEditor.printLayout.scaling'),
        fit ?? OTHER,
        Object.keys(FITS).map((k) => [k, t(`sheetEditor.printLayout.fit.${k}`)]),
        (k) => k !== OTHER && change(k === 'none' ? { fit: null, scale: 100 } : { fit: FITS[k] }),
      )}
    </>
  );
}
