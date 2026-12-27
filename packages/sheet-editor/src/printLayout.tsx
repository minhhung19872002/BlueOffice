/**
 * Orientation, paper, margins and scaling on the Print page: they change the page setup of the
 * sheet itself, one undo step each. ECMA-376 Part 1, §18.3.1.63 pageSetup, §18.3.1.62 pageMargins.
 */
import {
  PageTiles,
  PrintPicture,
  PrintTile,
  type MarginSide,
  type PageMargins,
} from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import type { PageSetupInfo, SheetCommand, SheetHost } from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import { usePageSetup } from './pageControls';
import { MARGIN_PRESETS, PAPER_PRESETS } from './ribbonTabs';

/** Pages across and down of each way to scale (0: as many as it takes). */
const FITS: Readonly<Record<string, [number, number] | null>> = {
  none: null,
  sheet: [1, 1],
  columns: [1, 0],
  rows: [0, 1],
};
const FIT_PICTURES: Readonly<Record<string, 'actual' | 'fitSheet' | 'fitWidth' | 'fitHeight'>> = {
  none: 'actual',
  sheet: 'fitSheet',
  columns: 'fitWidth',
  rows: 'fitHeight',
};

/** The papers of the Size menu in points. */
const SIZES: Readonly<Record<string, [number, number]>> = {
  sizeA4: [595.3, 841.9],
  sizeA3: [841.9, 1190.6],
  sizeA5: [419.5, 595.3],
  sizeLetter: [612, 792],
  sizeLegal: [612, 1008],
};

const same = (a: readonly number[] | null, b: readonly number[] | null) =>
  a === b || (!!a && !!b && a.length === b.length && a.every((n, i) => Math.abs(n - b[i]!) < 1e-6));

/** Left, right, top, bottom in inches → top, bottom, left, right in points. */
const turned = ([l, r, t, b]: readonly number[]): [number, number, number, number] => [
  t! * 72,
  b! * 72,
  l! * 72,
  r! * 72,
];

/** The margins of `sheet` in points, for the lines over the preview. */
export function useSheetMargins(
  host: SheetHost | null,
  sheet: number,
  revision: number,
  open: boolean,
  exec: (cmd: SheetCommand) => Promise<unknown>,
): PageMargins | undefined {
  const [read, setRead] = useState<PageSetupInfo | null>(null);
  useEffect(() => {
    if (!host || !open) return undefined;
    let live = true;
    host.exec<PageSetupInfo>({ cmd: 'pageSetup', sheet }).then(
      (v) => live && setRead(v),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [host, sheet, revision, open]);
  if (!read?.margins) return undefined;
  const [left, right, top, bottom] = read.margins;
  const [header, footer] = read.extra.hfMargins;
  const inches = { left, right, top, bottom, header, footer };
  return {
    values: Object.fromEntries(Object.entries(inches).map(([k, v]) => [k, v * 72])),
    onChange: (side: MarginSide, points: number) => {
      const m = { ...inches, [side]: Math.round((points / 72) * 100) / 100 };
      void exec({
        cmd: 'setPageSetup',
        sheet,
        ...(side === 'header' || side === 'footer'
          ? { hfMargins: [m.header, m.footer] }
          : { margins: [m.left, m.right, m.top, m.bottom] }),
      });
    },
  };
}

export function PrintLayout({
  host,
  sheet,
  revision,
  exec,
  onMore,
}: {
  host: SheetHost;
  sheet: number;
  revision: number;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  /** Opens the page setup dialog. */
  onMore: () => void;
}) {
  const { t } = useTranslation();
  const info = usePageSetup({ host, sheet, revision });
  if (!info) return null;
  const change = (part: object) =>
    void exec({ cmd: 'setPageSetup', sheet, ...part } as SheetCommand);
  const papers = Object.entries(PAPER_PRESETS);
  const margins = Object.entries(MARGIN_PRESETS);
  const fit =
    info.scale !== 100 && !info.fit
      ? undefined
      : Object.keys(FITS).find((k) => same(FITS[k] ?? null, info.fit));
  const [wide, tall] = info.fit ?? [0, 0];
  return (
    <>
      <PageTiles
        landscape={info.orientation === 'landscape'}
        onLandscape={(on) => change({ orientation: on ? 'landscape' : 'portrait' })}
        papers={papers.map(([id]) => ({
          id,
          label: t(`sheetRibbon.cmd.page.${id}`).replace(/\s*\(.*\)$/, ''),
          size: SIZES[id] ?? [0, 0],
        }))}
        paper={
          papers.find(([, n]) => n === info.paperSize)?.[0] ?? {
            label: t('sheetEditor.printLayout.other'),
          }
        }
        onPaper={(id) => change({ paperSize: PAPER_PRESETS[id] })}
        margins={margins.map(([id, m]) => ({
          id,
          label: t(`sheetRibbon.cmd.page.${id}`),
          margins: turned(m),
        }))}
        margin={margins.find(([, m]) => same(m, info.margins))?.[0] ?? turned(info.margins)}
        onMargin={(id) => change({ margins: MARGIN_PRESETS[id] })}
        onMore={onMore}
      />
      <PrintTile
        id="fit"
        label={t('sheetEditor.printLayout.scaling')}
        value={fit ?? ''}
        choices={Object.keys(FITS).map((k) => ({
          value: k,
          label: t(`sheetEditor.printLayout.fit.${k}`),
          detail: t(`print.layout.fitDetail.${k}`),
          icon: <PrintPicture of={FIT_PICTURES[k]!} />,
        }))}
        other={{
          label: t('sheetEditor.printLayout.other'),
          detail: info.fit
            ? t('print.layout.otherFit', { wide: wide || '–', tall: tall || '–' })
            : t('print.layout.otherScale', { scale: info.scale }),
          icon: <PrintPicture of="fitSheet" />,
        }}
        onChange={(k) => change(k === 'none' ? { fit: null, scale: 100 } : { fit: FITS[k] })}
        more={{ label: t('print.layout.moreScaling'), onSelect: onMore }}
      />
    </>
  );
}
