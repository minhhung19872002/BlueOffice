// @vitest-environment happy-dom
import { CommandRegistry } from '@blueoffice/editor';
import { createI18n } from '@blueoffice/i18n';
import type { SlideCommand } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EffectsMenu } from '../src/fxMenus';
import type { RibbonContext } from '../src/ribbonTabs';
import { registerShapeEffects, warpPreviewLoader } from '../src/shapeEffects';
import type { ShapeToolState } from '../src/shapeFormat';

afterEach(cleanup);

const i18n = createI18n('vi-VN');
const t = i18n.t.bind(i18n) as unknown as RibbonContext['t'];

describe('shape effect commands', () => {
  it('send shapeEffects edits for the selected shapes', async () => {
    const sent: SlideCommand[] = [];
    const reg = new CommandRegistry<ShapeToolState>();
    const off = registerShapeEffects(reg, (c) => sent.push(c));
    const one: ShapeToolState = { isShape: true };
    expect(reg.isEnabled('shape.effect.reflection.half', {})).toBe(false);
    expect(reg.isEnabled('shape.effect.reflection.half', { mergeable: true })).toBe(true);
    await reg.execute('shape.effect.softEdge.10', one);
    expect(sent.at(-1)).toEqual({ cmd: 'shapeEffects', op: { kind: 'softEdge', radius: 10 } });
    await reg.execute('text.effect.warp.textCurveUp', one);
    expect(sent.at(-1)).toEqual({
      cmd: 'shapeEffects',
      op: { kind: 'textWarp', preset: 'textCurveUp' },
    });
    await reg.execute('shape.effect.rotation.none', one);
    expect(sent.at(-1)).toEqual({ cmd: 'shapeEffects', op: { kind: 'rotation3d' } });
    off();
    expect(reg.isEnabled('shape.effect.softEdge.10', one)).toBe(false);
  });

  it('asks the engine for the warp thumbnails once', async () => {
    const run = vi.fn(async () => ({ warpPreviews: [{ name: 'textPlain', d: 'M0 0Z' }] }));
    const load = warpPreviewLoader(run);
    expect(await load()).toEqual([{ name: 'textPlain', d: 'M0 0Z' }]);
    await load();
    expect(run).toHaveBeenCalledTimes(1);
    expect(run).toHaveBeenCalledWith({ cmd: 'shapeEffects', op: { kind: 'warpPreviews' } });
  });

  it('open the effects of a kind beside its entry', () => {
    const sent: SlideCommand[] = [];
    const exec = vi.fn();
    const close = vi.fn();
    const c = { t, exec, run: (x: SlideCommand) => sent.push(x) } as unknown as RibbonContext;
    const { rerender } = render(<EffectsMenu c={c} of="text" close={close} />);
    const kinds = () =>
      screen.getAllByRole('menuitem').map((e) => e.getAttribute('data-flyout') ?? '');
    expect(kinds()).toEqual(['shadow', 'reflection', 'glow', 'bevel', 'rotation3d', 'transform']);
    const open = (kind: string) =>
      fireEvent.click(document.querySelector(`[data-flyout="${kind}"]`) as HTMLElement);
    const tile = (id: string) =>
      fireEvent.click(document.querySelector(`[data-tile="${id}"]`) as HTMLElement);
    open('shadow');
    tile('inner-45');
    expect(sent.at(-1)).toMatchObject({
      cmd: 'setTextEffect',
      effect: { kind: 'shadow', inner: true, angle: 45 },
    });
    tile('none');
    expect(sent.at(-1)).toEqual({ cmd: 'clearTextEffect', effect: 'shadow' });
    open('bevel');
    tile('circle');
    expect(sent.at(-1)).toEqual({
      cmd: 'setTextThreeD',
      to: { top: { preset: 'circle', width: 6, height: 6 } },
    });
    fireEvent.click(document.querySelector('[data-flyout-more]') as HTMLElement);
    expect(exec).toHaveBeenLastCalledWith('format.textEffects');

    rerender(<EffectsMenu c={c} of="cells" close={close} />);
    const off = [...document.querySelectorAll('[data-flyout]:disabled')];
    expect(off.map((e) => e.getAttribute('data-flyout'))).toEqual([
      'bevel',
      'rotation3d',
      'transform',
    ]);

    rerender(<EffectsMenu c={c} of="shape" close={close} />);
    expect(kinds()).toEqual([
      'preset',
      'shadow',
      'reflection',
      'glow',
      'softEdges',
      'bevel',
      'rotation3d',
    ]);
    open('softEdges');
    tile('5');
    expect(sent.at(-1)).toEqual({ cmd: 'setShapeEffect', effect: { kind: 'softEdge', size: 5 } });
  });
});
