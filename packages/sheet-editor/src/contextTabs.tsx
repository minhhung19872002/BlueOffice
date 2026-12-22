/**
 * Contextual ribbon tabs of BlueSheet: PivotTable Analyze, PivotTable Design and Table Design,
 * grouped like the desktop spreadsheet (black-box measurement of a 1600 px wide window at
 * 125 %). Every button runs a registry command.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { PivotInfo, SheetCommand, TableInfo, TableStyleEntry } from '@blueoffice/platform';
import type { RibbonItem, RibbonTab } from '@blueoffice/ui';
import { useState } from 'react';
import { styleLabel } from './pivot-dialogs';
import styles from './SheetEditor.module.css';
import { ribbonButtons, type RibbonTools } from './ribbonTabs';
import { TableStyleGallery } from './tableDesign';

/** Switches of the PivotTable Style Options group (§18.10.1.74 pivotTableStyleInfo). */
export const PIVOT_STYLE_OPTIONS = [
  'rowHeaders',
  'colHeaders',
  'rowStripes',
  'colStripes',
] as const;

export function pivotTabs(
  tools: RibbonTools,
  deps: {
    pivot: PivotInfo | null;
    /** Built-in style names. */
    styles: readonly string[];
    run: (id: string) => void;
  },
): RibbonTab[] {
  const { t } = tools;
  const b = ribbonButtons(tools);
  const current = deps.pivot?.style?.name;
  return [
    {
      id: 'pivot',
      context: 'pivot',
      label: t('sheetEditor.pivot.tab'),
      groups: [
        b.group('pivotTable', [b.big('pivot.options')]),
        b.group('pivotField', [b.big('pivot.fieldSettings'), b.big('pivot.showDetails')]),
        b.group('pivotGroup', [b.named('pivot.groupSelection'), b.named('pivot.ungroupSelection')]),
        b.group('pivotFilter', [b.named('insert.slicer'), b.named('insert.timeline')]),
        b.group('pivotData', [
          b.big('pivot.refresh', { menu: b.menu('pivot.refresh', 'pivot.refreshAll') }),
          b.big('pivot.changeSource'),
        ]),
        b.group('pivotActions', [b.named('pivot.move'), b.named('pivot.delete')]),
        b.group('pivotCalc', [b.named('pivot.calculatedField'), b.named('pivot.calculatedItem')]),
        b.group('pivotTools', [b.big('pivot.chart')]),
        b.group('pivotShow', [b.big('pivot.fieldList')]),
      ],
    },
    {
      id: 'pivotDesign',
      context: 'pivot',
      label: t('sheetRibbon.pivotDesign'),
      groups: [
        b.group('pivotLayout', [
          b.drop(b.big('pivot.subtotals'), b.menu('pivot.subtotalsShow', 'pivot.subtotalsHide')),
          b.drop(
            b.big('pivot.grandTotals'),
            b.menu('pivot.grandTotalsRows', 'pivot.grandTotalsColumns'),
          ),
          b.drop(
            b.big('pivot.reportLayout'),
            b.menu(
              'pivot.layoutCompact',
              'pivot.layoutOutline',
              'pivot.layoutTabular',
              'pivot.valuesOnRows',
            ),
          ),
          b.drop(
            b.big('pivot.blankRows'),
            b.menu('pivot.blankRowsInsert', 'pivot.blankRowsRemove'),
          ),
        ]),
        b.group(
          'pivotStyleOptions',
          PIVOT_STYLE_OPTIONS.map((k) => b.named(`pivot.style.${k}`, { checkbox: true })),
        ),
        b.group('pivotStyles', [
          b.drop(
            b.big('pivot.styles'),
            deps.styles.map((name) => ({
              id: `pivot.styleName.${name}`,
              label: styleLabel(name, (k) => t(k)),
              enabled: deps.pivot !== null,
              checked: name === current,
              onSelect: () => deps.run(`pivot.styleName.${name}`),
            })),
          ),
        ]),
      ],
    },
  ];
}

/** The table's name: Enter (or leaving the box) renames it, Escape puts the name back. */
function TableNameBox({
  table,
  sheet,
  exec,
}: {
  table: TableInfo;
  sheet: number;
  exec: (cmd: SheetCommand) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [typed, setTyped] = useState<string | null>(null);
  const apply = () => {
    const name = typed?.trim();
    setTyped(null);
    // A name the engine refuses is reported in the status bar; the box shows the old one.
    if (name && name !== table.name)
      void exec({ cmd: 'tableUpdate', sheet, table: table.index, name });
  };
  return (
    <label className={styles.stackedField}>
      <span>{t('sheetRibbon.tableName')}</span>
      <input
        className={styles.ribbonBox}
        data-testid="table-name"
        value={typed ?? table.name}
        onChange={(e) => setTyped(e.target.value)}
        onFocus={(e) => e.currentTarget.select()}
        onBlur={apply}
        onKeyDown={(e) => {
          if (e.key === 'Enter') apply();
          else if (e.key === 'Escape') setTyped(null);
        }}
      />
    </label>
  );
}

export function tableDesignTab(
  tools: RibbonTools,
  deps: {
    table: TableInfo;
    sheet: number;
    exec: (cmd: SheetCommand) => Promise<unknown>;
    loadStyles: () => Promise<TableStyleEntry[]>;
    run: (id: string) => void;
  },
): RibbonTab {
  const { t } = tools;
  const b = ribbonButtons(tools);
  const check = (id: string) => b.named(id, { checkbox: true });
  const gallery: RibbonItem = {
    id: 'tableDesign.styles',
    label: t('tableDesign.styles'),
    onSelect: () => undefined,
    render: <TableStyleGallery load={deps.loadStyles} current={deps.table.style} run={deps.run} />,
  };
  return {
    id: 'tableDesign',
    context: 'table',
    label: t('tableDesign.tab'),
    groups: [
      b.group('tableProps', [
        {
          id: 'tableDesign.name',
          label: t('tableDesign.name'),
          size: 'small',
          onSelect: () => deps.run('tableDesign.rename'),
          render: <TableNameBox table={deps.table} sheet={deps.sheet} exec={deps.exec} />,
        },
        b.named('tableDesign.resize'),
      ]),
      b.group('tableTools', [
        b.named('insert.pivot', { label: t('sheetRibbon.summarizePivot') }),
        b.named('tableDesign.removeDuplicates'),
        b.named('tableDesign.convert'),
        b.big('tableDesign.slicer'),
      ]),
      b.group(
        'tableOptions',
        [
          check('tableDesign.headerRow'),
          check('tableDesign.totalsRow'),
          check('tableDesign.bandedRows'),
          check('tableDesign.firstColumn'),
          check('tableDesign.lastColumn'),
          check('tableDesign.bandedColumns'),
          check('tableDesign.filterButton'),
        ],
        { threeRows: true },
      ),
      b.group('tableStyles', [gallery, b.big('tableDesign.totals')]),
      b.group('tableAuto', [check('tableDesign.autoExpand'), check('tableDesign.autoCalc')]),
    ],
  };
}
