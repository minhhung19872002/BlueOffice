/**
 * Controls of the Page Layout tab that show the sheet's print settings: Scale to Fit (pages
 * across / down, scale) and Sheet Options (gridlines / headings on screen and paper). ECMA-376 Part 1,
 * §18.3.1.63 pageSetup (fitToWidth, fitToHeight, scale), §18.3.1.70 printOptions.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { PageSetupInfo, SheetCommand, SheetHost } from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './SheetEditor.module.css';

interface Props {
  host: SheetHost;
  sheet: number;
  /** Changes after every edit of the workbook: the settings are read again. */
  revision: number;
  exec: (cmd: SheetCommand) => Promise<unknown>;
}

export function usePageSetup({ host, sheet, revision }: Omit<Props, 'exec'>): PageSetupInfo | null {
  const [info, setInfo] = useState<PageSetupInfo | null>(null);
  useEffect(() => {
    let live = true;
    host
      .exec<PageSetupInfo>({ cmd: 'pageSetup', sheet })
      .then((p) => {
        if (live) setInfo(p);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host, sheet, revision]);
  return info;
}

/** Pages offered for the width and height (0: no limit, "Automatic"). */
const PAGES = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

export function ScaleToFit(props: Props) {
  const { t } = useTranslation();
  const { sheet, exec } = props;
  const info = usePageSetup(props);
  const [typed, setTyped] = useState<string | null>(null);
  const fit = info?.fit ?? [0, 0];
  const setFit = (next: [number, number]) =>
    void exec({ cmd: 'setPageSetup', sheet, fit: next[0] || next[1] ? next : null });
  const pages = (axis: 0 | 1, id: string) => (
    <label className={styles.pageRow}>
      <Icon name={axis === 0 ? 'sheet.page.fitWidth' : 'sheet.page.fitHeight'} size={16} />
      <span>{t(axis === 0 ? 'sheetRibbon.pageWidth' : 'sheetRibbon.pageHeight')}</span>
      <select
        className={styles.ribbonBox}
        data-testid={id}
        disabled={!info}
        value={fit[axis]}
        onChange={(e) => {
          const n = Number(e.target.value);
          setFit(axis === 0 ? [n, fit[1]] : [fit[0], n]);
        }}
      >
        {(PAGES.includes(fit[axis]) ? PAGES : [...PAGES, fit[axis]]).map((n) => (
          <option key={n} value={n}>
            {n === 0 ? t('sheetRibbon.automatic') : t('sheetRibbon.pages', { n })}
          </option>
        ))}
      </select>
    </label>
  );
  const applyScale = () => {
    const n = Math.round(Number(typed));
    if (typed !== null && n >= 10 && n <= 400 && n !== info?.scale)
      void exec({ cmd: 'setPageSetup', sheet, scale: n });
    setTyped(null);
  };
  return (
    <div className={styles.pageControls}>
      {pages(0, 'page-fit-width')}
      {pages(1, 'page-fit-height')}
      <label className={styles.pageRow}>
        <Icon name="sheet.page.scale" size={16} />
        <span>{t('sheetRibbon.scale')}</span>
        <input
          className={styles.ribbonBox}
          data-testid="page-scale"
          type="number"
          min={10}
          max={400}
          step={5}
          // Fitting to pages decides the scale.
          disabled={!info || !!info.fit}
          value={typed ?? info?.scale ?? 100}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={applyScale}
          onKeyDown={(e) => {
            if (e.key === 'Enter') applyScale();
            else if (e.key === 'Escape') setTyped(null);
          }}
        />
        <span>%</span>
      </label>
    </div>
  );
}

/** Gridlines and Headings, each with a View and a Print box (§18.3.1.87 sheetView, §18.3.1.70). */
export function SheetOptions(props: Props & { view: { gridlines: boolean; headings: boolean } }) {
  const { t } = useTranslation();
  const { sheet, exec, view } = props;
  const info = usePageSetup(props);
  const column = (what: 'gridlines' | 'headings', printed: boolean) => {
    const title = t(`sheetRibbon.cmd.view.${what}`);
    const box = (id: 'view' | 'print', checked: boolean, change: (on: boolean) => void) => (
      <label className={styles.pageRow}>
        <input
          type="checkbox"
          data-testid={`page-${id}-${what}`}
          aria-label={`${title}: ${t(`sheetRibbon.${id}`)}`}
          disabled={!info}
          checked={checked}
          onChange={(e) => change(e.target.checked)}
        />
        <span>{t(`sheetRibbon.${id}`)}</span>
      </label>
    );
    return (
      <fieldset>
        <legend>{title}</legend>
        {box('view', view[what], (on) => void exec({ cmd: 'setSheetView', sheet, [what]: on }))}
        {box(
          'print',
          printed,
          (on) =>
            void exec({
              cmd: 'setPageSetup',
              sheet,
              ...(what === 'gridlines' ? { gridLines: on } : { headings: on }),
            }),
        )}
      </fieldset>
    );
  };
  return (
    <div className={styles.optionColumns}>
      {column('gridlines', info?.gridLines ?? false)}
      {column('headings', info?.extra.headings ?? false)}
    </div>
  );
}
