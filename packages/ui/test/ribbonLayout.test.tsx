// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  planRibbonLayout,
  Ribbon,
  useRibbonGrowth,
  type GroupWidths,
  type RibbonTab,
} from '../src';
import { breakName } from '../src/ribbonLayout';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const g = (full: number, compact: number, collapsed: number): GroupWidths => ({
  full,
  compact,
  collapsed,
});

describe('planRibbonLayout', () => {
  const groups = [g(200, 120, 60), g(300, 150, 60), g(100, 100, 60)];

  it('a group folds below its own width, whatever room there is, and stays folded', () => {
    const row = [g(200, 120, 60), { ...g(100, 100, 60), collapseBelow: 900 }];
    expect(planRibbonLayout(row, 900).levels).toEqual(['full', 'full']);
    expect(planRibbonLayout(row, 899).levels).toEqual(['full', 'collapsed']);
    expect(planRibbonLayout(row, 200).levels).toEqual(['compact', 'collapsed']);
  });

  it('overflow first: trailing groups go to "more" before any group folds', () => {
    const row = [g(100, 100, 40), g(400, 400, 60), g(300, 300, 60), g(70, 70, 40), g(100, 100, 40)];
    // 970 needed; 860 available: the last two groups move to "more" (800 + 48 button).
    expect(planRibbonLayout(row, 860, 48, { overflowFirst: true })).toEqual({
      levels: ['full', 'full', 'full', 'full', 'full'],
      overflowFrom: 3,
    });
    // The classic plan folds groups into dropdowns instead.
    expect(planRibbonLayout(row, 860).overflowFrom).toBe(5);
    // Too narrow even with half the groups in "more": the classic plan applies.
    expect(planRibbonLayout(row, 300, 48, { overflowFirst: true })).toEqual(
      planRibbonLayout(row, 300),
    );
  });

  it('keeps every group full when it fits', () => {
    expect(planRibbonLayout(groups, 600)).toEqual({
      levels: ['full', 'full', 'full'],
      overflowFrom: 3,
    });
  });

  it('folds a secondary group before any other loses its labels', () => {
    const row = [g(200, 120, 60), { ...g(200, 150, 60), collapseFirst: true }, g(200, 120, 60)];
    expect(planRibbonLayout(row, 600).levels).toEqual(['full', 'full', 'full']);
    expect(planRibbonLayout(row, 599).levels).toEqual(['full', 'collapsed', 'full']);
    expect(planRibbonLayout(row, 459).levels).toEqual(['full', 'collapsed', 'compact']);
  });

  it('hides labels from the right first, skipping groups it would not narrow', () => {
    // 600 needed; 550 available: the last group cannot get narrower by hiding
    // labels (100 → 100), so the middle one goes compact (300 → 150).
    expect(planRibbonLayout(groups, 550).levels).toEqual(['full', 'compact', 'full']);
    // 430 available: both narrowable groups go compact (120 + 150 + 100 = 370).
    expect(planRibbonLayout(groups, 430).levels).toEqual(['compact', 'compact', 'full']);
  });

  it('a group marked compactFirst hides its labels before the ones right of it', () => {
    const row = [{ ...g(200, 120, 60), compactFirst: true }, g(300, 150, 60), g(100, 100, 60)];
    expect(planRibbonLayout(row, 550).levels).toEqual(['compact', 'full', 'full']);
    expect(planRibbonLayout(row, 430).levels).toEqual(['compact', 'compact', 'full']);
    expect(planRibbonLayout(row, 600).levels).toEqual(['full', 'full', 'full']);
  });

  it('collapses whole groups into dropdowns once labels are all hidden', () => {
    // compact everywhere = 370; collapsing the last (100 → 60) gives 330.
    expect(planRibbonLayout(groups, 340).levels).toEqual(['compact', 'compact', 'collapsed']);
    // 120 + 60 + 60 = 240.
    expect(planRibbonLayout(groups, 250).levels).toEqual(['compact', 'collapsed', 'collapsed']);
    expect(planRibbonLayout(groups, 180)).toEqual({
      levels: ['collapsed', 'collapsed', 'collapsed'],
      overflowFrom: 3,
    });
  });

  it('groups marked compactFirst hide and show their labels together', () => {
    const first = (full: number, compact: number) => ({
      ...g(full, compact, 60),
      compactFirst: true,
    });
    const row = [g(200, 150, 60), first(270, 200), first(170, 110), g(180, 180, 60)];
    expect(planRibbonLayout(row, 820).levels).toEqual(['full', 'full', 'full', 'full']);
    // One of the two alone would do, or could come back: neither is shown on its own.
    for (const width of [819, 750, 690])
      expect(planRibbonLayout(row, width).levels).toEqual(['full', 'compact', 'compact', 'full']);
    expect(planRibbonLayout(row, 689).levels).toEqual(['compact', 'compact', 'compact', 'full']);
  });

  it('gives width left over back to the leading groups', () => {
    // Labels hide right to left: the last two barely narrow, so the first goes compact
    // too (400 → 150), leaving 120 over; the others then get their labels back
    // (+100, +10, +5), the first does not (+250).
    const row = [g(400, 150, 60), g(180, 80, 60), g(200, 190, 60), g(150, 145, 60)];
    expect(planRibbonLayout(row, 685).levels).toEqual(['compact', 'full', 'full', 'full']);
  });

  it('moves trailing groups into the overflow menu as a last resort', () => {
    // All collapsed = 180 > 150: drop groups until shown + 48 (more button) fits.
    expect(planRibbonLayout(groups, 150).overflowFrom).toBe(1);
    expect(planRibbonLayout(groups, 100).overflowFrom).toBe(0);
  });

  it('never produces a total wider than the available width', () => {
    const many = Array.from({ length: 14 }, (_, i) => g(80 + i * 13, 50 + i * 5, 56));
    // From the width of the "more" button upwards (narrower cannot show anything).
    for (let w = 48; w <= 2000; w += 37) {
      const plan = planRibbonLayout(many, w);
      const shown = plan.levels
        .slice(0, plan.overflowFrom)
        .reduce((sum, level, i) => sum + (many[i]?.[level] ?? 0), 0);
      const more = plan.overflowFrom < many.length ? 48 : 0;
      expect(shown + more).toBeLessThanOrEqual(w);
    }
  });
});

// happy-dom has no layout: give elements widths that depend on their collapse level.
function fakeLayout(panelWidth: number, grows = false) {
  const widths: Record<string, number> = { full: 300, compact: 200, collapsed: 70 };
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (
    this: HTMLElement,
  ) {
    const grown = this.querySelector<HTMLElement>('[data-ribbon-grown]')?.dataset.ribbonGrown;
    const w = (widths[this.dataset.level ?? ''] ?? 0) + (grows ? Number(grown ?? 0) : 0);
    return { width: w, height: 80, x: 0, y: 0, top: 0, left: 0, right: w, bottom: 80 } as DOMRect;
  });
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.getAttribute('role') === 'tabpanel' ? panelWidth : 0;
  });
}

const button = (id: string, more: object = {}) => ({
  id,
  label: id,
  icon: <svg />,
  size: 'small' as const,
  onSelect: () => {},
  ...more,
});

function tabs(onBold: () => void): RibbonTab[] {
  const group = (id: string): RibbonTab['groups'][number] => ({
    id,
    label: `Nhóm ${id}`,
    items: [
      {
        id: `${id}.a`,
        label: `Lệnh ${id}`,
        icon: <svg />,
        onSelect: id === 'g3' ? onBold : () => {},
      },
      { id: `${id}.b`, label: `Phụ ${id}`, icon: <svg />, size: 'small', onSelect: () => {} },
    ],
  });
  return [{ id: 'home', label: 'Trang đầu', groups: [group('g1'), group('g2'), group('g3')] }];
}

describe('Ribbon collapse', () => {
  it('collapses the rightmost groups into dropdowns that still run their commands', async () => {
    // 3 × 300 = 900 full; 550 available → all compact (600, still too wide) → g3
    // collapsed (200 + 200 + 70 = 470).
    fakeLayout(550);
    const bold = vi.fn();
    await act(async () => {
      render(<Ribbon tabs={tabs(bold)} moreLabel="Thêm lệnh" />);
    });
    const level = (id: string) =>
      screen.getByRole('group', { name: `Nhóm ${id}` }).getAttribute('data-level');
    expect([level('g1'), level('g2'), level('g3')]).toEqual(['compact', 'compact', 'collapsed']);
    expect(screen.queryByTestId('ribbon-more')).toBeNull();
    // The collapsed group is one button; its commands appear in its dropdown.
    expect(screen.queryByText('Lệnh g3')).toBeNull();
    fireEvent.click(screen.getByTestId('ribbon-group-g3'));
    fireEvent.click(screen.getByText('Lệnh g3'));
    expect(bold).toHaveBeenCalledTimes(1);
    // Choosing a command closes the dropdown.
    expect(screen.queryByText('Lệnh g3')).toBeNull();
  });

  it('compact groups move items to their compact row and stack icons in columns', async () => {
    const home: RibbonTab = {
      id: 'home',
      label: 'Home',
      groups: [
        {
          id: 'number',
          label: 'Number',
          items: [button('a', { row: 1 }), button('b', { row: 2, compactRow: 3 })],
        },
        {
          id: 'editing',
          label: 'Editing',
          smallColumns: true,
          compactColumns: true,
          items: ['c', 'd', 'e', 'f'].map((id) => button(id, { size: 'large' })),
        },
      ],
    };
    const shown = async (width: number) => {
      fakeLayout(width);
      await act(async () => {
        render(<Ribbon tabs={[home]} />);
      });
      const n = (group: string, part: string) =>
        document.querySelectorAll(`[data-group="${group}"] [class*="${part}"]`).length;
      const counts = [n('number', 'itemRow'), n('editing', 'smallColumn')];
      cleanup();
      vi.restoreAllMocks();
      return counts;
    };
    expect(await shown(700)).toEqual([2, 0]);
    // Compact: a third row; four icons in a column of three and one alone.
    expect(await shown(410)).toEqual([3, 1]);
  });

  it('keeps the large buttons of a compact group that asks for it', async () => {
    const view: RibbonTab = {
      id: 'view',
      label: 'View',
      groups: [
        {
          id: 'window',
          label: 'Window',
          smallColumns: true,
          keepLarge: true,
          items: [
            button('big', { size: 'large' }),
            ...['x', 'y', 'z'].map((id) => button(id, { size: 'small', labelled: true })),
          ],
        },
        {
          id: 'other',
          label: 'Other',
          items: ['p', 'q', 'r'].map((id) => button(id, { size: 'large' })),
        },
      ],
    };
    fakeLayout(410);
    await act(async () => {
      render(<Ribbon tabs={[view]} />);
    });
    const group = document.querySelector('[data-group="window"]')!;
    expect(group.getAttribute('data-level')).toBe('compact');
    // A hidden name stays for screen readers only.
    const hidden = (id: string) =>
      group.querySelectorAll(`[data-command="${id}"] [class*="srOnly"]`).length;
    expect(hidden('big')).toBe(0);
    expect(hidden('x')).toBe(1);
    // The small ones stay in their column beside the large button.
    expect(group.querySelectorAll('[class*="smallColumn"]')).toHaveLength(1);
  });

  it('gives the room left over to the group that grows', async () => {
    const Gallery = () => {
      const more = useRibbonGrowth();
      return <div data-testid="gallery" data-ribbon-grown={more * 50} />;
    };
    const home: RibbonTab = {
      id: 'home',
      label: 'Home',
      groups: [
        {
          id: 'styles',
          label: 'Styles',
          grow: { step: 50, max: 4 },
          items: [button('gallery', { render: <Gallery /> })],
        },
        { id: 'other', label: 'Other', items: [button('x')] },
      ],
    };
    const grown = async (width: number) => {
      cleanup();
      fakeLayout(width, true);
      await act(async () => {
        render(<Ribbon tabs={[home]} />);
      });
      return screen.getByTestId('gallery').dataset.ribbonGrown;
    };
    // The two groups are 600 px wide.
    expect(await grown(640)).toBe('0');
    expect(await grown(710)).toBe('100');
    expect(await grown(1200)).toBe('200');
  });

  it('greys a folded group none of whose commands can be used', async () => {
    const tab = (enabled: boolean): RibbonTab => ({
      id: 'insert',
      label: 'Insert',
      groups: [
        {
          id: 'links',
          label: 'Links',
          items: [button('link', { enabled: false }), button('mark', { enabled })],
        },
      ],
    });
    for (const enabled of [false, true]) {
      cleanup();
      fakeLayout(100);
      await act(async () => {
        render(<Ribbon tabs={[tab(enabled)]} />);
      });
      expect(screen.getByTestId('ribbon-group-links').getAttribute('aria-disabled')).toBe(
        String(!enabled),
      );
    }
  });

  it('puts what still does not fit into the overflow menu', async () => {
    fakeLayout(150);
    await act(async () => {
      render(<Ribbon tabs={tabs(() => {})} moreLabel="Thêm lệnh" />);
    });
    expect(screen.getByRole('group', { name: 'Nhóm g1' }).getAttribute('data-level')).toBe(
      'collapsed',
    );
    expect(screen.queryByRole('group', { name: 'Nhóm g3' })).toBeNull();
    const more = screen.getByTestId('ribbon-more');
    expect(more.getAttribute('aria-label')).toBe('Thêm lệnh');
    fireEvent.click(more);
    expect(screen.getByText('Lệnh g3')).toBeTruthy();
    expect(screen.getByText('Lệnh g2')).toBeTruthy();
  });

  it('keeps everything expanded when the window is wide', async () => {
    fakeLayout(2000);
    await act(async () => {
      render(<Ribbon tabs={tabs(() => {})} />);
    });
    for (const id of ['g1', 'g2', 'g3']) {
      expect(screen.getByRole('group', { name: `Nhóm ${id}` }).getAttribute('data-level')).toBe(
        'full',
      );
    }
    expect(screen.getByText('Lệnh g3')).toBeTruthy();
  });
});

describe('breakName', () => {
  it('splits a name of several words into two even lines', () => {
    expect(breakName('Zoom')).toBe('Zoom');
    expect(breakName('Print Layout')).toBe('Print\nLayout');
    expect(breakName('Side to Side')).toBe('Side\nto Side');
    expect(breakName('Table of Contents', true)).toBe('Table of\nContents');
    expect(breakName('Chèn bảng số liệu')).toBe('Chèn bảng\nsố liệu');
  });

  it('keeps a sign on the first line', () => {
    expect(breakName('Spelling & Grammar')).toBe('Spelling &\nGrammar');
    expect(breakName('Cut &')).toBe('Cut &');
  });
});
