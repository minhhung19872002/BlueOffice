// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flattenRibbon, Popover, Ribbon, ribbonMenuLookup, type RibbonItem } from '../src';

afterEach(cleanup);

describe('Ribbon', () => {
  it('leaves the keyboard in the document when a tab is clicked', () => {
    const tab = (id: string) => ({
      id,
      label: id,
      groups: [
        {
          id: `${id}.g`,
          label: id,
          items: [
            {
              id: `${id}.box`,
              label: id,
              onSelect: () => {},
              render: (
                <>
                  <input data-testid={`${id}.text`} onBlur={left} />
                  <label>
                    <input type="checkbox" data-testid={`${id}.check`} />
                    on
                  </label>
                  <select data-testid={`${id}.list`} defaultValue="1">
                    <option>1</option>
                    <option>2</option>
                  </select>
                </>
              ),
            },
          ],
        },
      ],
    });
    const left = vi.fn();
    const released = vi.fn();
    render(
      <>
        <textarea data-testid="document" />
        <Ribbon tabs={[tab('one'), tab('two')]} onFocusReleased={released} />
      </>,
    );
    const page = screen.getByTestId('document');
    page.focus();
    // `false`: the default action, moving the focus, does not happen.
    expect(fireEvent.mouseDown(screen.getByRole('tab', { name: 'two' }))).toBe(false);
    expect(screen.getByRole('tab', { name: 'two' }).getAttribute('aria-selected')).toBe('true');
    expect(document.activeElement).toBe(page);
    expect(released).not.toHaveBeenCalled();
    expect(fireEvent.mouseDown(screen.getByTestId('two.check'))).toBe(false);
    // A box of the ribbon applies what was typed and gives the keyboard back.
    screen.getByTestId('two.text').focus();
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'one' }));
    expect(left).toHaveBeenCalledTimes(1);
    expect(released).toHaveBeenCalledTimes(1);
    // A list opened with the mouse does so after the choice, one walked with the arrows not.
    const list = screen.getByTestId('one.list');
    list.focus();
    fireEvent.keyDown(list, { key: 'ArrowDown' });
    fireEvent.change(list, { target: { value: '2' } });
    expect(released).toHaveBeenCalledTimes(1);
    fireEvent.mouseDown(list);
    fireEvent.change(list, { target: { value: '1' } });
    expect(released).toHaveBeenCalledTimes(2);
  });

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

  it('large buttons break long names in two lines, the arrow after the second', () => {
    const items = [
      { id: 'x.layout', label: 'Print Layout', onSelect: () => {} },
      { id: 'x.toc', label: 'Table of Contents', onSelect: () => {}, menuOnly: true },
      { id: 'x.small', label: 'Update Table', size: 'small' as const, onSelect: () => {} },
    ].map((i) => ({ ...i, icon: <i />, menu: i.menuOnly ? [{ ...i, id: 'x.m' }] : undefined }));
    const { container } = render(
      <Ribbon tabs={[{ id: 'a', label: 'A', groups: [{ id: 'g', label: 'G', items }] }]} />,
    );
    const names = [...container.querySelectorAll('[class*="twoLineName"]')];
    expect(names.map((n) => n.textContent)).toEqual(['Print\nLayout', 'Table of\nContents']);
    expect(names.map((n) => n.querySelectorAll('svg').length)).toEqual([0, 1]);
    // The break reads as a space.
    expect(screen.getByRole('button', { name: 'Print Layout' })).toBeTruthy();
    expect(screen.getByText('Table of Contents')).toBeTruthy();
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

    it('a menu opened from the keyboard gives the focus back to the document', () => {
      const { button } = show({ menu: choice(() => {}) });
      const cell = document.createElement('input');
      document.body.appendChild(cell);
      cell.focus();
      // KeyTips click the arrow without moving the focus.
      fireEvent.click(screen.getByTestId('x.main-menu'), { detail: 0 });
      const first = document.querySelector<HTMLElement>('[data-command="x.choice"]')!;
      expect(document.activeElement).toBe(first);
      fireEvent.click(first, { detail: 0 });
      expect(button('x.choice')).toBeNull();
      expect(document.activeElement).toBe(cell);
      cell.remove();
    });

    it('menuOnly: the whole button opens the menu', () => {
      const pick = vi.fn();
      const { run, button } = show({ menuOnly: true, menu: choice(pick) });
      expect(button('x.main')).toBeNull();
      fireEvent.click(screen.getByTestId('x.main-menu'));
      expect(run).not.toHaveBeenCalled();
      fireEvent.click(document.querySelector('[data-command="x.choice"]')!);
      expect(pick).toHaveBeenCalledTimes(1);
    });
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

describe('Ribbon menus of buttons', () => {
  const on = vi.fn();
  const cmd = (id: string, extra: Partial<RibbonItem> = {}): RibbonItem => ({
    id,
    label: id,
    onSelect: () => on(id),
    ...extra,
  });
  const show = (items: RibbonItem[], smallColumns = false) =>
    render(
      <Ribbon
        tabs={[
          { id: 'home', label: 'Home', groups: [{ id: 'g', label: 'Group', smallColumns, items }] },
        ]}
      />,
    );

  it('a menu-only button opens its menu, with a title above each part', () => {
    on.mockClear();
    show([
      cmd('arrange', {
        menuOnly: true,
        menu: [
          cmd('front', { menuHeading: 'Order' }),
          cmd('back'),
          cmd('group', { menuHeading: 'Group objects' }),
        ],
      }),
    ]);
    const button = screen.getByTestId('arrange-menu');
    fireEvent.click(button);
    expect(on).not.toHaveBeenCalled();
    const panel = screen.getByTestId('arrange-menu-panel');
    expect(panel.textContent).toBe('OrderfrontbackGroup objectsgroup');
    fireEvent.click(screen.getByText('back'));
    expect(on).toHaveBeenCalledWith('back');
    expect(screen.queryByTestId('arrange-menu-panel')).toBeNull();
  });

  it('a small button keeps its command next to the arrow of its menu', () => {
    on.mockClear();
    const { container } = show([cmd('copy', { size: 'small', menu: [cmd('duplicate')] })]);
    fireEvent.click(container.querySelector('[data-command="copy"]')!);
    expect(on).toHaveBeenLastCalledWith('copy');
    fireEvent.click(screen.getByTestId('copy-menu'));
    fireEvent.click(screen.getByText('duplicate'));
    expect(on).toHaveBeenLastCalledWith('duplicate');
  });

  it('the corner button of a group can be off', () => {
    const onSelect = vi.fn();
    const show = (enabled?: boolean) => (
      <Ribbon
        tabs={[
          {
            id: 'home',
            label: 'Home',
            groups: [
              {
                id: 'font',
                label: 'Font',
                launcher: { id: 'x.font', label: 'Font…', onSelect, enabled },
                items: [{ id: 'x.a', label: 'A', onSelect: () => {} }],
              },
            ],
          },
        ]}
      />
    );
    const { rerender } = render(show(false));
    const button = () => screen.getByRole('button', { name: 'Font…' });
    expect(button().getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(button());
    expect(onSelect).not.toHaveBeenCalled();
    rerender(show());
    expect(button().getAttribute('aria-disabled')).toBe('false');
    fireEvent.click(button());
    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it('draws a gallery and closes it from the inside', () => {
    show([
      cmd('shapes', {
        menuOnly: true,
        menuContent: (close) => (
          <button type="button" onClick={close}>
            star
          </button>
        ),
      }),
    ]);
    fireEvent.click(screen.getByTestId('shapes-menu'));
    fireEvent.click(screen.getByText('star'));
    expect(screen.queryByText('star')).toBeNull();
  });

  it('opened from the keyboard the menu takes the focus; arrows move, Escape goes back', () => {
    show([cmd('arrange', { menuOnly: true, menu: [cmd('front'), cmd('back')] })]);
    const button = screen.getByTestId('arrange-menu');
    button.focus();
    // Enter and Space click with `detail` 0.
    fireEvent.click(button, { detail: 0 });
    const [front, back] = ['front', 'back'].map((id) =>
      document.querySelector(`[data-command="${id}"]`)!,
    );
    expect(document.activeElement).toBe(front);
    // The app's own keys (arrows change the slide) do not run meanwhile.
    const app = vi.fn();
    window.addEventListener('keydown', app);
    fireEvent.keyDown(front!, { key: 'ArrowDown' });
    window.removeEventListener('keydown', app);
    expect(app).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(back);
    fireEvent.keyDown(back!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(front);
    fireEvent.keyDown(front!, { key: 'Escape' });
    expect(document.activeElement).toBe(button);
    expect(screen.queryByTestId('arrange-menu-panel')).toBeNull();
  });

  it('a large split button shows that its command is on', () => {
    const { container } = show([cmd('captions', { checked: true, menu: [cmd('settings')] })]);
    const button = container.querySelector('[data-command="captions"]')!;
    expect(button.getAttribute('aria-pressed')).toBe('true');
  });

  it('a large split button shrunk to its icon keeps the arrow of its menu (compactMenu)', () => {
    render(
      <Ribbon
        simplified
        tabs={[
          {
            id: 'home',
            label: 'Home',
            groups: [
              {
                id: 'g',
                label: 'Group',
                items: [cmd('new', { compactMenu: true, menu: [cmd('duplicate')] })],
              },
            ],
          },
        ]}
      />,
    );
    fireEvent.click(screen.getByTestId('new-menu'));
    fireEvent.click(screen.getByText('duplicate'));
    expect(on).toHaveBeenLastCalledWith('duplicate');
  });

  it('shows the state of a check box command and puts items beside two rows', () => {
    const { container } = show([
      cmd('ruler', { size: 'small', labelled: true, checkbox: true, checked: true, row: 1 }),
      cmd('beside', { size: 'small', labelled: true, aside: true }),
    ]);
    const ruler = container.querySelector('[data-command="ruler"]')!;
    expect(ruler.getAttribute('aria-pressed')).toBe('true');
    expect(ruler.querySelector('svg.bo-icon path')).not.toBeNull();
    expect(
      container.querySelector('[class*="smallColumn"] [data-command="beside"]'),
    ).not.toBeNull();
  });

  it('commands inside menus are found by the command search and the menus of the pointer', () => {
    const tabs = [
      {
        id: 'home',
        label: 'Home',
        groups: [
          {
            id: 'g',
            label: 'Group',
            items: [cmd('arrange', { menuOnly: true, menu: [cmd('order.front')] })],
          },
        ],
      },
    ];
    // The button itself runs nothing, so it is not offered.
    const labelled = tabs.map((x) => ({
      ...x,
      groups: x.groups.map((g) => ({
        ...g,
        items: g.items.map((i) => ({
          ...i,
          label: 'Arrange',
          menu: i.menu?.map((m) => ({ ...m, label: 'Bring to front' })),
        })),
      })),
    }));
    expect(flattenRibbon(labelled).map((e) => e.id)).toEqual(['order.front']);
    expect(ribbonMenuLookup(labelled)('order.front')?.id).toBe('order.front');
    expect(ribbonMenuLookup(labelled)('arrange')).toBeFalsy();
  });
});
