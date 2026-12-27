// @vitest-environment happy-dom
import type { SlideCommand, SlideDesignInfo, SlideEditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BackgroundStyles, ThemeSets, groundCss } from '../src/designMenus';
import type { RibbonContext } from '../src/ribbonTabs';

const solid = (id: number, rgb: string, text: string) => ({
  id,
  text,
  fill: { kind: 'solid' as const, color: { rgb, transparency: 0 } },
});

function context(slides: number[], masterView = false) {
  const run = vi.fn<(cmd: SlideCommand) => void>();
  const design = {
    backgroundStyles: [solid(1, 'FFFFFF', '44546A'), solid(2, 'E7E6E6', '44546A')],
    backgroundStyle: 2,
  } as unknown as SlideDesignInfo;
  const c = {
    t: (key: string, o?: { n?: number }) => (o?.n ? `${key} ${o.n}` : key),
    state: { masterView: masterView ? {} : undefined },
    edit: { design } as unknown as SlideEditResult,
    slides,
    run,
  } as unknown as RibbonContext;
  return { c, run };
}

const tile = (n: number) => screen.getByRole('button', { name: `designMenus.style ${n}` });

describe('Design tab menus', () => {
  afterEach(cleanup);

  it('puts a background style on every slide, or on several selected ones', () => {
    const one = context([0]);
    const close = vi.fn();
    const { unmount } = render(<BackgroundStyles c={one.c} close={close} commands={[]} />);
    expect(tile(2).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(tile(1));
    expect(one.run).toHaveBeenCalledWith({ cmd: 'setBackgroundStyle', style: 1 });
    expect(close).toHaveBeenCalled();
    unmount();
    const many = context([0, 2]);
    render(<BackgroundStyles c={many.c} close={close} commands={[]} />);
    fireEvent.click(tile(1));
    expect(many.run).toHaveBeenCalledWith({
      cmd: 'setBackgroundStyle',
      style: 1,
      slides: [0, 2],
    });
  });

  it('offers the selected slide in the context menu of a tile, not in the master view', () => {
    const { c, run } = context([1]);
    const ribbonMenu = vi.fn();
    const { unmount } = render(
      <div onContextMenu={ribbonMenu}>
        <BackgroundStyles c={c} close={() => undefined} commands={[]} />
      </div>,
    );
    fireEvent.contextMenu(tile(2));
    expect(ribbonMenu).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('menuitem', { name: 'designMenus.applySelected' }));
    expect(run).toHaveBeenCalledWith({ cmd: 'setBackgroundStyle', style: 2, slides: [1] });
    unmount();
    const master = context([1], true);
    render(<BackgroundStyles c={master.c} close={() => undefined} commands={[]} />);
    fireEvent.contextMenu(tile(2));
    expect(screen.queryByRole('menuitem')).toBeNull();
  });

  it('moves between the tiles with the arrow keys', () => {
    const { c } = context([0]);
    render(<BackgroundStyles c={c} close={() => undefined} commands={[]} />);
    tile(1).focus();
    fireEvent.keyDown(tile(1), { key: 'ArrowRight' });
    expect(document.activeElement).toBe(tile(2));
  });

  it('paints a tile with the gradient of the theme', () => {
    const stop = (pos: number, rgb: string) => ({ pos, color: { rgb, transparency: 0 } });
    const css = groundCss({
      id: 9,
      text: '000000',
      fill: {
        kind: 'gradient',
        stops: [stop(0, 'FFFFFF'), stop(100, '808080')],
        angle: 90,
        rotate: false,
      },
    });
    expect(css).toContain('linear-gradient(180deg');
  });

  it('shows sets under their heads and runs a command', () => {
    const onSelect = vi.fn();
    const onDelete = vi.fn();
    render(
      <ThemeSets
        t={(k) => k}
        label="Colors"
        testId="sets"
        groups={[
          { heading: 'Deck', rows: [] },
          {
            heading: 'Custom',
            rows: [{ item: { id: 'x', label: 'Mine', onSelect }, colors: ['111111'], onDelete }],
          },
          {
            heading: 'BlueOffice',
            rows: [
              {
                item: { id: 'design.colors.a', label: 'Harbour', checked: true, onSelect },
                colors: ['111111', '222222'],
              },
            ],
          },
        ]}
        commands={[{ id: 'new', label: 'Customize', onSelect }]}
        close={() => undefined}
      />,
    );
    expect(screen.queryByRole('group', { name: 'Deck' })).toBeNull();
    const row = screen.getByRole('button', { name: 'Harbour' });
    expect(row.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(row);
    expect(onSelect).toHaveBeenCalledTimes(1);
    fireEvent.contextMenu(row);
    expect(screen.queryByRole('menuitem')).toBeNull();
    fireEvent.contextMenu(screen.getByRole('button', { name: 'Mine' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'themeSets.delete' }));
    expect(onDelete).toHaveBeenCalled();
  });
});
