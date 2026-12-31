/**
 * The Format tab of a selected chart, grouped as in the desktop spreadsheet: which element is
 * formatted, shapes, looks of areas, lines and text, alt text, order and size. The looks are
 * those of the slides.
 */
import { PictureSize, chartElementIds, chartElementName } from '@blueoffice/editor';
import type { ChartElementsInfo, ChartElementsPatch, SheetCommand } from '@blueoffice/platform';
import { chartResets, chartStyleGroups, type PaletteLoader } from '@blueoffice/slide-editor/shapes';
import { Icon, type RibbonTab } from '@blueoffice/ui';
import { useMemo } from 'react';
import { arrangeItems, ribbonButtons, type RibbonTools } from './ribbonTabs';
import { shapesDrop } from './shapeTabs';
import styles from './SheetEditor.module.css';

export interface ChartFormatDeps extends RibbonTools {
  /** `t` as the names of the chart elements take it. */
  tr: Parameters<typeof chartElementName>[2];
  language: string;
  sheet: number;
  chart: number;
  /** `null`: a chart without element options. */
  elements: ChartElementsInfo | null;
  /** The element picked in Current Selection. */
  element: string;
  onElement: (id: string) => void;
  paneOpen: boolean;
  palette: PaletteLoader;
  /** Box of the chart in points. */
  box: { w: number; h: number } | null;
  apply: (patch: ChartElementsPatch) => void;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  focusGrid: () => void;
}

export function chartFormatTab(d: ChartFormatDeps): RibbonTab {
  const { t, elements, element, box } = d;
  const b = ribbonButtons(d);
  const ids = elements ? chartElementIds(elements) : [];
  return {
    id: 'chartFormat',
    context: 'chart',
    label: t('slideObject.format'),
    groups: [
      {
        id: 'chartSelection',
        label: t('slideObject.currentSelection'),
        threeRows: true,
        smallColumns: true,
        items: [
          {
            id: 'chart.element',
            label: t('slideObject.chartElement'),
            size: 'small',
            onSelect: () => undefined,
            render: (
              <select
                className={styles.ribbonBox}
                aria-label={t('slideObject.chartElement')}
                data-testid="chart-element-box"
                disabled={!elements}
                value={ids.includes(element) ? element : 'chartArea'}
                onChange={(e) => d.onElement(e.target.value)}
              >
                {elements &&
                  ids.map((id) => (
                    <option key={id} value={id}>
                      {chartElementName(id, elements, d.tr)}
                    </option>
                  ))}
              </select>
            ),
          },
          b.named('chart.format', {
            label: t('slideObject.formatSelection'),
            iconName: 'sheet.chart.format',
            checked: d.paneOpen,
          }),
          {
            id: 'chart.reset',
            label: t('slideObject.resetStyle'),
            icon: <Icon name="slide.reset" size={16} />,
            size: 'small',
            labelled: true,
            enabled: !!elements && chartResets(element),
            onSelect: () => d.apply({ reset: element }),
          },
        ],
      },
      {
        id: 'chartShapes',
        label: t('slideObject.insertShapes'),
        items: [shapesDrop(d, 'large')],
      },
      ...chartStyleGroups({ t, elements, palette: d.palette, apply: d.apply }, element),
      b.group('chartAccessibility', [
        b.big('chart.altText', {
          icon: <Icon name="doc.altText" size={32} />,
          iconName: 'doc.altText',
        }),
      ]),
      { ...b.group('arrange', arrangeItems(b)), threeRows: true, smallColumns: true },
      {
        id: 'chartSize',
        label: t('pictureTools.groupSize'),
        items: [
          {
            id: 'chart.size',
            label: t('pictureTools.groupSize'),
            onSelect: () => undefined,
            enabled: !!box,
            render: (
              <div onKeyDown={(e) => e.key === 'Enter' && d.focusGrid()}>
                <PictureSize
                  size={box ? { width: box.w, height: box.h } : null}
                  language={d.language}
                  free
                  onResize={(width, height) => {
                    if (!box || (width === box.w && height === box.h)) return;
                    void d.exec({
                      cmd: 'moveChartBy',
                      sheet: d.sheet,
                      index: d.chart,
                      by: [0, 0],
                      size: [width - box.w, height - box.h],
                    });
                  }}
                />
              </div>
            ),
          },
        ],
      },
    ],
  };
}

/** The tab for the selected chart (`null`: none is selected), made anew only when it changes. */
export function useChartFormatTab(
  d: Omit<ChartFormatDeps, 'chart'> & { chart: number | null },
): RibbonTab | null {
  const { t, tr, item, language, sheet, chart, elements, element, onElement } = d;
  const { paneOpen, palette, box, apply, exec, focusGrid } = d;
  return useMemo(
    () =>
      chart === null
        ? null
        : chartFormatTab({
            t,
            tr,
            item,
            language,
            sheet,
            chart,
            elements,
            element,
            onElement,
            paneOpen,
            palette,
            box,
            apply,
            exec,
            focusGrid,
          }),
    [
      t,
      tr,
      item,
      language,
      sheet,
      chart,
      elements,
      element,
      onElement,
      paneOpen,
      palette,
      box,
      apply,
      exec,
      focusGrid,
    ],
  );
}
