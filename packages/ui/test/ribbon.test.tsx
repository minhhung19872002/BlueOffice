// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { commandsOf, Popover, Ribbon, type RibbonItem } from '../src';

afterEach(cleanup);

describe('Ribbon', () => {
  it('stacks named small buttons in a column when the group asks for it', () => {
    const small = (id: string, labelled: boolean) => ({
      id,
      label: id,
      size: 'small' as const,
      labelled,
      onSelect: () => {},
    });
    const columns = (labelled: boolean) => {
      const { container, unmount } = render(
        <Ribbon
          tabs={[
            {
              id: 'home',
              label: 'Home',
              groups: [
                {
                  id: 'editing',
                  label: 'Editing',
                  smallColumns: true,
                  items: ['x.a', 'x.b', 'x.c'].map((id) => small(id, labelled)),
                },
              ],
            },
          ]}
        />,
      );
      const n = container.querySelectorAll('[class*="smallColumn"]').length;
      unmount();
      return n;
    };
    expect(columns(true)).toBe(1);
    expect(columns(false)).toBe(0);
  });

  it('splits a large button with a menu: the icon runs it, the name opens the menu', () => {
    const paste = vi.fn();
    const special = vi.fn();
    const { container } = render(
      <Ribbon
        tabs={[
          {
            id: 'home',
            label: 'Home',
            groups: [
              {
                id: 'clipboard',
                label: 'Clipboard',
                items: [
                  {
                    id: 'edit.paste',
                    label: 'Paste',
                    onSelect: paste,
                    menu: [{ id: 'edit.pasteSpecial', label: 'Paste Special', onSelect: special }],
                  },
                ],
              },
            ],
          },
        ]}
      />,
    );
    fireEvent.click(container.querySelector('button[data-command="edit.paste"]')!);
    expect(paste).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByTestId('edit.paste-menu'));
    fireEvent.click(document.querySelector('button[data-command="edit.pasteSpecial"]')!);
    expect(special).toHaveBeenCalledTimes(1);
    expect(paste).toHaveBeenCalledTimes(1);
  });

  describe('small buttons with a menu', () => {
    const show = (item: Partial<RibbonItem>) => {
      const run = vi.fn();
      const { container } = render(
        <Ribbon
          tabs={[
            {
              id: 'home',
              label: 'Home',
              groups: [
                {
                  id: 'cells',
                  label: 'Cells',
                  items: [
                    {
                      id: 'x.main',
                      label: 'Insert',
                      size: 'small',
                      labelled: true,
                      onSelect: run,
                      ...item,
                    },
                  ],
                },
              ],
            },
          ]}
        />,
      );
      return { run, button: (id: string) => container.querySelector(`[data-command="${id}"]`)! };
    };
    const choice = (onSelect: () => void): RibbonItem[] => [
      { id: 'x.choice', label: 'Rows', onSelect },
    ];

    it('split: the button runs, the arrow opens the menu', () => {
      const pick = vi.fn();
      const { run, button } = show({ menu: choice(pick) });
      fireEvent.click(button('x.main'));
      expect(run).toHaveBeenCalledTimes(1);
      fireEvent.click(screen.getByTestId('x.main-menu'));
      fireEvent.click(document.querySelector('[data-command="x.choice"]')!);
      expect(pick).toHaveBeenCalledTimes(1);
      expect(run).toHaveBeenCalledTimes(1);
      expect(document.querySelector('[data-command="x.choice"]')).toBeNull();
    });

    it('split with an arrow command: the arrow runs it', () => {
      const open = vi.fn();
      const { run, button } = show({
        arrow: { id: 'x.arrow', label: 'Insert options', onSelect: open },
      });
      expect(button('x.arrow').getAttribute('aria-haspopup')).toBe('menu');
      fireEvent.click(button('x.arrow'));
      expect(open).toHaveBeenCalledTimes(1);
      expect(run).not.toHaveBeenCalled();
    });

    it('dropdown: the whole button opens the menu', () => {
      const pick = vi.fn();
      const { run, button } = show({ dropdown: true, menu: choice(pick) });
      fireEvent.click(button('x.main'));
      expect(run).not.toHaveBeenCalled();
      fireEvent.click(document.querySelector('[data-command="x.choice"]')!);
      expect(pick).toHaveBeenCalledTimes(1);
    });
  });

  it('commandsOf unfolds menus and leaves out a button that only opens one', () => {
    const noop = () => {};
    const leaf = (id: string): RibbonItem => ({ id, label: id, onSelect: noop });
    const ids = (i: RibbonItem) => commandsOf(i).map((x) => x.id);
    expect(ids(leaf('a'))).toEqual(['a']);
    expect(ids({ ...leaf('a'), menu: [leaf('b')] })).toEqual(['a', 'b']);
    expect(ids({ ...leaf('a'), menu: [leaf('b')], dropdown: true })).toEqual(['b']);
    expect(ids({ ...leaf('a'), dropdown: true })).toEqual(['a']);
    expect(ids({ ...leaf('a'), arrow: leaf('c') })).toEqual(['a', 'c']);
  });

  it("shows the icon of each command id, else the item's own (UI-ICONS-002)", () => {
    const noop = () => {};
    const { container } = render(
      <Ribbon
        tabs={[
          {
            id: 'home',
            label: 'Trang đầu',
            groups: [
              {
                id: 'g',
                label: 'Nhóm',
                items: [
                  { id: 'file.save', label: 'Lưu', onSelect: noop },
                  { id: 'format.bold', label: 'Đậm', size: 'small', onSelect: noop },
                  {
                    id: 'x.own',
                    label: 'Riêng',
                    icon: <i data-own />,
                    size: 'small',
                    onSelect: noop,
                  },
                  { id: 'format.italic', label: 'Nghiêng', icon: <i data-old />, onSelect: noop },
                  { id: 'x.unknown', label: 'Không icon', onSelect: noop },
                ],
              },
            ],
          },
        ]}
      />,
    );
    const btn = (id: string) => container.querySelector(`button[data-command="${id}"]`)!;
    // Large button: 24px set icon, visible label.
    const save = btn('file.save').querySelector('svg.bo-icon')!;
    expect(save.getAttribute('data-icon')).toBe('file.save');
    expect(save.getAttribute('width')).toBe('32');
    // Small button: 20px set icon and its label stays visible.
    const bold = btn('format.bold');
    expect(bold.querySelector('svg.bo-icon')!.getAttribute('width')).toBe('20');
    expect(bold.querySelector('span:last-child')!.className).not.toMatch(/srOnly/);
    // The set's icon replaces an item's own icon on the same id.
    expect(btn('format.italic').querySelector('[data-old]')).toBeNull();
    expect(btn('format.italic').querySelector('svg.bo-icon')).not.toBeNull();
    // Ids outside the set keep their own icon; a small button with one shows only the icon.
    const own = btn('x.own');
    expect(own.querySelector('[data-own]')).not.toBeNull();
    expect(own.querySelector('svg.bo-icon')).toBeNull();
    expect(own.querySelector('span:last-child')!.className).toMatch(/srOnly/);
    // No icon in the set: label only.
    expect(btn('x.unknown').querySelector('svg')).toBeNull();
  });

  it('renders tabs and dispatches enabled commands only', () => {
    const open = vi.fn();
    const bold = vi.fn();
    render(
      <Ribbon
        tabs={[
          {
            id: 'home',
            label: 'Trang đầu',
            groups: [
              {
                id: 'g',
                label: 'Tệp',
                items: [
                  { id: 'file.open', label: 'Mở tệp', onSelect: open },
                  { id: 'format.bold', label: 'Đậm', enabled: false, onSelect: bold },
                ],
              },
            ],
          },
          { id: 'view', label: 'Xem', groups: [] },
        ]}
      />,
    );
    expect(screen.getByRole('tab', { name: 'Trang đầu' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Xem' })).toBeTruthy();
    fireEvent.click(screen.getByText('Mở tệp'));
    fireEvent.click(screen.getByText('Đậm'));
    expect(open).toHaveBeenCalledTimes(1);
    expect(bold).not.toHaveBeenCalled();
    expect(screen.getByRole('group', { name: 'Tệp' })).toBeTruthy();
  });

  it('renders custom controls and popovers', () => {
    const pick = vi.fn();
    render(
      <Ribbon
        tabs={[
          {
            id: 'home',
            label: 'Trang đầu',
            groups: [
              {
                id: 'font',
                label: 'Phông chữ',
                items: [
                  {
                    id: 'format.color',
                    label: 'Màu chữ',
                    onSelect: () => {},
                    render: (
                      <Popover label="Màu chữ" testId="color" trigger="A">
                        {(close) => (
                          <button
                            type="button"
                            onClick={() => {
                              pick();
                              close();
                            }}
                          >
                            Đỏ
                          </button>
                        )}
                      </Popover>
                    ),
                  },
                ],
              },
            ],
          },
        ]}
      />,
    );
    expect(screen.queryByText('Đỏ')).toBeNull();
    fireEvent.click(screen.getByTestId('color'));
    fireEvent.click(screen.getByText('Đỏ'));
    expect(pick).toHaveBeenCalledTimes(1);
    expect(screen.queryByText('Đỏ')).toBeNull();
  });
});
