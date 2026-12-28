// @vitest-environment happy-dom
import { createI18n } from '@blueoffice/i18n';
import { INITIAL_DRAW } from '@blueoffice/editor';
import { hasIcon, type RibbonItem } from '@blueoffice/ui';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { FUNCTION_CATEGORIES, recentFunctions, rememberFunction } from '../src/functionCategories';
import {
  accountingCode,
  CHART_FAMILIES,
  sheetRibbonTabs,
  type TabContext,
} from '../src/ribbonTabs';
import { functionsOf } from '../src/functionMenu';
import { SHEET_LESSONS } from '../src/lessons';
import { CHART_TYPES } from '../src/dialogs';

function tabs(patch: Partial<TabContext> = {}, language: 'en-US' | 'vi-VN' = 'en-US') {
  const i18n = createI18n(language);
  return sheetRibbonTabs({
    t: (key, options) => i18n.t(key, options ?? {}),
    item: (id, label, icon, size) => ({ id, label, icon, size, onSelect: () => undefined }),
    language,
    host: {} as TabContext['host'],
    updates: false,
    sheet: 0,
    revision: 0,
    exec: () => Promise.resolve(null),
    hasWorkbook: true,
    frameSelected: false,
    sheetProtected: false,
    hasNote: false,
    structureLocked: false,
    hasNames: true,
    frozen: false,
    windows: { title: 'Book1.xlsx', peers: [], switchTo: () => undefined },
    view: { gridlines: true, headings: true },
    background: false,
    insertFunction: () => undefined,
    insertName: () => undefined,
    circular: [],
    goToCell: () => undefined,
    shapes: { id: 'insert.shapes', label: 'Shapes', onSelect: () => undefined },
    wordArt: { id: 'insert.wordArtMenu', label: 'WordArt', icon: 'A', onSelect: () => undefined },
    draw: INITIAL_DRAW,
    inkHidden: false,
    capture: true,
    equation: (button) => button,
    ...patch,
  });
}
const groupsOf = (id: string, patch?: Partial<TabContext>) =>
  tabs(patch)
    .find((x) => x.id === id)!
    .groups.map((g) => g.label);
const find = (id: string, patch?: Partial<TabContext>): RibbonItem =>
  tabs(patch)
    .flatMap((x) => x.groups.flatMap((g) => g.items))
    .find((i) => i.id === id)!;

describe('ribbon tabs after Home', () => {
  it('Review and Data have the commands for shown notes, sharing, dictation and query properties', () => {
    const ids = (tab: string, group: number) =>
      tabs()
        .find((x) => x.id === tab)!
        .groups[group]!.items.map((i) => i.id);
    expect(ids('review', 4)).toEqual(['review.newNote', 'review.showNote', 'review.showAllNotes']);
    expect(ids('review', 5)).toContain('review.unshareWorkbook');
    expect(ids('review', 6)).toEqual(['review.hideInk']);
    expect(ids('review', 7)).toEqual(['review.readAloud', 'edit.dictate']);
    expect(ids('data', 1)).toEqual([
      'data.refreshAll',
      'data.queries',
      'data.properties',
      'data.editLinks',
    ]);
  });

  it('Help offers what is new only where the app can look for updates', () => {
    const ids = (updates: boolean) =>
      tabs({ updates })
        .find((x) => x.id === 'help')!
        .groups.flatMap((g) => g.items.map((i) => i.id));
    expect(ids(false)).toEqual(['help.search', 'options.shortcuts', 'help.training']);
    expect(ids(true)).toEqual([...ids(false), 'file.checkUpdates']);
  });

  it('every lesson step has a text', () => {
    // Both languages carry the same keys (checked in packages/i18n).
    const i18n = createI18n('en-US');
    for (const [lesson, steps] of Object.entries(SHEET_LESSONS))
      for (const key of ['title', ...steps.map((id) => id.replaceAll('.', '_'))])
        expect(i18n.exists(`training.lessons.${lesson}.${key}`), `${lesson}.${key}`).toBe(true);
  });

  it('come in the order of the desktop spreadsheet', () => {
    expect(tabs().map((x) => x.label)).toEqual([
      'Insert',
      'Draw',
      'Page Layout',
      'Formulas',
      'Data',
      'Review',
      'View',
      'Developer',
      'Help',
    ]);
    expect(groupsOf('data')).toEqual([
      'Get & Transform Data',
      'Queries & Connections',
      'Sort & Filter',
      'Data Tools',
      'Forecast',
      'Outline',
      'Analyze',
    ]);
    expect(groupsOf('page')).toEqual([
      'Themes',
      'Page Setup',
      'Scale to Fit',
      'Sheet Options',
      'Arrange',
    ]);
    expect(groupsOf('formulas')).toEqual([
      'Function Library',
      'Defined Names',
      'Formula Auditing',
      'Calculation',
    ]);
  });

  it.each(['en-US', 'vi-VN'] as const)('has a %s name for every button, menu and group', (lang) => {
    for (const tab of tabs({ frameSelected: true }, lang))
      for (const g of tab.groups) {
        expect(g.label, g.id).not.toMatch(/^sheetRibbon\./);
        for (const i of g.items.flatMap((x) => [x, ...(x.menu ?? [])]))
          expect(i.label, i.id).not.toMatch(/^(sheetRibbon|sheetEditor)\./);
      }
  });

  it('shows an icon on every button', () => {
    const bare = tabs({ frameSelected: true })
      .flatMap((x) => x.groups.flatMap((g) => g.items))
      .filter((i) => !i.render && !i.icon && !hasIcon(i.iconName ?? i.id));
    expect(bare.map((i) => i.id)).toEqual([]);
  });

  it('lists the open windows, this one checked', () => {
    const switchTo = vi.fn();
    const menu = find('window.switch', {
      windows: { title: 'Book1.xlsx', peers: [{ id: 'w2', title: '' }], switchTo },
    }).menu!;
    expect(menu.map((i) => [i.label, i.checked])).toEqual([
      ['1 Book1.xlsx', true],
      ['2 Untitled', false],
    ]);
    menu[1]!.onSelect();
    expect(switchTo).toHaveBeenCalledWith('w2');
  });

  it('offers every chart type in one family (the map has a button of its own)', () => {
    const inMenus = Object.values(CHART_FAMILIES).flat();
    expect([...inMenus, 'regionMap'].sort()).toEqual([...CHART_TYPES].sort());
  });

  it('shows the slicer commands only while a slicer is selected', () => {
    expect(find('slicer.settings')).toBeUndefined();
    expect(find('slicer.settings', { frameSelected: true })).toBeDefined();
  });

  it('has the page looks, comment steps and data tools of the desktop spreadsheet', () => {
    const ids = (tab: string, group: string) =>
      tabs()
        .find((x) => x.id === tab)!
        .groups.find((g) => g.id === group)!
        .items.map((i) => i.id);
    expect(ids('page', 'themes')).toEqual([
      'page.themes',
      'page.themeColors',
      'page.themeFonts',
      'page.themeEffects',
    ]);
    expect(ids('review', 'comments')).toEqual([
      'review.newComment',
      'review.deleteComment',
      'review.prevComment',
      'review.nextComment',
      'review.comments',
    ]);
    expect(ids('data', 'getData')).toEqual([
      'data.getData',
      'data.fromCsv',
      'data.fromWeb',
      'data.fromTable',
      'data.recentSources',
      'data.connections',
    ]);
    expect(groupsOf('insert')).toEqual(expect.arrayContaining(['Links', 'Text']));
    expect(find('page.background').label).toBe('Background');
    expect(find('page.background', { background: true }).label).toBe('Delete Background');
    for (const id of ['page.themes', 'page.themeColors', 'page.themeFonts', 'page.themeEffects'])
      expect(find(id).menuContent, id).toBeDefined();
  });

  it('reads Unfreeze while panes are frozen and Unprotect on a protected sheet', () => {
    const first = (patch?: Partial<TabContext>) => find('view.freezeMenu', patch).menu![0]!;
    expect(first().label).toBe('Freeze Panes');
    expect(first({ frozen: true })).toMatchObject({
      id: 'view.freezePanes',
      label: 'Unfreeze Panes',
    });
    expect(find('review.protectSheet', { sheetProtected: true }).label).toBe('Unprotect Sheet');
    expect(find('review.newNote', {}).label).toBe('New Note');
    const note = find('review.newNote', { hasNote: true });
    expect([note.label, note.menu?.[0]?.label]).toEqual(['Edit Note', 'Edit Note']);
  });

  it('View has what the desktop spreadsheet has there; the rest is in its menus', () => {
    expect(groupsOf('view')).toEqual(['Workbook Views', 'Show', 'Zoom', 'Window', 'Macros']);
    const ids = (id: string) => find(id).menu!.map((i) => i.id);
    expect(ids('view.customViews')).toContain('view.tempViews');
    expect(ids('script.viewMacros')).toEqual([
      'script.viewMacros',
      'script.record',
      'script.editor',
      'script.convertVba',
    ]);
    expect(ids('data.group')).toContain('view.outlineSymbols');
    expect(find('view.showFormulas')).toBeDefined();
  });

  it('Formula Auditing and Calculation have the menus of the desktop spreadsheet', () => {
    expect(find('formulas.removeArrows').menu!.map((i) => i.label)).toEqual([
      'Remove Arrows',
      'Remove Precedent Arrows',
      'Remove Dependent Arrows',
    ]);
    const goToCell = vi.fn();
    const at = { sheet: 0, row: 1, col: 2, label: 'Sheet1!C2' };
    const errors = find('formulas.errorCheck', { circular: [at], goToCell }).menu!;
    expect(errors.map((i) => i.label)).toEqual([
      'Error Checking',
      'Trace Error',
      'Circular Reference: Sheet1!C2',
    ]);
    errors[2]!.onSelect();
    expect(goToCell).toHaveBeenCalledWith(at);
    expect(
      find('formulas.calcOptions')
        .menu!.slice(0, 3)
        .map((i) => i.label),
    ).toEqual(['Automatic', 'Automatic Except for Data Tables', 'Manual']);
    expect(find('formulas.useInFormula').menuContent).toBeDefined();
  });

  it('a function of a category menu goes into the cell', () => {
    const insertFunction = vi.fn();
    const menu = find('formula.catLogical', { insertFunction }).menu!;
    menu.find((i) => i.label === 'IFERROR')!.onSelect();
    expect(insertFunction).toHaveBeenCalledWith('IFERROR');
  });
});

describe('menus found beside the reference', () => {
  const labels = (id: string) => find(id).menu!.map((i) => i.label);
  it('has Apply Names, the refresh of one query and the paper sizes', () => {
    expect(labels('formulas.defineName')).toEqual(['Define Name', 'Apply Names…']);
    expect(labels('data.refreshAll')).toContain('Refresh This Query');
    expect(labels('page.size').at(-1)).toBe('More Paper Sizes…');
    expect(labels('page.printArea')).toContain('Add to Print Area');
    expect(labels('review.checkDocument')).toEqual([
      'Check Accessibility',
      'Alt Text…',
      'Unmerge Cells',
    ]);
  });
  it('Use in Formula needs a name', () => {
    expect(find('formulas.useInFormula').enabled).toBe(true);
    expect(find('formulas.useInFormula', { hasNames: false }).enabled).toBe(false);
  });
  it('More Functions opens the other categories with all their functions', () => {
    const insertFunction = vi.fn();
    const close = vi.fn();
    render(<>{find('formula.catMore', { insertFunction }).menuContent!(close)}</>);
    fireEvent.click(screen.getByRole('menuitem', { name: 'Statistical' }));
    expect(functionsOf('stat').length).toBeGreaterThan(90);
    fireEvent.click(screen.getByRole('menuitem', { name: 'STDEV.S' }));
    expect(insertFunction).toHaveBeenCalledWith('STDEV.S');
    expect(close).toHaveBeenCalled();
  });
});

describe('accounting formats', () => {
  it('put the symbol where the currency writes it', () => {
    expect(accountingCode('Usd')).toBe(
      '_-[$$-409]* #,##0.00_-;-[$$-409]* #,##0.00_-;_-[$$-409]* "-"??_-;_-@_-',
    );
    expect(accountingCode('Vnd')).toBe(
      '_-* #,##0 [$₫-42A]_-;-* #,##0 [$₫-42A]_-;_-* "-" [$₫-42A]_-;_-@_-',
    );
  });
});

describe('recently used functions', () => {
  beforeEach(() => localStorage.clear());

  it('starts with common ones and puts the last one inserted first', () => {
    expect(recentFunctions()[0]).toBe('SUM');
    rememberFunction('XLOOKUP');
    expect(recentFunctions().slice(0, 2)).toEqual(['XLOOKUP', 'SUM']);
    for (const n of FUNCTION_CATEGORIES.date) rememberFunction(n);
    expect(recentFunctions()).toHaveLength(10);
  });

  it('ignores a broken stored list', () => {
    localStorage.setItem('blueoffice.sheet.recentFunctions', '{"a":1');
    expect(recentFunctions()[0]).toBe('SUM');
    localStorage.setItem('blueoffice.sheet.recentFunctions', '["=HACK(",3]');
    expect(recentFunctions()[0]).toBe('SUM');
  });
});

describe('Insert', () => {
  const ids = (patch?: Partial<TabContext>) =>
    tabs(patch)
      .find((x) => x.id === 'insert')!
      .groups.flatMap((g) => g.items.map((i) => i.id));
  it('has equations, and pictures of the screen only where it can be captured', () => {
    expect(ids()).toEqual(expect.arrayContaining(['insert.equation', 'insert.screenshot']));
    expect(ids({ capture: false })).not.toContain('insert.screenshot');
  });
});
