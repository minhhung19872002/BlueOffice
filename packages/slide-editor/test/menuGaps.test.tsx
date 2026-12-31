// @vitest-environment happy-dom
import '@blueoffice/i18n';
import {
  SLIDE_MENUS,
  SLIDE_SUBMENUS,
  hasIcon,
  isEntry,
  resolveMenu,
  withAccessKeys,
} from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BULLETS, NUMBERS } from '../src/bullets';
import { ChartFontDialog, chartFontPatch } from '../src/chartFont';
import { listLines, SLIDE_MENU_KEYS, withSubmenus } from '../src/slideMenus';

afterEach(cleanup);

const lines = (now?: { kind: 'number'; scheme: string }, onPick = vi.fn()) =>
  listLines(NUMBERS, {
    now,
    label: (s) => s,
    none: 'None',
    more: 'More',
    onPick,
    onMore: vi.fn(),
  });

describe('slide menu entries', () => {
  const asked: string[] = [];
  const lookup = withSubmenus((id) => ({ id, label: id, onSelect: vi.fn() }), {
    name: (id) => id,
    icon: (n) => {
      asked.push(n);
      return hasIcon(n) ? n : undefined;
    },
    layout: null,
    lists: { bullets: lines(), numbering: lines() },
    chartPart: 'Format Chart Area',
  });

  it('bullets, numbering, picture and chart data open a submenu', () => {
    for (const id of ['format.bullets', 'format.numbering', 'menu.changePicture', 'menu.chartData'])
      expect(lookup(id)?.submenu?.length, id).toBeGreaterThan(1);
    expect(lookup('chart.format')?.label).toBe('Format Chart Area');
    expect(SLIDE_SUBMENUS['menu.changePicture']).toContain('picture.changeClipboard');
  });

  it('entries have their picture', () => {
    const bare = Object.values(SLIDE_MENUS)
      .flatMap((m) => resolveMenu(m, lookup))
      .flatMap((l) => (isEntry(l) && !l.icon ? [l.id] : []));
    for (const id of [
      'design.formatBackground',
      'view.gridSettings',
      'format.sizePane',
      'format.objectPane',
      'shape.editText',
      'shape.editPoints',
      'slide.selectAll',
      'chart.font',
      'table.select.table',
    ])
      expect(bare).not.toContain(id);
  });

  it('every entry has a letter', () => {
    for (const m of Object.values(SLIDE_MENUS)) {
      const lines = withAccessKeys(resolveMenu(m, lookup), SLIDE_MENU_KEYS).filter(isEntry);
      expect(lines.filter((l) => !l.accessKey).map((l) => l.id)).toEqual([]);
    }
  });

  it('a library marks the format of the text and applies another', () => {
    const pick = vi.fn();
    const l = lines({ kind: 'number', scheme: 'romanUcPeriod' }, pick).filter(isEntry);
    expect(l.filter((e) => e.checked).map((e) => e.id)).toEqual(['list.romanUcPeriod']);
    l[1]!.onSelect();
    expect(pick).toHaveBeenCalledWith({ kind: 'number', scheme: 'arabicPeriod' });
    expect(BULLETS.length).toBeGreaterThan(3);
  });
});

describe('font of a chart', () => {
  it('sends only what changed', () => {
    const was = { color: 'tx1', font: null, size: 12 };
    expect(chartFontPatch(was, { font: '', size: 12, color: null })).toBeNull();
    expect(chartFontPatch(was, { font: 'Arimo', size: 14, color: null })).toEqual({
      text: { font: 'Arimo', size: 14 },
    });
  });

  it('applies the dialog', () => {
    const apply = vi.fn();
    const close = vi.fn();
    render(
      <ChartFontDialog
        text={{ color: null, font: null, size: null }}
        fonts={['Arimo']}
        onApply={apply}
        onClose={close}
      />,
    );
    fireEvent.change(screen.getByTestId('chart-font-size'), { target: { value: '20' } });
    fireEvent.click(screen.getByTestId('chart-font-ok'));
    expect(apply).toHaveBeenCalledWith({ text: { size: 20 } });
    expect(close).toHaveBeenCalled();
  });
});
