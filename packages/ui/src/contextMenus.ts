/**
 * Context menus of the three apps (CORE-UI-003): which registry commands a right click (or
 * Shift+F10) offers for what is under the pointer. The menus are data; the commands, labels,
 * enabled / checked state and shortcuts come from the ribbon items (which read the command
 * registry), so a menu never runs something the ribbon would refuse.
 */
import type { MenuEntry, MenuLine } from './ContextMenu';
import type { RibbonTab } from './Ribbon';

/** `-` separates groups of a menu. */
export type MenuSpec = readonly string[];

export type DocMenuContext =
  | 'text'
  | 'list'
  | 'field'
  | 'note'
  | 'equation'
  | 'table'
  | 'cells'
  | 'picture'
  | 'shape'
  | 'header'
  | 'comment'
  | 'spelling';
export type SheetMenuContext =
  | 'cell'
  | 'table'
  | 'pivot'
  | 'rowHeader'
  | 'columnHeader'
  | 'sheetTab'
  | 'formulaBar'
  | 'chart'
  | 'picture'
  | 'shape';
export type SlideMenuContext =
  'shape' | 'text' | 'picture' | 'table' | 'chart' | 'thumbnail' | 'section' | 'canvas';

/** Links of the slide editor: open / remove are left out where there is no link. */
const SLIDE_LINKS = ['-', 'insert.link', 'link.open', 'link.remove'] as const;

const CLIPBOARD = ['edit.cut', 'edit.copy', 'edit.paste'] as const;

const FONT_PARAGRAPH = ['format.fontDialog', 'format.paragraphDialog'] as const;
/** Synonyms (added by the editor before) translate, the link commands, a new comment. */
const TEXT_END = [
  'review.translate',
  '-',
  'insert.link',
  'insert.openLink',
  'insert.removeLink',
  '-',
  'review.newComment',
] as const;

/** What the menu of any text has first after the clipboard on a field. */
export const DOC_FIELD_LINES = [
  'references.updateFields',
  'fields.edit',
  'fields.toggleOne',
  '-',
] as const;

/** Entries of a BlueDoc menu that open a menu of these commands. */
export const DOC_SUBMENUS: Readonly<Record<string, MenuSpec>> = {
  'menu.tableInsert': [
    'table.insertColumnLeft',
    'table.insertColumnRight',
    'table.insertRowAbove',
    'table.insertRowBelow',
    'table.insertCell',
  ],
  'menu.tableDelete': [
    'table.deleteCell',
    'table.deleteColumn',
    'table.deleteRow',
    'table.deleteTable',
  ],
  'menu.autoFit': ['table.autoFitContents', 'table.autoFitWindow', 'table.autoFitFixed'],
  'menu.front': ['picture.order.front', 'picture.order.forward', 'picture.wrap.inFront'],
  'menu.back': ['picture.order.back', 'picture.order.backward', 'picture.wrap.behind'],
  'menu.group': ['arrange.group', 'arrange.ungroup'],
  'menu.wrap': [
    'picture.wrap.inline',
    'picture.wrap.square',
    'picture.wrap.tight',
    'picture.wrap.through',
    'picture.wrap.topAndBottom',
    'picture.wrap.behind',
    'picture.wrap.inFront',
    '-',
    'picture.wrapPoints',
    'picture.wrapOptions',
  ],
};

export const DOC_MENUS: Record<DocMenuContext, MenuSpec> = {
  // The order of word processors: clipboard, font and paragraph, then what the text offers.
  text: [...CLIPBOARD, 'edit.pasteSpecial', '-', ...FONT_PARAGRAPH, '-', ...TEXT_END],
  list: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    'format.setNumberingValue',
    'format.restartNumbering',
    'format.continueNumbering',
    '-',
    ...FONT_PARAGRAPH,
    '-',
    ...TEXT_END,
  ],
  // A generated table (contents, figures, index…).
  field: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    'references.updateFields',
    'fields.edit',
    'fields.toggleOne',
    '-',
    ...FONT_PARAGRAPH,
    '-',
    ...TEXT_END,
  ],
  note: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    ...FONT_PARAGRAPH,
    '-',
    'references.noteDialog',
    'references.convertNotes',
    '-',
    ...TEXT_END,
  ],
  equation: [
    ...CLIPBOARD,
    '-',
    'equation.professional',
    'equation.linear',
    'equation.save',
    '-',
    ...FONT_PARAGRAPH,
  ],
  // The spelling suggestions come first (added by the editor), then the text commands.
  spelling: [...CLIPBOARD, '-', 'format.fontDialog', 'review.newComment', 'review.language'],
  table: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    'menu.tableInsert',
    'menu.tableDelete',
    'table.splitCell',
    '-',
    'table.bordersDialog',
    'table.textDirection',
    'table.properties',
    '-',
    ...TEXT_END,
  ],
  // Several cells are selected.
  cells: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    'menu.tableInsert',
    'menu.tableDelete',
    'table.mergeCells',
    'table.distributeRows',
    'table.distributeColumns',
    '-',
    'table.bordersDialog',
    'menu.autoFit',
    'table.textDirection',
    'references.insertCaption',
    'table.properties',
    '-',
    'review.newComment',
  ],
  picture: [
    ...CLIPBOARD,
    '-',
    'picture.change',
    'picture.reset',
    'picture.customCrop',
    '-',
    'menu.group',
    'menu.front',
    'menu.back',
    '-',
    'insert.link',
    'insert.openLink',
    'insert.removeLink',
    'shape.savePicture',
    '-',
    'references.insertCaption',
    'menu.wrap',
    'picture.altText',
    '-',
    'picture.sizeDialog',
    'picture.adjust',
    '-',
    'review.newComment',
  ],
  shape: [
    ...CLIPBOARD,
    '-',
    'smartart.edit',
    'object.edit',
    'object.updateLinks',
    'shape.editText',
    'shape.editPoints',
    '-',
    'menu.group',
    'menu.front',
    'menu.back',
    '-',
    'insert.link',
    'insert.openLink',
    'insert.removeLink',
    'shape.savePicture',
    '-',
    'references.insertCaption',
    'menu.wrap',
    'picture.altText',
    '-',
    'shape.setDefault',
    'picture.sizeDialog',
    'shape.formatPane',
    '-',
    'review.newComment',
  ],
  header: [
    ...CLIPBOARD,
    '-',
    ...FONT_PARAGRAPH,
    '-',
    'insert.pageNumber',
    'hf.linkToPrevious',
    '-',
    'insert.header',
    'insert.footer',
    'hf.close',
  ],
  comment: [
    'review.resolveComment',
    'review.deleteComment',
    '-',
    'review.previousComment',
    'review.nextComment',
    '-',
    'review.newComment',
    'review.comments',
  ],
};

/** Links of a cell: open and remove are left out where there is no link. */
const CELL_LINKS = ['insert.link', 'link.open', 'link.remove'] as const;
const CELL_NOTES = [
  'review.newComment',
  'review.newNote',
  'review.deleteNote',
  'review.showNote',
] as const;

/** `menu.*` are side menus, filled by the editor (`sheetMenus.ts`). */
export const SHEET_MENUS: Record<SheetMenuContext, MenuSpec> = {
  cell: [
    ...CLIPBOARD,
    'menu.paste',
    'edit.pasteSpecial',
    '-',
    // Insert… / Delete… ask how the other cells shift (or take whole rows / columns).
    'cells.insert',
    'cells.delete',
    'edit.clear',
    '-',
    'format.quickAnalysis',
    'menu.sparklines',
    'menu.filter',
    'menu.sort',
    '-',
    'data.fromTable',
    '-',
    ...CELL_NOTES,
    '-',
    'format.cells',
    'edit.pickFromList',
    'formulas.defineName',
    '-',
    ...CELL_LINKS,
  ],
  // A cell of a table: its rows and columns instead of those of the sheet.
  table: [
    ...CLIPBOARD,
    'menu.paste',
    'edit.pasteSpecial',
    '-',
    'data.refresh',
    'menu.tableInsert',
    'menu.tableDelete',
    'menu.tableSelect',
    'edit.clear',
    '-',
    'format.quickAnalysis',
    'menu.sparklines',
    'menu.sort',
    'menu.filter',
    'menu.table',
    '-',
    'data.fromTable',
    '-',
    ...CELL_NOTES,
    '-',
    'format.cells',
    'edit.pickFromList',
    '-',
    ...CELL_LINKS,
  ],
  pivot: [
    'edit.copy',
    'format.cells',
    'pivot.valueFormat',
    '-',
    'pivot.refresh',
    '-',
    'menu.pivotSort',
    'menu.pivotFilter',
    'pivot.subtotalField',
    'menu.pivotExpand',
    '-',
    'pivot.groupSelection',
    'pivot.ungroupSelection',
    'menu.pivotMove',
    '-',
    'pivot.removeField',
    'menu.pivotSummarize',
    'menu.pivotShowAs',
    'pivot.showDetails',
    '-',
    'pivot.fieldSettings',
    'pivot.options',
    'pivot.delete',
    'pivot.fieldList',
  ],
  rowHeader: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    'cells.insertRow',
    'cells.deleteRow',
    'edit.clear',
    '-',
    'format.cells',
    'cells.rowHeight',
    'cells.autofitRow',
    'cells.hideRows',
    'cells.unhideRows',
  ],
  columnHeader: [
    ...CLIPBOARD,
    'edit.pasteSpecial',
    '-',
    'cells.insertCol',
    'cells.deleteCol',
    'edit.clear',
    '-',
    'format.cells',
    'cells.colWidth',
    'cells.autofitCol',
    'cells.hideCols',
    'cells.unhideCols',
  ],
  // `sheet.tabColor` is a local action of the editor (it opens the tab colour palette).
  sheetTab: [
    'sheet.insertBefore',
    'sheet.delete',
    'sheet.rename',
    'sheet.moveCopy',
    'sheet.viewCode',
    'review.protectSheet',
    'sheet.tabColor',
    '-',
    'sheet.hide',
    'sheet.unhide',
    '-',
    'sheet.selectAll',
    'sheet.ungroup',
  ],
  formulaBar: [...CLIPBOARD, '-', 'format.cells', 'edit.pickFromList', '-', 'view.formulaBar'],
  chart: [
    ...CLIPBOARD,
    '-',
    'chart.edit',
    'chart.saveTemplate',
    'chart.selectData',
    'chart.move',
    '-',
    'menu.order',
    '-',
    'shape.assignMacro',
    '-',
    'chart.altText',
    'chart.format',
    '-',
    'chart.delete',
  ],
  // A picture, shape or group over the cells.
  shape: [
    ...CLIPBOARD,
    '-',
    'shape.editText',
    'equation.edit',
    '-',
    'menu.group',
    'menu.order',
    '-',
    'shape.link',
    'shape.openLink',
    'shape.removeLink',
    '-',
    'shape.assignMacro',
    'shape.setDefault',
    '-',
    'edit.clear',
    '-',
    'shape.altText',
    'shape.formatPane',
  ],
  picture: [...CLIPBOARD, '-', 'cell.pictureAltText', 'edit.clear', '-', 'format.cells'],
};

/** Entries of a BlueSlide menu that open a menu of these commands. */
export const SLIDE_SUBMENUS: Readonly<Record<string, MenuSpec>> = {
  'menu.group': ['arrange.group', 'arrange.ungroup', 'arrange.regroup'],
  'menu.front': ['arrange.front', 'arrange.forward'],
  'menu.back': ['arrange.back', 'arrange.backward'],
  'menu.tableInsert': [
    'table.insertColLeft',
    'table.insertColRight',
    'table.insertRowAbove',
    'table.insertRowBelow',
  ],
  'menu.tableDelete': ['table.deleteCols', 'table.deleteRows', 'table.deleteTable'],
  'menu.tableSelect': ['table.select.table', 'table.select.column', 'table.select.row'],
};

/** Commands of the BlueSlide menus that are about some objects only: left out where they
 * cannot run. */
export const SLIDE_MENU_OPTIONAL: ReadonlySet<string> = new Set([
  'smartart.edit',
  'media.play',
  'media.trim',
  'shape.editText',
  'shape.editPoints',
  'shape.setDefault',
  'slide.pasteKeep',
]);

const SLIDE_PASTE = [...CLIPBOARD, 'edit.pasteOptions'] as const;
const SLIDE_ORDER = ['menu.group', 'menu.front', 'menu.back'] as const;

export const SLIDE_MENUS: Record<SlideMenuContext, MenuSpec> = {
  shape: [
    ...SLIDE_PASTE,
    '-',
    'smartart.edit',
    'media.play',
    'media.trim',
    'shape.editText',
    'shape.editPoints',
    '-',
    ...SLIDE_ORDER,
    ...SLIDE_LINKS,
    '-',
    'shape.savePicture',
    '-',
    'review.translate',
    '-',
    'format.fill',
    'format.line',
    '-',
    'format.altText',
    'shape.setDefault',
    'format.sizePane',
    'format.objectPane',
    '-',
    'review.newComment',
  ],
  // Synonyms of the word (added by the editor) come last.
  text: [
    ...SLIDE_PASTE,
    '-',
    'format.fontDialog',
    'format.paragraphDialog',
    'format.bullets',
    'format.numbering',
    '-',
    'menu.smartart',
    ...SLIDE_LINKS,
    '-',
    'review.translate',
    '-',
    'format.objectPane',
    '-',
    'review.newComment',
  ],
  picture: [
    ...SLIDE_PASTE,
    '-',
    'picture.change',
    '-',
    ...SLIDE_ORDER,
    ...SLIDE_LINKS,
    '-',
    'shape.savePicture',
    '-',
    'format.altText',
    'format.sizePane',
    'picture.adjust',
    '-',
    'review.newComment',
  ],
  table: [
    ...SLIDE_PASTE,
    '-',
    'format.fontDialog',
    'format.bullets',
    'format.numbering',
    ...SLIDE_LINKS,
    '-',
    'review.translate',
    '-',
    'menu.tableInsert',
    'menu.tableDelete',
    '-',
    'table.merge',
    'table.split',
    '-',
    'menu.tableSelect',
    '-',
    'format.altText',
    'format.objectPane',
    '-',
    'review.newComment',
  ],
  chart: [
    ...SLIDE_PASTE,
    '-',
    'chart.reset',
    '-',
    'chart.changeType',
    'chart.saveTemplate',
    'chart.edit',
    '-',
    ...SLIDE_ORDER,
    '-',
    'shape.savePicture',
    '-',
    'format.altText',
    'format.sizePane',
    'chart.format',
    '-',
    'review.newComment',
  ],
  thumbnail: [
    'slide.cut',
    'slide.copy',
    'slide.paste',
    'slide.pasteKeep',
    '-',
    'slide.new',
    'slide.duplicate',
    'slide.delete',
    'slide.hide',
    'section.add',
    '-',
    'slide.layout',
    'slide.reset',
    '-',
    'design.formatBackground',
    '-',
    'show.fromCurrent',
    '-',
    'review.newComment',
  ],
  section: [
    'section.rename',
    '-',
    'section.remove',
    'section.removeWithSlides',
    'section.removeAll',
    '-',
    'section.moveUp',
    'section.moveDown',
    '-',
    'section.collapseAll',
    'section.expandAll',
  ],
  canvas: [
    'edit.paste',
    'edit.pasteOptions',
    '-',
    'slide.new',
    'slide.duplicate',
    'slide.delete',
    'slide.hide',
    '-',
    'slide.layout',
    'slide.reset',
    '-',
    'view.gridSettings',
    'view.ruler',
    '-',
    'design.formatBackground',
    '-',
    'show.fromCurrent',
    '-',
    'review.newComment',
  ],
};

/** Every menu, by app. */
export const CONTEXT_MENUS = { doc: DOC_MENUS, sheet: SHEET_MENUS, slide: SLIDE_MENUS } as const;

/** Resolves a command id to a menu entry (undefined: the app has no such command). */
export type MenuLookup = (id: string) => MenuEntry | undefined;

/**
 * The menu lines of a spec: unknown commands are left out, separators collapse (none at the
 * start, the end, or twice in a row).
 */
export function resolveMenu(spec: MenuSpec, lookup: MenuLookup): MenuLine[] {
  const out: MenuLine[] = [];
  for (const id of spec) {
    if (id === '-') {
      if (out.length && !('separator' in out[out.length - 1]!)) out.push({ separator: true });
      continue;
    }
    const e = lookup(id);
    if (e) out.push(e);
  }
  while (out.length && 'separator' in out[out.length - 1]!) out.pop();
  return out;
}

/**
 * Lookup over the ribbon items (every tab, contextual ones included; first occurrence wins),
 * then `fallback` for commands the ribbon does not show. Custom controls (comboboxes) are
 * skipped: a menu only holds plain commands.
 */
export function ribbonMenuLookup(tabs: readonly RibbonTab[], fallback?: MenuLookup): MenuLookup {
  const byId = new Map<string, MenuEntry>();
  for (const tab of tabs)
    for (const group of tab.groups) {
      for (const item of group.items.flatMap((i) => [i, ...(i.menu ?? [])])) {
        if (
          item.render ||
          item.menuOnly ||
          byId.has(item.id) ||
          !item.label ||
          item.label === item.id
        )
          continue;
        byId.set(item.id, {
          id: item.id,
          label: item.label,
          iconName: item.iconName,
          shortcut: item.shortcut,
          enabled: item.enabled !== false,
          checked: item.checked,
          onSelect: item.onSelect,
        });
      }
      const l = group.launcher;
      if (l && !byId.has(l.id)) byId.set(l.id, { id: l.id, label: l.label, onSelect: l.onSelect });
    }
  return (id) => byId.get(id) ?? fallback?.(id);
}

/** Lookup over a registry-like object: commands it has, labelled by `label` (null: skip). */
export function registryMenuLookup<S>(
  registry: {
    has(id: string): boolean;
    isEnabled(id: string, s: S): boolean;
    get(id: string): { shortcut?: string } | undefined;
  },
  state: () => S,
  label: (id: string) => string | null,
  run: (id: string) => void,
): MenuLookup {
  return (id) => {
    if (!registry.has(id)) return undefined;
    const text = label(id);
    if (!text) return undefined;
    return {
      id,
      label: text,
      shortcut: registry.get(id)?.shortcut,
      enabled: registry.isEnabled(id, state()),
      onSelect: () => run(id),
    };
  };
}
