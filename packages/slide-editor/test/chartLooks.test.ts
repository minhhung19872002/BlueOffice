import { describe, expect, it } from 'vitest';
import { chartEffectOf, chartLookPatch } from '../src/chartFormat';

describe('dashes, effects and bevels of the parts of a chart', () => {
  it('go to the part that is selected', () => {
    expect(chartLookPatch('chartArea', { dash: 'dash' })).toEqual({ chartArea: { dash: 'dash' } });
    expect(chartLookPatch('plotArea', { bevel: null })).toEqual({ plotArea: { bevel: null } });
    expect(chartLookPatch('series.2', { dash: null })).toEqual({
      series: [{ index: 2, dash: null }],
    });
    expect(chartLookPatch('title', { dash: 'dash' })).toBeNull();
  });

  it('come from the menu of shape effects', () => {
    const glow = { kind: 'glow', color: 'FF0000', radius: 5 } as never;
    expect(
      chartEffectOf({ cmd: 'setShapeEffect', slide: 0, shapes: [], effect: glow } as never),
    ).toEqual({ effect: glow });
    expect(
      chartEffectOf({ cmd: 'clearShapeEffect', slide: 0, shapes: [], effect: 'glow' } as never),
    ).toEqual({ clearEffect: 'glow' });
    expect(chartEffectOf({ cmd: 'setThreeD', to: { top: { preset: 'circle' } } } as never)).toEqual(
      {
        bevel: 'circle',
      },
    );
    expect(chartEffectOf({ cmd: 'setThreeD', to: { top: { preset: 'none' } } } as never)).toEqual({
      bevel: null,
    });
    expect(chartEffectOf({ cmd: 'deleteShape' } as never)).toBeNull();
  });
});
