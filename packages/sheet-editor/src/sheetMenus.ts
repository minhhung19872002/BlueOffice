/**
 * The shortcut menus of BlueSheet beside the lists of `@blueoffice/ui`: their side menus, the
 * lines of the page views, and the commands that show only where there is something to do.
 */
import {
  resolveMenu,
  type MenuEntry,
  type MenuLookup,
  type MenuSpec,
  type SheetMenuContext,
} from '@blueoffice/ui';
import { PASTES } from './homeExtras';
import { PIVOT_FUNCTIONS, SHOW_AS } from './pivot-dialogs';

/** Side menus by the id of their line (label: `sheetRibbon.cmd.<id>`). */
export const SIDE_MENUS: Readonly<Record<string, MenuSpec>> = {
  'menu.paste': PASTES.map(([id]) => id),
  'menu.filter': [
    'data.showAllData',
    'data.reapply',
    '-',
    'filter.cellValue',
    'filter.cellColor',
    'filter.fontColor',
    'filter.icon',
    '-',
    'data.filter',
  ],
  'menu.sort': [
    'data.sortAsc',
    'data.sortDesc',
    '-',
    'sort.cellColor',
    'sort.fontColor',
    'sort.icon',
    '-',
    'data.sort',
  ],
  'menu.sparklines': [
    'sparkline.editData',
    'sparkline.editSingle',
    '-',
    'sparkline.group',
    'sparkline.ungroup',
    '-',
    'sparkline.clear',
    'sparkline.clearGroup',
  ],
  'menu.tableInsert': [
    'table.insertLeft',
    'table.insertRight',
    'table.insertAbove',
    'table.insertBelow',
  ],
  'menu.tableDelete': ['table.deleteColumns', 'table.deleteRows'],
  'menu.tableSelect': ['table.selectColumnData', 'table.selectColumn', 'table.selectRow'],
  'menu.table': ['tableDesign.totalsRow', 'tableDesign.convert', '-', 'tableDesign.altText'],
  'menu.pivotSort': ['pivot.sortAsc', 'pivot.sortDesc', '-', 'pivot.moreSort'],
  'menu.pivotFilter': [
    'pivot.clearFilter',
    '-',
    'pivot.keepItem',
    'pivot.hideItem',
    '-',
    'pivot.moreFilters',
  ],
  'menu.pivotExpand': [
    'pivot.expand',
    'pivot.collapse',
    '-',
    'pivot.expandField',
    'pivot.collapseField',
  ],
  'menu.pivotMove': [
    'pivot.moveFirst',
    'pivot.moveBefore',
    'pivot.moveAfter',
    'pivot.moveLast',
    '-',
    'pivot.moveToRows',
    'pivot.moveToColumns',
  ],
  'menu.pivotSummarize': [
    ...PIVOT_FUNCTIONS.map((f) => `pivot.sumBy.${f}`),
    '-',
    'pivot.fieldSettings',
  ],
  'menu.pivotShowAs': [...SHOW_AS.map((a) => `pivot.showAs.${a}`), '-', 'pivot.fieldSettings'],
  'menu.group': ['arrange.group', 'arrange.ungroup'],
  'menu.order': ['arrange.front', 'arrange.back', '-', 'arrange.forward', 'arrange.backward'],
};

/** Breaks and print areas: where the pages show. */
const PAGE_LINES: MenuSpec = [
  '-',
  'page.insertBreak',
  'page.removeBreak',
  'page.resetBreaks',
  'page.setPrintArea',
  'page.addPrintArea',
  'page.clearPrintArea',
  'page.setup',
];
const ON_CELLS: readonly SheetMenuContext[] = [
  'cell',
  'rowHeader',
  'columnHeader',
  'table',
  'pivot',
];

/** Lines left out, not greyed, while they have nothing to work on. */
const ONLY_WHERE_USED = new Set([
  'review.deleteNote',
  'review.showNote',
  'link.open',
  'link.remove',
  'filter.icon',
  'sort.icon',
  'sheet.ungroup',
  'sheet.viewCode',
  'page.removeBreak',
  'page.addPrintArea',
  'table.insertRight',
  'table.insertBelow',
  'shape.openLink',
  'shape.removeLink',
  'shape.setDefault',
  'shape.editText',
  'equation.edit',
  'cell.pictureAltText',
  'pivot.showDetails',
  'pivot.valueFormat',
  'pivot.subtotalField',
  'pivot.clearFilter',
  'pivot.moveToRows',
  'pivot.moveToColumns',
  'pivot.groupSelection',
  'pivot.ungroupSelection',
]);
/** Side menus left out when none of their commands can run. */
const SIDE_WHERE_USED = new Set([
  'menu.sparklines',
  'menu.pivotSort',
  'menu.pivotFilter',
  'menu.pivotExpand',
  'menu.pivotMove',
  'menu.pivotSummarize',
  'menu.pivotShowAs',
]);

/** The lines of a menu in the view shown. */
export function menuSpec(spec: MenuSpec, context: SheetMenuContext, pages: boolean): MenuSpec {
  if (!pages || !ON_CELLS.includes(context)) return spec;
  // The page views have no filters and no sorting in these menus.
  const out = spec.filter((id) => id !== 'menu.filter' && id !== 'menu.sort');
  return [...out, ...PAGE_LINES];
}

/** `lookup` with the side menus, without the commands that have nothing to work on. */
export function sheetMenuLookup(lookup: MenuLookup, label: (id: string) => string): MenuLookup {
  const one = (id: string): MenuEntry | undefined => {
    const side = SIDE_MENUS[id];
    if (!side) {
      const e = lookup(id);
      return e && e.enabled === false && ONLY_WHERE_USED.has(id) ? undefined : e;
    }
    const submenu = resolveMenu(side, one);
    const useful = submenu.some((l) => 'onSelect' in l && l.enabled !== false);
    if (!useful && SIDE_WHERE_USED.has(id)) return undefined;
    return { id, label: label(id), enabled: useful, submenu, onSelect: () => undefined };
  };
  return one;
}
