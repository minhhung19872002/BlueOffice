// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { PivotActiveField, PivotInfo, TableInfo, TableStyleEntry } from '@blueoffice/platform';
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
const styleEntry = (name: string): TableStyleEntry => ({
  name,
  family: 'light',
  accent: 1,
  header: 'DDEBF7',
  headerFont: null,
  stripe: '',
  totals: null,
});
function all(
  language: 'en-US' | 'vi-VN' = 'en-US',
  run = vi.fn(),
  exec = vi.fn(async () => null),
  field: PivotActiveField | null = null,
  renameValue = vi.fn(),
  rename = vi.fn(),
) {
  const pivot = { name: 'Report1', style: { name: 'PivotStyleLight16' } } as PivotInfo;
  const tabs: RibbonTab[] = [
    ...pivotTabs(tools(language), {
      pivot,
      field,
      loadStyles: () => Promise.resolve(['PivotStyleLight15', 'PivotStyleLight16'].map(styleEntry)),
      renameValue,
      rename,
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
      [
        'Table Design',
        'Properties',
        'Tools',
        'Table Data',
        'Table Style Options',
        'Table Styles',
        'Automatic',
      ],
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

  it('mark the current PivotTable style and run the picked one', async () => {
    const { tabs, run } = all();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        {tabs[1]!.groups[2]!.items[0]!.render}
      </I18nextProvider>,
    );
    const other = await screen.findByRole('button', { name: 'Light 15' });
    expect(other.getAttribute('aria-pressed')).toBe('false');
    expect(screen.getByRole('button', { name: 'Light 16' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
    fireEvent.click(other);
    expect(run).toHaveBeenCalledWith('pivot.styleName.PivotStyleLight15');
    // The arrow opens the whole gallery.
    fireEvent.click(screen.getByTestId('pivot-styles'));
    fireEvent.click(await screen.findByTestId('pivot-style-PivotStyleLight16'));
    expect(run).toHaveBeenLastCalledWith('pivot.styleName.PivotStyleLight16');
    expect(screen.queryByTestId('pivot-style-gallery')).toBeNull();
  });

  it('show the active field and rename a value field', () => {
    const box = (field: PivotActiveField, renameValue = vi.fn()) => {
      cleanup();
      const { tabs } = all('en-US', vi.fn(), undefined, field, renameValue);
      render(
        <I18nextProvider i18n={createI18n('en-US')}>
          {tabs[0]!.groups[1]!.items[0]!.render}
        </I18nextProvider>,
      );
      return screen.getByLabelText<HTMLInputElement>('Active Field:');
    };
    expect(box({ name: 'Region', field: 0 }).readOnly).toBe(true);
    const rename = vi.fn();
    const value = box({ name: 'Sum of Sales', value: 1 }, rename);
    expect(value.value).toBe('Sum of Sales');
    fireEvent.change(value, { target: { value: 'Revenue' } });
    fireEvent.keyDown(value, { key: 'Enter' });
    fireEvent.blur(value);
    expect(rename.mock.calls).toEqual([[1, 'Revenue']]);
  });

  it('rename the report in its box; Escape and an empty name change nothing', () => {
    const rename = vi.fn();
    const { tabs } = all('en-US', vi.fn(), undefined, null, vi.fn(), rename);
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        {tabs[0]!.groups[0]!.items[0]!.render}
      </I18nextProvider>,
    );
    const box = screen.getByLabelText<HTMLInputElement>('PivotTable Name:');
    expect(box.value).toBe('Report1');
    fireEvent.change(box, { target: { value: 'x' } });
    fireEvent.keyDown(box, { key: 'Escape' });
    fireEvent.blur(box);
    fireEvent.change(box, { target: { value: ' ' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(rename).not.toHaveBeenCalled();
    fireEvent.change(box, { target: { value: ' Year ' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.blur(box);
    expect(rename.mock.calls).toEqual([['Year']]);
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
