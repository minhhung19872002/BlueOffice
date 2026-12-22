// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { PivotInfo, TableInfo } from '@blueoffice/platform';
import { hasIcon, type RibbonTab } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { pivotTabs, tableDesignTab } from '../src/contextTabs';
import type { RibbonTools } from '../src/ribbonTabs';

afterEach(cleanup);

const table = { index: 1, name: 'Sales', style: null } as TableInfo;
const tools = (language: 'en-US' | 'vi-VN'): RibbonTools => {
  const i18n = createI18n(language);
  return {
    t: (key, options) => i18n.t(key, options ?? {}),
    item: (id, label, icon, size) => ({ id, label, icon, size, onSelect: () => undefined }),
  };
};
function all(language: 'en-US' | 'vi-VN' = 'en-US', run = vi.fn(), exec = vi.fn(async () => null)) {
  const pivot = { style: { name: 'PivotStyleLight16' } } as PivotInfo;
  const tabs: RibbonTab[] = [
    ...pivotTabs(tools(language), {
      pivot,
      styles: ['PivotStyleLight15', 'PivotStyleLight16'],
      run,
    }),
    tableDesignTab(tools(language), {
      table,
      sheet: 2,
      exec,
      loadStyles: () => Promise.resolve([]),
      run,
    }),
  ];
  return { tabs, run, exec };
}

describe('contextual tabs', () => {
  it('group the commands as the desktop spreadsheet does', () => {
    const { tabs } = all();
    expect(tabs.map((x) => [x.label, ...x.groups.map((g) => g.label)])).toEqual([
      [
        'PivotTable Analyze',
        'PivotTable',
        'Active Field',
        'Group',
        'Filter',
        'Data',
        'Actions',
        'Calculations',
        'Tools',
        'Show',
      ],
      ['PivotTable Design', 'Layout', 'PivotTable Style Options', 'PivotTable Styles'],
      ['Table Design', 'Properties', 'Tools', 'Table Style Options', 'Table Styles', 'Automatic'],
    ]);
  });

  it.each(['en-US', 'vi-VN'] as const)('have a %s name for every button and menu', (language) => {
    for (const i of all(language).tabs.flatMap((x) => x.groups.flatMap((g) => g.items)))
      for (const x of [i, ...(i.menu ?? [])])
        expect(x.label, x.id).not.toMatch(/^(sheetRibbon|sheetEditor|tableDesign)\./);
  });

  it('show an icon on every button that is not a check box', () => {
    const bare = all()
      .tabs.flatMap((x) => x.groups.flatMap((g) => g.items))
      .filter((i) => !i.render && !i.checkbox && !i.icon && !hasIcon(i.iconName ?? i.id));
    expect(bare.map((i) => i.id)).toEqual([]);
  });

  it('mark the current PivotTable style and run the picked one', () => {
    const { tabs, run } = all();
    const menu = tabs[1]!.groups[2]!.items[0]!.menu!;
    expect(menu.map((i) => [i.label, i.checked])).toEqual([
      ['Light 15', false],
      ['Light 16', true],
    ]);
    menu[0]!.onSelect();
    expect(run).toHaveBeenCalledWith('pivot.styleName.PivotStyleLight15');
  });

  it('rename the table in its box', () => {
    const { tabs, exec } = all();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        {tabs[2]!.groups[0]!.items[0]!.render}
      </I18nextProvider>,
    );
    const box = screen.getByLabelText<HTMLInputElement>('Table Name:');
    fireEvent.change(box, { target: { value: 'Other' } });
    fireEvent.keyDown(box, { key: 'Escape' });
    expect(box.value).toBe('Sales');
    fireEvent.blur(box);
    expect(exec).not.toHaveBeenCalled();
    fireEvent.change(box, { target: { value: 'Stock' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.blur(box);
    expect(exec).toHaveBeenCalledTimes(1);
    expect(exec).toHaveBeenCalledWith({
      cmd: 'tableUpdate',
      sheet: 2,
      table: 1,
      name: 'Stock',
    });
  });
});
