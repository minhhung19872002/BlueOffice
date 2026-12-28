/**
 * Contextual ribbon tabs of BlueSheet: PivotTable Analyze, PivotTable Design and Table Design,
 * grouped like the desktop spreadsheet (black-box measurement of a 1600 px wide window at
 * 125 %). Every button runs a registry command.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  PivotActiveField,
  PivotInfo,
  SheetCommand,
  TableInfo,
  TableStyleEntry,
} from '@blueoffice/platform';
import { Icon, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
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

/**
 * The active field's name. A value field is renamed here (Enter or leaving the box; Escape
 * puts the name back); the name of a row, column or filter field is its source column's.
 */
function ActiveFieldBox({
  field,
  rename,
}: {
  field: PivotActiveField | null;
  rename: (value: number, name: string) => void;
}) {
  const { t } = useTranslation();
  const [typed, setTyped] = useState<string | null>(null);
  const value = field?.value;
  const apply = () => {
    const name = typed?.trim();
    setTyped(null);
    if (name && value !== undefined && name !== field?.name) rename(value, name);
  };
  return (
    <label className={styles.stackedField}>
      <span>{t('sheetRibbon.activeField')}</span>
      <input
        className={styles.ribbonBox}
        data-testid="pivot-active-field"
        value={typed ?? field?.name ?? ''}
        readOnly={value === undefined}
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

/** The report's name: Enter (or leaving the box) renames it, Escape puts the name back. */
function PivotNameBox({
  pivot,
  rename,
}: {
  pivot: PivotInfo | null;
  rename: (name: string) => void;
}) {
  const { t } = useTranslation();
  const [typed, setTyped] = useState<string | null>(null);
  const apply = () => {
    const name = typed?.trim();
    setTyped(null);
    if (name && name !== pivot?.name) rename(name);
  };
  return (
    <label className={styles.stackedField}>
      <span>{t('sheetRibbon.pivotName')}</span>
      <input
        className={styles.ribbonBox}
        data-testid="pivot-name"
        value={typed ?? pivot?.name ?? ''}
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

export function pivotTabs(
  tools: RibbonTools,
  deps: {
    pivot: PivotInfo | null;
    /** The field of the active cell. */
    field: PivotActiveField | null;
    /** Built-in styles with their preview colours. */
    loadStyles: () => Promise<TableStyleEntry[]>;
    renameValue: (value: number, name: string) => void;
    /** Gives the report another name. */
    rename: (name: string) => void;
    run: (id: string) => void;
  },
): RibbonTab[] {
  const { t } = tools;
  const b = ribbonButtons(tools);
  return [
    {
      id: 'pivot',
      context: 'pivot',
      label: t('sheetEditor.pivot.tab'),
      groups: [
        b.group('pivotTable', [
          {
            id: 'pivot.name',
            label: t('sheetRibbon.pivotName'),
            size: 'small',
            onSelect: () => undefined,
            render: <PivotNameBox pivot={deps.pivot} rename={deps.rename} />,
          },
          b.named('pivot.options', { menu: b.menu('pivot.options', 'pivot.showPages') }),
        ]),
        b.group('pivotField', [
          {
            id: 'pivot.activeField',
            label: t('sheetRibbon.activeField'),
            size: 'small',
            onSelect: () => undefined,
            render: <ActiveFieldBox field={deps.field} rename={deps.renameValue} />,
          },
          b.named('pivot.fieldSettings'),
          b.big('pivot.showDetails'),
          b.named('pivot.expandField'),
          b.named('pivot.collapseField'),
        ]),
        b.group('pivotGroup', [
          b.named('pivot.groupSelection'),
          b.named('pivot.ungroupSelection'),
          b.named('pivot.groupField'),
        ]),
        b.group('pivotFilter', [b.named('insert.slicer'), b.named('insert.timeline')]),
        b.group('pivotData', [
          b.big('pivot.refresh', {
            menu: b.menu(
              'pivot.refresh',
              'pivot.refreshAll',
              'data.refreshStatus',
              'data.cancelRefresh',
            ),
          }),
          b.big('pivot.changeSource'),
        ]),
        b.group('pivotActions', [
          b.drop(
            b.named('pivot.clearMenu'),
            b.menu('pivot.clearAll', 'pivot.clearFilters', 'pivot.delete'),
          ),
          b.drop(
            b.named('pivot.selectMenu'),
            b.menu(
              'pivot.selectLabelsValues',
              'pivot.selectValues',
              'pivot.selectLabels',
              'pivot.selectAll',
            ),
          ),
          b.named('pivot.move'),
        ]),
        b.group('pivotCalc', [b.named('pivot.calculatedField'), b.named('pivot.calculatedItem')]),
        b.group('pivotTools', [b.big('pivot.chart'), b.big('insert.pivotRecommended')]),
        b.group('pivotShow', [
          b.named('pivot.fieldList'),
          b.named('pivot.drillButtons'),
          b.named('pivot.fieldHeaders'),
        ]),
      ],
    },
    {
      id: 'pivotDesign',
      context: 'pivot',
      label: t('sheetRibbon.pivotDesign'),
      groups: [
        b.group('pivotLayout', [
          b.drop(
            b.big('pivot.subtotals'),
            b.menu('pivot.subtotalsHide', 'pivot.subtotalsBottom', 'pivot.subtotalsTop'),
          ),
          b.drop(
            b.big('pivot.grandTotals'),
            b.menu('pivot.grandOff', 'pivot.grandOn', 'pivot.grandRows', 'pivot.grandColumns'),
          ),
          b.drop(
            b.big('pivot.reportLayout'),
            b.menu(
              'pivot.layoutCompact',
              'pivot.layoutOutline',
              'pivot.layoutTabular',
              'pivot.repeatLabels',
              'pivot.noRepeatLabels',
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
        b.group(
          'pivotStyles',
          [
            {
              id: 'pivot.styles',
              label: t('sheetRibbon.cmd.pivot.styles'),
              onSelect: () => undefined,
              render: (
                <TableStyleGallery
                  kind="pivot"
                  label={t('sheetRibbon.cmd.pivot.styles')}
                  load={deps.loadStyles}
                  current={deps.pivot?.style?.name ?? null}
                  nameOf={(name) => styleLabel(name, (k) => t(k))}
                  onPick={(name) => deps.run(`pivot.styleName.${name}`)}
                />
              ),
            },
          ],
          { threeRows: true },
        ),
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
    render: (
      <TableStyleGallery
        label={t('tableDesign.styles')}
        load={deps.loadStyles}
        current={deps.table.style}
        preview={(style) => ({
          cmd: 'tableUpdate',
          sheet: deps.sheet,
          table: deps.table.index,
          style,
        })}
        onPick={(name) => deps.run(`tableDesign.style.${name}`)}
        onNone={() => deps.run('tableDesign.styleNone')}
      />
    ),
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
      b.group('tableData', [
        b.big('data.refresh', {
          icon: <Icon name="data.refreshAll" size={32} />,
          iconName: 'data.refreshAll',
          menu: b.menu(
            'data.refresh',
            'data.refreshAll',
            'data.refreshStatus',
            'data.cancelRefresh',
          ),
        }),
        b.named('data.properties'),
        b.named('tableDesign.unlink'),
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
          b.named('tableDesign.totals'),
        ],
        { threeRows: true },
      ),
      // Short of room, the strip gives up previews before other groups lose their names.
      b.group('tableStyles', [gallery], { threeRows: true, compactFirst: true }),
      b.group('tableAuto', [check('tableDesign.autoExpand'), check('tableDesign.autoCalc')]),
    ],
  };
}
