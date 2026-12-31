// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ContextMenu,
  isEntry,
  menuSearch,
  pasteOptionLines,
  withAccessKeys,
  type MenuEntry,
  type MenuLine,
  type RibbonTab,
} from '../src';

afterEach(cleanup);

const entry = (id: string, label: string, more: Partial<MenuEntry> = {}): MenuEntry => ({
  id,
  label,
  onSelect: vi.fn(),
  ...more,
});
const show = (items: MenuLine[], more = {}) => {
  const onClose = vi.fn();
  render(<ContextMenu x={1} y={1} items={items} label="Menu" onClose={onClose} {...more} />);
  return onClose;
};
const key = (k: string) => fireEvent.keyDown(document.activeElement ?? window, { key: k });

describe('access keys', () => {
  it('are underlined; a unique one runs, a shared one goes from entry to entry', () => {
    const items = withAccessKeys(
      [entry('cut', 'Cut'), entry('copy', 'Copy'), entry('color', 'Color'), entry('x', 'Close')],
      { cut: 't', copy: 'c', color: 'c' },
    );
    const onClose = show(items);
    expect([...document.querySelectorAll('u')].map((u) => u.textContent)).toEqual(['t', 'C', 'C']);
    key('c');
    expect(document.activeElement?.textContent).toContain('Copy');
    key('c');
    expect(document.activeElement?.textContent).toContain('Color');
    expect(onClose).not.toHaveBeenCalled();
    key('t');
    expect((items[0] as MenuEntry).onSelect).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('a greyed entry does not run by its letter', () => {
    const items = withAccessKeys([entry('a', 'Alpha'), entry('g', 'Group', { enabled: false })], {
      g: 'g',
    });
    const onClose = show(items);
    key('g');
    expect((items[1] as MenuEntry).onSelect).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it('the letter of a submenu opens it, its own letters run there', () => {
    const pick = vi.fn();
    const items = withAccessKeys(
      [
        entry('one', 'One'),
        entry('front', 'Bring to Front', {
          submenu: [entry('forward', 'Bring Forward', { onSelect: pick })],
        }),
      ],
      { front: 'Fr', forward: 'f' },
    );
    show(items);
    expect(document.querySelector('u')?.previousSibling?.textContent).toBe('Bring to F');
    key('r');
    key('f');
    expect(pick).toHaveBeenCalledTimes(1);
  });

  it('a label of another language takes a letter of its own', () => {
    const lines = withAccessKeys(
      [entry('cut', 'Cắt'), entry('copy', 'Chép'), entry('del', 'Đổi')],
      { cut: 't', copy: 'c', del: 'x' },
    );
    expect(lines.map((l) => isEntry(l) && l.accessKey)).toEqual(['t', 'c', 'i']);
  });
});

describe('search in a menu', () => {
  const run = vi.fn();
  const tabs = [
    {
      id: 'home',
      label: 'Home',
      groups: [
        {
          id: 'g',
          label: 'Font',
          items: [entry('bold', 'Bold', { onSelect: run }), entry('italic', 'Italic')],
        },
      ],
    },
  ] as unknown as RibbonTab[];
  const search = menuSearch(tabs, { placeholder: 'Search the menus', noResults: 'Nothing' });

  it('leaves the keys to the entries until it is chosen', () => {
    show([entry('cut', 'Cut'), entry('copy', 'Copy')], { search });
    expect(document.activeElement?.textContent).toContain('Cut');
    key('ArrowUp');
    expect(document.activeElement).toBe(screen.getByTestId('menu-search'));
    key('ArrowDown');
    expect(document.activeElement?.textContent).toContain('Cut');
  });

  it('shows the commands found and runs one', () => {
    const behind = vi.fn();
    window.addEventListener('keydown', behind);
    const onClose = show([entry('cut', 'Cut')], { search });
    const field = screen.getByTestId('menu-search');
    fireEvent.focus(field);
    fireEvent.keyDown(field, { key: 'b' });
    fireEvent.change(field, { target: { value: 'bo' } });
    expect(screen.queryByText('Cut')).toBeNull();
    expect(screen.getByRole('menuitem').textContent).toContain('Bold');
    expect(field.getAttribute('aria-activedescendant')).toBe(screen.getByRole('menuitem').id);
    fireEvent.keyDown(field, { key: 'Enter' });
    expect(run).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(behind).not.toHaveBeenCalled();
    window.removeEventListener('keydown', behind);
  });

  it('leaves out what cannot run and shows no name twice', () => {
    const group = (label: string, items: unknown[]) => ({ id: label, label, items });
    const found = menuSearch(
      [
        {
          id: 'references',
          label: 'References',
          groups: [
            group('Contents', [entry('toc', 'Update Table'), entry('again', 'Update Table')]),
            group('Captions', [
              entry('figures', 'Update Table'),
              entry('index', 'Update Index', { enabled: false }),
            ]),
          ],
        },
      ] as unknown as RibbonTab[],
      { placeholder: '', noResults: '' },
    ).find('update');
    expect(found.map((e) => [e.id, e.label])).toEqual([
      ['toc', 'Update Table (Contents)'],
      ['figures', 'Update Table (Captions)'],
    ]);
  });

  it('says when nothing is found', () => {
    show([entry('cut', 'Cut')], { search });
    fireEvent.change(screen.getByTestId('menu-search'), { target: { value: 'zzz' } });
    expect(screen.getByRole('status').textContent).toBe('Nothing');
  });
});

describe('paste options', () => {
  it('are a heading and picture buttons with a name and a letter', () => {
    const paste = vi.fn();
    expect(pasteOptionLines('Paste Options:', null, [])).toEqual([]);
    show([
      ...pasteOptionLines('Paste Options:', <i />, [
        {
          id: 'keep',
          label: 'Keep Source Formatting',
          icon: <i />,
          accessKey: 'k',
          onSelect: paste,
        },
        { id: 'text', label: 'Text Only', icon: <i />, accessKey: 't', onSelect: vi.fn() },
      ]),
      entry('new', 'New'),
    ]);
    expect(screen.getByTestId('paste-options').textContent).toBe('Paste Options:');
    expect(screen.getByLabelText('Text Only')).toBeTruthy();
    key('k');
    expect(paste).toHaveBeenCalledTimes(1);
  });
});
