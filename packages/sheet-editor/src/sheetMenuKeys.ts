/**
 * Letters of the shortcut menus of BlueSheet, as measured in the desktop spreadsheet; a label
 * without its letter gets a free one (`withAccessKeys`).
 */
import {
  isEntry,
  pasteOptionLines,
  withAccessKeys,
  type MenuKeys,
  type MenuLine,
  type PasteWay,
  type SheetMenuContext,
} from '@blueoffice/ui';
import type { ReactNode } from 'react';

const KEYS: MenuKeys = {
  'edit.cut': 't',
  'edit.copy': 'c',
  'edit.paste': 'p',
  'edit.pasteSpecial': 's',
  'menu.paste': 'e',
  'cells.insert': 'i',
  'cells.delete': 'd',
  'edit.clear': 'n',
  'format.quickAnalysis': 'q',
  'menu.sparklines': 'a',
  'menu.filter': 'e',
  'menu.sort': 'o',
  'data.fromTable': 'g',
  'review.newComment': 'm',
  'review.newNote': 'n',
  'review.deleteNote': 'm',
  'review.showNote': 'o',
  'format.cells': 'f',
  'edit.pickFromList': 'k',
  'formulas.defineName': 'a',
  'insert.link': 'i',
  'link.open': 'o',
  'link.remove': 'r',
  // Row and column headers
  'cells.insertRow': 'i',
  'cells.deleteRow': 'd',
  'cells.rowHeight': 'r',
  'cells.hideRows': 'h',
  'cells.unhideRows': 'u',
  'cells.insertCol': 'i',
  'cells.deleteCol': 'd',
  'cells.colWidth': 'w',
  'cells.hideCols': 'h',
  'cells.unhideCols': 'u',
  // Sheet tabs
  'sheet.insertBefore': 'i',
  'sheet.delete': 'd',
  'sheet.rename': 'r',
  'sheet.moveCopy': 'm',
  'sheet.viewCode': 'v',
  'review.protectSheet': 'p',
  'sheet.tabColor': 't',
  'sheet.hide': 'h',
  'sheet.unhide': 'u',
  'sheet.selectAll': 's',
  'sheet.ungroup': 'n',
  'view.formulaBar': 'b',
  // Reports
  'pivot.valueFormat': 't',
  'pivot.refresh': 'r',
  'pivot.delete': 'd',
  'menu.pivotSort': 's',
  'menu.pivotFilter': 't',
  'pivot.subtotalField': 'b',
  'menu.pivotExpand': 'e',
  'pivot.groupSelection': 'g',
  'pivot.ungroupSelection': 'u',
  'menu.pivotMove': 'm',
  'pivot.removeField': 'v',
  'menu.pivotSummarize': 'm',
  'menu.pivotShowAs': 'a',
  'pivot.showDetails': 'e',
  'pivot.fieldSettings': 'n',
  'pivot.options': 'o',
  'pivot.fieldList': 'd',
  // Tables
  'data.refresh': 'r',
  'menu.tableInsert': 'i',
  'menu.tableDelete': 'd',
  'menu.tableSelect': 'l',
  'menu.table': 'b',
  // Objects
  'shape.editText': 'x',
  'menu.group': 'g',
  'menu.order': 'r',
  'shape.link': 'h',
  'shape.openLink': 'o',
  'shape.removeLink': 'r',
  'shape.assignMacro': 'n',
  'shape.setDefault': 'd',
  'shape.formatPane': 'o',
  'chart.edit': 'd',
  'chart.saveTemplate': 's',
  'chart.selectData': 'e',
  'chart.move': 'v',
  'chart.format': 'f',
};

/** Letters inside the side menus, where they differ from those above. */
const SIDE_KEYS: Readonly<Record<string, MenuKeys>> = {
  'menu.filter': {
    'data.showAllData': 'e',
    'data.reapply': 'r',
    'filter.cellValue': 'v',
    'filter.cellColor': 'c',
    'filter.fontColor': 'f',
    'filter.icon': 'i',
  },
  'menu.sort': {
    'data.sortAsc': 's',
    'data.sortDesc': 'o',
    'sort.cellColor': 'c',
    'sort.fontColor': 'f',
    'sort.icon': 'i',
    'data.sort': 'u',
  },
  'menu.sparklines': {
    'sparkline.editData': 'e',
    'sparkline.editSingle': 's',
    'sparkline.group': 'g',
    'sparkline.ungroup': 'u',
    'sparkline.clear': 'c',
    'sparkline.clearGroup': 'l',
  },
  'menu.tableInsert': {
    'table.insertLeft': 'l',
    'table.insertRight': 'r',
    'table.insertAbove': 'a',
    'table.insertBelow': 'b',
  },
  'menu.tableDelete': { 'table.deleteColumns': 'c', 'table.deleteRows': 'r' },
  'menu.tableSelect': {
    'table.selectColumnData': 'c',
    'table.selectColumn': 'e',
    'table.selectRow': 'r',
  },
  'menu.table': {
    'tableDesign.totalsRow': 't',
    'tableDesign.convert': 'v',
    'tableDesign.altText': 'l',
  },
  'menu.pivotSort': { 'pivot.sortAsc': 's', 'pivot.sortDesc': 'd', 'pivot.moreSort': 'm' },
  'menu.pivotFilter': {
    'pivot.clearFilter': 'c',
    'pivot.keepItem': 'k',
    'pivot.hideItem': 'h',
    'pivot.moreFilters': 'l',
  },
  'menu.pivotExpand': {
    'pivot.expand': 'x',
    'pivot.collapse': 'o',
    'pivot.expandField': 'e',
    'pivot.collapseField': 'c',
  },
  'menu.pivotMove': {
    'pivot.moveFirst': 'b',
    'pivot.moveBefore': 'u',
    'pivot.moveAfter': 'd',
    'pivot.moveLast': 'e',
    'pivot.moveToRows': 'r',
    'pivot.moveToColumns': 'c',
  },
  'menu.pivotSummarize': {
    'pivot.sumBy.sum': 's',
    'pivot.sumBy.count': 'c',
    'pivot.sumBy.average': 'a',
    'pivot.sumBy.max': 'm',
    'pivot.sumBy.min': 'i',
    'pivot.sumBy.product': 'p',
  },
  'menu.pivotShowAs': {
    'pivot.showAs.normal': 'n',
    'pivot.showAs.percentOfTotal': 'g',
    'pivot.showAs.percentOfCol': 'c',
    'pivot.showAs.percentOfRow': 'r',
    'pivot.showAs.percent': 'o',
    'pivot.showAs.percentOfParentRow': 'p',
    'pivot.showAs.percentOfParentCol': 'a',
    'pivot.showAs.percentOfParent': 'e',
    'pivot.showAs.difference': 'd',
    'pivot.showAs.percentDiff': 'f',
    'pivot.showAs.runTotal': 't',
    'pivot.showAs.percentOfRunningTotal': 'u',
    'pivot.showAs.rankAscending': 's',
    'pivot.showAs.rankDescending': 'l',
    'pivot.showAs.index': 'i',
  },
  'menu.group': { 'arrange.group': 'g', 'arrange.ungroup': 'u' },
  'menu.order': {
    'arrange.front': 'r',
    'arrange.back': 'k',
    'arrange.forward': 'f',
    'arrange.backward': 'b',
  },
};

/** Letters of the paste pictures; one the menu uses already is left out. */
const PASTE_KEYS: Readonly<Record<string, string>> = {
  'edit.paste': 'p',
  'edit.pasteValues': 'v',
  'edit.pasteFormulas': 'f',
  'edit.pasteTranspose': 't',
  'edit.pasteFormats': 'r',
  'edit.pasteLink': 'n',
};

const CELL_MENUS: readonly SheetMenuContext[] = ['cell', 'table', 'rowHeader', 'columnHeader'];

/** The commands of Paste Options: all of them for copied cells, else what is on the clipboard. */
export const pasteWays = (context: SheetMenuContext, copied: boolean): readonly string[] =>
  copied && CELL_MENUS.includes(context) ? Object.keys(PASTE_KEYS) : ['edit.paste'];

/** The menu with its letters and with the ways to paste as pictures where Paste stood. */
export function dressMenu(
  lines: readonly MenuLine[],
  paste: {
    heading: string;
    icon: ReactNode;
    ways: readonly PasteWay[];
  },
): MenuLine[] {
  const keyed = withAccessKeys(
    lines.map((l) =>
      isEntry(l) && l.submenu
        ? { ...l, submenu: withAccessKeys(l.submenu, SIDE_KEYS[l.id] ?? {}) }
        : l,
    ),
    KEYS,
  );
  const at = keyed.findIndex((l) => isEntry(l) && l.id === 'edit.paste');
  const now = keyed[at];
  if (!now || !isEntry(now) || now.enabled === false) return keyed;
  const taken = new Set(
    keyed.flatMap((l) => (isEntry(l) && l !== now && l.accessKey ? [l.accessKey] : [])),
  );
  const ways = paste.ways.map((w) => {
    const key = PASTE_KEYS[w.id];
    return key && !taken.has(key) ? { ...w, accessKey: key } : w;
  });
  return [
    ...keyed.slice(0, at),
    ...pasteOptionLines(paste.heading, paste.icon, ways),
    ...keyed.slice(at + 1),
  ];
}
