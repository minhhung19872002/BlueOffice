import type { SlideCommand, SlideEditResult } from '@blueoffice/platform';
import type { RibbonItem, RibbonTab } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { convertCase } from '../src/editing';
import {
  currentAnimation,
  homeTab,
  searchOnlyTab,
  stacked,
  type RibbonContext,
} from '../src/ribbonTabs';

const context = (over: Partial<RibbonContext> = {}): RibbonContext => ({
  t: ((key: string) => key) as RibbonContext['t'],
  item: ((id: string, label: string, icon: ReactNode, size: RibbonItem['size'] = 'large') => ({
    id,
    label,
    icon,
    size,
    onSelect: () => undefined,
  })) as RibbonContext['item'],
  state: { hasDeck: true, hasText: true, hasSelection: true } as RibbonContext['state'],
  edit: null,
  run: vi.fn<(cmd: SlideCommand) => void>(),
  exec: vi.fn(),
  slides: [0],
  ...over,
});

const home = () =>
  homeTab(context(), {
    painterOn: false,
    canCopy: false,
    fontBox: null,
    sizeBox: null,
    lineSpacings: [1, 1.5, 2],
    onClipboardPane: () => undefined,
  });

const groups = (tab: RibbonTab) => tab.groups.map((g) => g.id);
const commands = (tab: RibbonTab) =>
  tab.groups.flatMap((g) => g.items.flatMap((i) => [i.id, ...(i.menu ?? []).map((m) => m.id)]));

describe('BlueSlide ribbon tabs', () => {
  it('Home: files and undo are in the File screen and the title bar', () => {
    expect(groups(home())).toEqual([
      'clipboard',
      'slides',
      'font',
      'paragraph',
      'drawing',
      'find',
      'voice',
    ]);
  });

  it('Home: only the large buttons and Editing have names', () => {
    const small = (tab: RibbonTab) =>
      tab.groups
        .filter((g) => ['clipboard', 'slides', 'font', 'paragraph', 'drawing'].includes(g.id))
        .flatMap((g) => g.items.filter((i) => i.size === 'small'));
    expect(small(home()).length).toBeGreaterThan(20);
    for (const i of small(home())) {
      expect(i.labelled, i.id).toBe(false);
      expect(i.icon, i.id).toBeTruthy();
    }
  });

  it('Home: the slide commands without a button are in the menu of New slide', () => {
    const slides = home().groups.find((g) => g.id === 'slides')!;
    const menu = slides.items.find((i) => i.id === 'slide.new')!.menu!.map((m) => m.id);
    for (const id of ['slide.duplicate', 'slide.delete', 'slide.hide', 'slide.moveUp'])
      expect(menu).toContain(id);
  });

  it('commands that left the ribbon stay in the command search', () => {
    const ids = commands(searchOnlyTab(context()));
    expect(ids).toContain('format.superscript');
    expect(ids).toContain('format.subscript');
  });

  it('small buttons stand in columns except where a group has two rows', () => {
    const tab = stacked(home());
    for (const g of tab.groups) expect(!!g.smallColumns, g.id).toBe(!g.items.some((i) => i.row));
  });

  it('no command id twice in a tab', () => {
    for (const tab of [home(), stacked(home())]) {
      const ids = tab.groups.flatMap((g) => g.items.map((i) => i.id));
      expect(new Set(ids).size).toBe(ids.length);
    }
  });

  it('the animation shown is the one of the selected shape', () => {
    const edit = {
      selection: [{ id: 7 }],
      animations: [
        { shapeId: 3, effect: 'fade' },
        { shapeId: 7, effect: 'wipe' },
      ],
    } as unknown as SlideEditResult;
    expect(currentAnimation(edit)?.effect).toBe('wipe');
    expect(currentAnimation({ ...edit, selection: [] })).toBeNull();
    expect(currentAnimation(null)).toBeNull();
  });
});

describe('Change case', () => {
  it('handles Vietnamese letters', () => {
    const text = 'báo CÁO. đã xong';
    expect(convertCase(text, 'lower')).toBe('báo cáo. đã xong');
    expect(convertCase(text, 'upper')).toBe('BÁO CÁO. ĐÃ XONG');
    expect(convertCase(text, 'title')).toBe('Báo Cáo. Đã Xong');
    expect(convertCase(text, 'sentence')).toBe('Báo cáo. Đã xong');
    // A line break starts a sentence as a paragraph does.
    expect(convertCase('một\vhai\nba', 'sentence')).toBe('Một\vHai\nBa');
    expect(convertCase(text, 'toggle')).toBe('BÁO cáo. ĐÃ XONG');
  });
});
