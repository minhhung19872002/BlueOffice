/**
 * The regular ribbon tabs of BlueSheet after Home: Insert, Page Layout, Formulas, Data, Review,
 * View and Developer, in the order and with the button sizes of the desktop spreadsheet
 * (black-box measurement of a 1600 px wide window at 125 %). Every button runs a registry
 * command; a menu lists the commands that share its subject.
 */
import { ALIGN_COMMANDS, TURN_COMMANDS } from './arrange';
import { lengthText, type DrawState } from '@blueoffice/editor';
import { lastMargins } from './lastMargins';
import type { SheetHost, ThemePart } from '@blueoffice/platform';
import { hasIcon, Icon, type RibbonGroup, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import {
  ChevronsUpDown,
  CircleDot,
  GalleryVertical,
  List,
  RectangleHorizontal,
  SquareCheck,
  SquareChevronDown,
  SquareDashed,
  Type,
} from 'lucide-react';
import type { ReactNode } from 'react';
import { AUTO_SUM_COMMANDS, AUTO_SUM_FUNCTIONS } from './autoSum';
import { INSERTABLE } from './formControls';
import { Names } from './NameList';
import { MoreFunctions } from './functionMenu';
import { FUNCTION_CATEGORIES, recentFunctions, type FunctionCategory } from './functionCategories';
import { ScaleToFit, SheetOptions } from './pageControls';
import { ThemeGallery } from './pageLooks';
import { inkGroup, sheetDrawTab } from './sheetDraw';

type T = (key: string, options?: Record<string, unknown>) => string;

/** The menus of the chart family buttons, by the last part of their command id. */
export const CHART_FAMILIES: Readonly<Record<string, readonly string[]>> = {
  chartColumnMenu: [
    'column',
    'stackedColumn',
    'percentColumn',
    'column3D',
    'clusteredColumn3D',
    'stackedColumn3D',
    'percentColumn3D',
    'cylinder3D',
    'cone3D',
    'pyramid3D',
    'bar',
    'stackedBar',
    'percentBar',
    'bar3D',
    'stackedBar3D',
    'percentBar3D',
  ],
  chartLineMenu: [
    'line',
    'stackedLine',
    'percentLine',
    'line3D',
    'area',
    'stackedArea',
    'percentArea',
    'area3D',
    'stackedArea3D',
    'percentArea3D',
  ],
  chartPieMenu: [
    'pie',
    'explodedPie',
    'pieOfPie',
    'barOfPie',
    'pie3D',
    'explodedPie3D',
    'doughnut',
  ],
  chartHierarchyMenu: ['treemap', 'sunburst'],
  chartStatisticMenu: ['histogram', 'pareto', 'boxWhisker'],
  chartScatterMenu: ['scatter', 'bubble'],
  chartOtherMenu: [
    'waterfall',
    'funnel',
    'stock',
    'stockUpDown',
    'stockVolume',
    'stockVolumeUpDown',
    'surface',
    'surfaceWireframe',
    'surface3D',
    'surfaceWireframe3D',
    'radar',
    'radarMarker',
    'radarFilled',
  ],
  chartComboMenu: ['combo'],
};

/** Accounting formats of the currency menu: symbol, decimals and symbol side per country. */
export const ACCOUNTING_CURRENCIES: Readonly<
  Record<string, { symbol: string; decimals: number; before: boolean }>
> = {
  Vnd: { symbol: '[$₫-42A]', decimals: 0, before: false },
  Usd: { symbol: '[$$-409]', decimals: 2, before: true },
  Eur: { symbol: '[$€-407]', decimals: 2, before: false },
  Gbp: { symbol: '[$£-809]', decimals: 2, before: true },
  Jpy: { symbol: '[$¥-411]', decimals: 0, before: true },
};

/** Number format code of an accounting currency (ECMA-376 Part 1, §18.8.31 numFmts). */
export function accountingCode(id: string): string {
  const c = ACCOUNTING_CURRENCIES[id];
  if (!c) return 'General';
  const number = c.decimals ? `#,##0.${'0'.repeat(c.decimals)}` : '#,##0';
  const blank = `"-"${'?'.repeat(c.decimals)}`;
  const part = (sign: string, body: string) =>
    c.before ? `${sign}${c.symbol}* ${body}_-` : `${sign}* ${body} ${c.symbol}_-`;
  return `${part('_-', number)};${part('-', number)};${part('_-', blank)};_-@_-`;
}

/** Page margins of the Margins menu: left, right, top, bottom in inches (§18.3.1.62). */
export const MARGIN_PRESETS: Readonly<Record<string, [number, number, number, number]>> = {
  marginsNormal: [0.7, 0.7, 0.75, 0.75],
  marginsWide: [1, 1, 1, 1],
  marginsNarrow: [0.25, 0.25, 0.75, 0.75],
};

/** Paper sizes of the Size menu (§18.3.1.63 paperSize). */
export const PAPER_PRESETS: Readonly<Record<string, number>> = {
  sizeA4: 9,
  sizeA3: 8,
  sizeA5: 11,
  sizeLetter: 1,
  sizeLegal: 5,
  sizeStatement: 6,
  sizeExecutive: 7,
  sizeB4: 12,
  sizeB5: 13,
};

/** Header and footer margins that go with {@link MARGIN_PRESETS}, in inches. */
export const HEADER_MARGINS: Readonly<Record<string, [number, number]>> = {
  marginsNormal: [0.3, 0.3],
  marginsWide: [0.5, 0.5],
  marginsNarrow: [0.3, 0.3],
};

const CONTROL_ICONS: Readonly<Record<string, ReactNode>> = {
  button: <RectangleHorizontal size={16} />,
  checkBox: <SquareCheck size={16} />,
  optionButton: <CircleDot size={16} />,
  comboBox: <SquareChevronDown size={16} />,
  listBox: <List size={16} />,
  scrollBar: <GalleryVertical size={16} />,
  spinner: <ChevronsUpDown size={16} />,
  groupBox: <SquareDashed size={16} />,
  label: <Type size={16} />,
};

/** The icon a button has in the other apps too. */
const shared = (name: string): Partial<RibbonItem> => ({
  icon: <Icon name={name} size={16} />,
  iconName: name,
});

export interface RibbonTools {
  t: T;
  /** A button of a registry command (label, enabled / pressed state, shortcut). */
  item: (id: string, label: string, icon: ReactNode, size?: 'large' | 'small') => RibbonItem;
}

/** Button builders over the registry items: large, named small and icon-only small. */
export function ribbonButtons({ t, item }: RibbonTools) {
  const label = (id: string) => t(`sheetRibbon.cmd.${id}`);
  const make = (id: string, size: 'large' | 'small', extra?: Partial<RibbonItem>): RibbonItem => {
    // Commands the other apps have too show the sheet's own coloured icon here.
    const iconName = hasIcon(`sheet.${id}`) ? `sheet.${id}` : undefined;
    const icon = hasIcon(iconName ?? id) ? <Icon name={iconName ?? id} size={16} /> : null;
    return {
      ...item(id, label(id), icon, size),
      ...(iconName ? { iconName } : {}),
      ...extra,
    };
  };
  const big = (id: string, extra?: Partial<RibbonItem>) =>
    make(id, 'large', { compactMenu: true, ...extra });
  const named = (id: string, extra?: Partial<RibbonItem>) =>
    make(id, 'small', { labelled: true, ...extra });
  const mini = (id: string, extra?: Partial<RibbonItem>) => make(id, 'small', extra);
  const menu = (...ids: string[]) => ids.map((id) => make(id, 'small'));
  /** Σ ▾: the totals, then the function list. */
  const autoSumMenu = () => [
    ...AUTO_SUM_FUNCTIONS.map((f) =>
      item(AUTO_SUM_COMMANDS[f], t(`autoSum.fn.${f}`), null, 'small'),
    ),
    item('formula.moreFunctions', t('autoSum.more'), null, 'small'),
  ];
  /** Turns a button into one that only opens a menu of `items`. */
  const drop = (i: RibbonItem, items: RibbonItem[]): RibbonItem => ({
    ...i,
    menuOnly: true,
    menu: items,
    enabled: items.some((x) => x.enabled !== false),
  });
  const group = (id: string, items: RibbonItem[], extra?: Partial<RibbonGroup>): RibbonGroup => ({
    id,
    label: t(`sheetRibbon.group.${id}`),
    items,
    smallColumns: true,
    ...extra,
  });
  /** A group's corner button. */
  const launcher = (id: string) => {
    const i = make(id, 'small');
    return { id, label: i.label, onSelect: i.onSelect };
  };
  return { label, make, big, named, mini, menu, autoSumMenu, drop, group, launcher };
}

/** Order, Selection Pane, Align, Group and Rotate, on Page Layout and the format tabs. */
export const arrangeItems = (b: ReturnType<typeof ribbonButtons>): RibbonItem[] => [
  b.named('arrange.forward', { menu: b.menu('arrange.forward', 'arrange.front') }),
  b.named('arrange.backward', { menu: b.menu('arrange.backward', 'arrange.back') }),
  b.named('arrange.selectionPane', shared('doc.selectionPane')),
  b.drop(b.named('arrange.alignMenu', shared('doc.align')), [
    ...b.menu(...Object.keys(ALIGN_COMMANDS)),
    ...b.menu('arrange.snapGrid', 'arrange.snapShape', 'view.gridlines'),
  ]),
  b.drop(
    b.named('arrange.groupMenu', shared('doc.group')),
    b.menu('arrange.group', 'arrange.ungroup'),
  ),
  b.drop(
    b.named('arrange.rotateMenu', shared('doc.rotate')),
    b.menu(...Object.keys(TURN_COMMANDS)),
  ),
];

export interface TabContext extends RibbonTools {
  /** The language measures are written in. */
  language: string;
  host: SheetHost | null;
  /** The app can look for its own updates. */
  updates: boolean;
  sheet: number;
  revision: number;
  exec: Parameters<typeof ScaleToFit>[0]['exec'];
  hasWorkbook: boolean;
  /** A slicer or timeline is selected: its commands show beside the insert buttons. */
  frameSelected: boolean;
  sheetProtected: boolean;
  /** The active cell has a note: it is edited instead of a new one. */
  hasNote: boolean;
  structureLocked: boolean;
  /** The workbook has defined names. */
  hasNames: boolean;
  frozen: boolean;
  /** The open windows of the app: this one's title and the others (Switch Windows). */
  windows: {
    title: string;
    peers: readonly { id: string; title: string }[];
    switchTo: (id: string) => void;
    /** Hidden with every other one: nothing to switch to. */
    hidden?: boolean;
  };
  /** Gridlines and headings shown on the sheet. */
  view: { gridlines: boolean; headings: boolean };
  /** The sheet has a background picture. */
  background: boolean;
  insertFunction: (name: string) => void;
  insertName: (name: string) => void;
  /** Cells in circular references. */
  circular: readonly { sheet: number; row: number; col: number; label: string }[];
  goToCell: (at: { sheet: number; row: number; col: number }) => void;
  /** Shapes ▾. */
  shapes: RibbonItem;
  /** WordArt ▾. */
  wordArt: RibbonItem;
  /** Tools of the Draw tab. */
  draw: DrawState;
  /** Review › Hide Ink. */
  inkHidden: boolean;
  /** Windows and screens can be captured here. */
  capture: boolean;
  /** Equation with its ready-made ones. */
  equation: (button: RibbonItem) => RibbonItem;
}

function insertTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  const { t } = c;
  const family = (id: string) =>
    b.drop(
      b.mini(`insert.${id}`),
      (CHART_FAMILIES[id] ?? []).map((kind) =>
        c.item(`insert.chartKind.${kind}`, t(`sheetEditor.chart.types.${kind}`), null, 'small'),
      ),
    );
  return {
    id: 'insert',
    label: t('ribbon.tabs.insert'),
    groups: [
      b.group('tables', [
        b.big('insert.pivot', { menu: b.menu('insert.pivot', 'data.modelPivot') }),
        b.big('insert.pivotRecommended'),
        b.big('insert.table'),
      ]),
      b.group('illustrations', [
        b.big('insert.pictureInCell', {
          menu: b.menu(
            'insert.pictureInCell',
            'insert.pictureOverCells',
            'cell.pictureAltText',
            'cell.pictureRemoveBackground',
          ),
        }),
        c.shapes,
        b.named('insert.icon'),
        b.named('insert.smartart'),
        ...(c.capture
          ? [
              b.named('insert.screenshot', {
                iconName: 'slide.screenshot',
                menu: [
                  c.item('insert.screenshot', t('slideStyles.screenshotWhole'), null, 'small'),
                  {
                    ...c.item(
                      'insert.screenClipping',
                      t('commands.insert.screenClipping'),
                      null,
                      'small',
                    ),
                    iconName: 'slide.screenshot',
                  },
                ],
              }),
            ]
          : []),
      ]),
      b.group('cellControls', [b.big('insert.checkbox')]),
      b.group(
        'charts',
        [
          b.big('insert.chartRecommended'),
          ...Object.keys(CHART_FAMILIES).map(family),
          b.big('insert.chartMap'),
          b.big('pivot.chart'),
        ],
        { launcher: b.launcher('insert.chart') },
      ),
      b.group('sparklines', [
        b.big('insert.sparklines'),
        b.big('insert.sparklinesColumn'),
        b.big('insert.sparklinesWinLoss'),
      ]),
      b.group('filters', [
        b.big('insert.slicer'),
        b.big('insert.timeline'),
        ...(c.frameSelected ? [b.named('slicer.settings'), b.named('slicer.delete')] : []),
      ]),
      b.group('links', [b.big('insert.link')]),
      b.group('comments', [b.big('review.newComment')]),
      b.group(
        'text',
        [
          b.big('insert.shape.textBox', {
            icon: <Icon name="insert.textBox" size={32} />,
            iconName: 'insert.textBox',
          }),
          b.big('insert.headerFooter'),
          c.wordArt,
        ],
        { collapseFirst: true },
      ),
      b.group('symbols', [c.equation(b.big('insert.equation')), b.big('insert.symbol')]),
    ],
  };
}

function pageTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  const control = (id: string, render: ReactNode): RibbonItem => ({
    id,
    label: b.label(id),
    size: 'small',
    onSelect: () => undefined,
    render,
  });
  /** Themes / Colors / Fonts / Effects ▾: a gallery of the workbook's choices. */
  const gallery = (button: RibbonItem, part: ThemePart, more?: RibbonItem[]): RibbonItem => {
    const { host } = c;
    return {
      ...button,
      menuOnly: true,
      enabled: c.hasWorkbook && host !== null,
      ...(host
        ? {
            menuContent: (close: () => void) => (
              <ThemeGallery
                part={part}
                label={button.label}
                host={host}
                exec={c.exec}
                close={close}
                more={more}
              />
            ),
          }
        : {}),
    };
  };
  const props = { sheet: c.sheet, revision: c.revision, exec: c.exec };
  const own = lastMargins();
  const widths = ([left, right, top, bottom]: readonly number[]) => {
    const text = (v = 0) => lengthText(v * 72, c.language);
    return c.t('print.layout.marginsDetail', {
      top: text(top),
      bottom: text(bottom),
      left: text(left),
      right: text(right),
    });
  };
  return {
    id: 'page',
    label: c.t('sheetEditor.tabPage'),
    groups: [
      b.group('themes', [
        gallery(b.big('page.themes'), 'all', b.menu('file.themeFile', 'file.saveThemeFile')),
        gallery(b.named('page.themeColors'), 'colors'),
        gallery(b.named('page.themeFonts'), 'fonts'),
        gallery(b.named('page.themeEffects'), 'effects'),
      ]),
      b.group(
        'pageSetup',
        [
          b.drop(b.big('page.margins'), [
            ...(own
              ? [b.make('page.marginsCustom', 'small', { description: widths(own.margins) })]
              : []),
            ...Object.entries(MARGIN_PRESETS).map(([x, m]) =>
              b.make(`page.${x}`, 'small', { description: widths(m) }),
            ),
            ...b.menu('page.marginsTab'),
          ]),
          b.drop(b.big('page.orientation'), b.menu('page.portrait', 'page.landscape')),
          b.drop(b.big('page.size'), [
            ...b.menu(...Object.keys(PAPER_PRESETS).map((x) => `page.${x}`)),
            ...b.menu('page.morePaper'),
          ]),
          b.drop(
            b.big('page.printArea'),
            b.menu('page.setPrintArea', 'page.addPrintArea', 'page.clearPrintArea', 'page.preview'),
          ),
          b.drop(
            b.big('page.breaks'),
            b.menu('page.insertBreak', 'page.removeBreak', 'page.resetBreaks'),
          ),
          b.big(
            'page.background',
            c.background ? { label: c.t('sheetRibbon.deleteBackground') } : undefined,
          ),
          b.big('page.printTitles'),
        ],
        { launcher: b.launcher('page.setup') },
      ),
      ...(c.host && c.hasWorkbook
        ? [
            b.group(
              'scaleToFit',
              [control('page.scaleToFit', <ScaleToFit host={c.host} {...props} />)],
              { launcher: b.launcher('page.setup') },
            ),
            b.group(
              'sheetOptions',
              [
                control(
                  'page.sheetOptions',
                  <SheetOptions host={c.host} view={c.view} {...props} />,
                ),
              ],
              { launcher: b.launcher('page.printTitles') },
            ),
          ]
        : []),
      b.group('arrange', arrangeItems(b)),
    ],
  };
}

function formulasTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  const category = (id: string, names: readonly string[]): RibbonItem => {
    const button = b.named(id);
    return {
      ...button,
      menuOnly: true,
      enabled: c.hasWorkbook,
      menu: [
        ...names.map((name) => ({
          id: `formula.fn.${name}`,
          label: name,
          enabled: c.hasWorkbook,
          onSelect: () => c.insertFunction(name),
        })),
        ...b.menu('formula.insertFunction'),
      ],
    };
  };
  const more = b.named('formula.catMore');
  const insert = b.make('formula.insertFunction', 'small');
  const moreFunctions: RibbonItem = {
    ...more,
    menuOnly: true,
    enabled: c.hasWorkbook,
    menuContent: (close: () => void) => (
      <MoreFunctions
        t={c.t}
        label={more.label}
        more={insert.label}
        close={close}
        onPick={c.insertFunction}
        onInsert={insert.onSelect}
      />
    ),
  };
  const { host } = c;
  const names = b.named('formulas.useInFormula');
  const pasteName = b.named('formulas.pasteName');
  const useInFormula: RibbonItem = {
    ...names,
    menuOnly: true,
    enabled: c.hasWorkbook && host !== null && c.hasNames,
    ...(host
      ? {
          menuContent: (close: () => void) => (
            <Names
              host={host}
              t={c.t}
              onPick={(n) => {
                close();
                c.insertName(n);
              }}
              onMore={() => {
                close();
                pasteName.onSelect();
              }}
            />
          ),
        }
      : {}),
  };
  const of = (id: string, k: FunctionCategory) => category(id, FUNCTION_CATEGORIES[k]);
  return {
    id: 'formulas',
    label: c.t('sheetAudit.tab'),
    groups: [
      b.group('functionLibrary', [
        b.big('formula.insertFunction'),
        b.big('formula.autoSum', { menu: b.autoSumMenu() }),
        category('formula.catRecent', recentFunctions()),
        of('formula.catFinancial', 'financial'),
        of('formula.catLogical', 'logical'),
        of('formula.catText', 'text'),
        of('formula.catDate', 'date'),
        of('formula.catLookup', 'lookup'),
        of('formula.catMath', 'math'),
        moreFunctions,
      ]),
      b.group(
        'definedNames',
        [
          b.big('formulas.nameManager'),
          b.named('formulas.defineName', {
            menu: b.menu('formulas.defineName', 'formulas.applyNames'),
          }),
          useInFormula,
          b.named('formulas.createFromSelection'),
        ],
        { collapseFirst: true },
      ),
      b.group('formulaAudit', [
        b.named('formulas.tracePrecedents'),
        b.named('formulas.traceDependents'),
        b.named('formulas.removeArrows', {
          menu: b.menu(
            'formulas.removeArrows',
            'formulas.removePrecedentArrows',
            'formulas.removeDependentArrows',
          ),
        }),
        // Show formulas (Ctrl+`) sits with the auditing tools.
        b.mini('view.showFormulas'),
        b.mini('formulas.errorCheck', {
          menu: [
            ...b.menu('formulas.errorCheck', 'formulas.traceError'),
            ...c.circular.slice(0, 10).map((x) => ({
              id: `formulas.circular.${x.label}`,
              label: c.t('sheetRibbon.circular', { cell: x.label }),
              enabled: true,
              onSelect: () => c.goToCell(x),
            })),
          ],
        }),
        b.mini('formulas.evaluate'),
        b.big('formulas.watch'),
      ]),
      b.group('calculation', [
        b.drop(
          b.big('formulas.calcOptions'),
          b.menu(
            'formulas.calcMode.auto',
            'formulas.calcMode.autoNoTable',
            'formulas.calcMode.manual',
            'formulas.calcOptions',
          ),
        ),
        b.named('formulas.calcNow'),
        b.named('formulas.calcSheet'),
        b.named('formulas.calcFull'),
      ]),
    ],
  };
}

function dataTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  return {
    id: 'data',
    label: c.t('sheetEditor.tabData'),
    groups: [
      b.group('getData', [
        b.drop(
          b.big('data.getData'),
          b.menu(
            'data.fromWorkbook',
            'data.fromCsv',
            'data.fromXml',
            'data.fromJson',
            'data.fromFolder',
            'data.fromWeb',
          ),
        ),
        b.named('data.fromCsv'),
        b.named('data.fromWeb'),
        b.named('data.fromTable'),
        b.named('data.recentSources'),
        b.named('data.connections'),
      ]),
      b.group('queries', [
        b.big('data.refreshAll', {
          menu: b.menu(
            'data.refreshAll',
            'data.refresh',
            'data.refreshStatus',
            'data.cancelRefresh',
            'pivot.refreshAll',
            'data.properties',
          ),
        }),
        b.named('data.queries'),
        b.named('data.properties'),
        b.named('data.editLinks'),
      ]),
      b.group('sortFilter', [
        b.mini('data.sortAsc'),
        b.mini('data.sortDesc'),
        b.big('data.sort'),
        b.big('data.filter'),
        b.named('data.showAllData'),
        b.named('data.reapply'),
        b.named('data.advancedFilter'),
      ]),
      b.group(
        'dataTools',
        [
          b.big('data.textToColumns'),
          b.mini('data.flashFill'),
          b.mini('data.removeDuplicates'),
          b.mini('data.validation', {
            menu: b.menu('data.validation', 'data.circleInvalid', 'data.clearCircles'),
          }),
          b.mini('data.consolidate'),
          b.drop(
            b.mini('data.modelMenu'),
            b.menu(
              'data.modelTables',
              'data.modelRelationships',
              'data.modelMeasures',
              'data.modelPivot',
            ),
          ),
        ],
        { compactFirst: true, compactColumns: true },
      ),
      b.group('forecast', [
        b.drop(b.big('data.whatIf'), b.menu('data.scenarios', 'data.goalSeek', 'data.dataTable')),
        b.big('data.forecastSheet'),
      ]),
      b.group(
        'outline',
        [
          b.big('data.group', {
            menu: b.menu(
              'data.groupRows',
              'data.groupCols',
              'data.autoOutline',
              'data.expandOutline',
              'view.outlineSymbols',
            ),
          }),
          b.big('data.ungroup', {
            menu: b.menu(
              'data.ungroupRows',
              'data.ungroupCols',
              'data.clearOutline',
              'data.collapseOutline',
            ),
          }),
          b.big('data.subtotal'),
          b.mini('data.showDetail'),
          b.mini('data.hideDetail'),
        ],
        { collapseFirst: true, launcher: b.launcher('data.outlineSettings') },
      ),
      b.group('analysis', [b.named('data.analysis'), b.named('data.solver')]),
    ],
  };
}

function reviewTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  const { t } = c;
  const note = c.hasNote ? { label: t('sheetRibbon.editNote') } : undefined;
  return {
    id: 'review',
    label: t('ribbon.tabs.review'),
    groups: [
      b.group('proofing', [
        b.big('review.spellingDialog', {
          menu: b.menu('review.spellingDialog', 'review.spelling'),
        }),
        b.big('review.thesaurus'),
        b.big('review.workbookStats'),
      ]),
      b.group('check', [
        b.big('review.checkDocument', {
          menu: b.menu('review.checkDocument', 'shape.altText', 'format.unmerge'),
        }),
      ]),
      b.group('language', [
        b.big('review.translate', {
          menu: b.menu('review.translate', 'review.translateCells', 'review.translateCellsInPlace'),
        }),
      ]),
      b.group('comments', [
        b.big('review.newComment'),
        b.big('review.deleteComment'),
        b.big('review.prevComment'),
        b.big('review.nextComment'),
        b.big('review.comments'),
      ]),
      b.group('notes', [
        b.big('review.newNote', {
          ...note,
          menu: b
            .menu('review.newNote', 'review.deleteNote', 'review.prevNote', 'review.nextNote')
            .map((i) => (i.id === 'review.newNote' ? { ...i, ...note } : i)),
        }),
        b.named('review.showNote'),
        b.named('review.showAllNotes'),
      ]),
      b.group('protect', [
        b.big(
          'review.protectSheet',
          c.sheetProtected ? { label: t('sheetRibbon.unprotectSheet') } : undefined,
        ),
        b.big(
          'review.protectWorkbook',
          c.structureLocked ? { label: t('sheetRibbon.unprotectWorkbook') } : undefined,
        ),
        b.big('review.allowEditRanges'),
        b.big('review.unshareWorkbook'),
      ]),
      inkGroup(b, c.inkHidden),
      b.group('speech', [b.big('review.readAloud'), b.big('edit.dictate')]),
      b.group('ai', [b.big('ai.pane')]),
    ],
  };
}

function viewTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  const untitled = c.t('windows.untitled');
  // The open windows, this one checked and first, numbered as the desktop lists them.
  const windows: RibbonItem[] = [
    {
      id: 'window.current',
      label: `1 ${c.windows.title || untitled}`,
      checked: true,
      onSelect: () => undefined,
    },
    ...c.windows.peers.map((p, i) => ({
      id: `window.peer.${p.id}`,
      label: `${i + 2} ${p.title || untitled}`,
      checked: false,
      onSelect: () => c.windows.switchTo(p.id),
    })),
  ];
  return {
    id: 'view',
    label: c.t('ribbon.tabs.view'),
    groups: [
      b.group('workbookViews', [
        b.big('view.normal'),
        b.big('view.pageBreakPreview'),
        b.big('view.pageLayout'),
        b.big('view.customViews', {
          menu: b.menu('view.customViews', 'view.tempViews', 'view.ownView'),
        }),
      ]),
      b.group(
        'show',
        [
          b.named('view.ruler', { checkbox: true }),
          b.named('view.gridlines', { checkbox: true }),
          b.named('view.showFormulaBar', { checkbox: true }),
          b.named('view.headings', { checkbox: true }),
        ],
        { threeRows: true },
      ),
      b.group('zoom', [b.big('view.zoom'), b.big('view.zoom100'), b.big('view.zoomSelection')]),
      b.group(
        'window',
        [
          b.big('window.new'),
          b.big('window.arrangeAll'),
          b.drop(b.big('view.freezeMenu'), [
            b.make(
              'view.freezePanes',
              'small',
              c.frozen
                ? {
                    label: c.t('sheetRibbon.cmd.view.unfreeze'),
                    description: c.t('sheetRibbon.freezeHint.off'),
                  }
                : { description: c.t('sheetRibbon.freezeHint.panes') },
            ),
            b.make('view.freezeTopRow', 'small', {
              description: c.t('sheetRibbon.freezeHint.row'),
            }),
            b.make('view.freezeFirstCol', 'small', {
              description: c.t('sheetRibbon.freezeHint.column'),
            }),
          ]),
          b.named('window.split'),
          b.named('window.hide'),
          b.named('window.unhide'),
          b.named('window.sideBySide'),
          b.named('window.syncScroll'),
          b.named('window.resetPosition'),
          b.drop(
            { ...b.big('window.switch'), ...(c.windows.hidden ? { enabled: false } : {}) },
            c.windows.hidden ? windows.map((w) => ({ ...w, enabled: false })) : windows,
          ),
        ],
        { keepLarge: true },
      ),
      b.group('macros', [
        b.big('script.viewMacros', {
          menu: b.menu('script.viewMacros', 'script.record', 'script.editor', 'script.convertVba'),
        }),
      ]),
    ],
  };
}

function developerTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  return {
    id: 'developer',
    label: c.t('ribbon.tabs.developer'),
    groups: [
      b.group('formControls', [
        ...INSERTABLE.map((kind) => ({
          ...c.item(
            `insert.formControl.${kind}`,
            c.t(`sheetEditor.formControl.kinds.${kind}`),
            CONTROL_ICONS[kind],
            'small',
          ),
          labelled: true,
        })),
      ]),
      b.group('controlEdit', [b.named('formControl.format'), b.named('formControl.delete')]),
    ],
  };
}

/** Help: finding a command, the shortcuts, lessons and, in the desktop app, what is new. */
function helpTab(c: TabContext): RibbonTab {
  const b = ribbonButtons(c);
  return {
    id: 'help',
    label: c.t('ribbon.tabs.help'),
    groups: [
      b.group('help', [
        b.big('help.search', { iconName: 'slide.help' }),
        b.big('options.shortcuts', { iconName: 'slide.shortcuts' }),
        b.big('help.training', { iconName: 'slide.training' }),
        ...(c.updates ? [b.big('file.checkUpdates', { iconName: 'slide.whatsNew' })] : []),
      ]),
    ],
  };
}

/** The regular tabs after Home, in order. */
export function sheetRibbonTabs(c: TabContext): RibbonTab[] {
  return [
    insertTab(c),
    sheetDrawTab(c, ribbonButtons(c), c.draw),
    pageTab(c),
    formulasTab(c),
    dataTab(c),
    reviewTab(c),
    viewTab(c),
    developerTab(c),
    helpTab(c),
  ];
}
