// @vitest-environment happy-dom
import { GlyphStore, ImageStore } from '@blueoffice/canvas-host';
import type { EngineHost, SlideShowInfo } from '@blueoffice/platform';
import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { inkTimeline } from '../src/recordedInk';
import { ShowCache, ShowStage } from '../src/ShowStage';

const page = { width: 960, height: 540, commands: [] };

/** A slide recorded for 3 s with one stroke from 1 s to 2 s. */
const recorded: SlideShowInfo = {
  slide: 0,
  width: 960,
  height: 540,
  transition: null,
  layers: [
    { ids: [1], backdrop: true, page },
    {
      ids: [9],
      backdrop: false,
      page,
      ink: {
        durationMs: 1000,
        strokes: [
          {
            points: [
              [10, 10, 2],
              [20, 10, 2],
              [30, 10, 2],
            ],
            times: [0, 500, 1000],
            color: 'FF0000',
            opacity: 1,
            highlighter: false,
            rectTip: false,
          },
        ],
      },
    },
  ],
  animations: [
    {
      index: 0,
      shapeId: 9,
      shapeName: 'Ink 9',
      effect: 'appear',
      class: 'entr',
      direction: null,
      trigger: 'withPrevious',
      delayMs: 1000,
      durMs: 1,
      click: 0,
      startMs: 1000,
      endMs: 2000,
      rect: [10, 10, 20, 2],
      layer: 1,
    },
  ],
  clicks: 0,
  media: [],
} as unknown as SlideShowInfo;

const host = () => {
  const slideCommand = vi.fn(async () => ({ show: recorded }));
  return { slideCommand, engine: { slideCommand } as unknown as EngineHost };
};

describe('a recorded slide in the show', () => {
  beforeEach(() => {
    vi.useFakeTimers({
      toFake: [
        'setTimeout',
        'clearTimeout',
        'Date',
        'performance',
        'requestAnimationFrame',
        'cancelAnimationFrame',
      ],
    });
    const ctx = new Proxy({}, { get: () => () => {}, set: () => true });
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as never);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it('draws the ink point by point, then shows the finished drawing', async () => {
    const onIdle = vi.fn();
    const { engine } = host();
    render(
      <ShowStage
        engine={engine}
        glyphs={{ ensure: async () => {} } as unknown as GlyphStore}
        images={{ ensure: async () => {} } as unknown as ImageStore}
        cache={new ShowCache(engine)}
        pos={{ slide: 0, click: 0, enter: 'transition' }}
        from={null}
        slide={{ width: 960, height: 540 }}
        width={960}
        onIdle={onIdle}
      />,
    );
    const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
    // The slide's data arrives, then the step starts.
    await wait(1);
    await wait(40);
    const ink = screen.getByTestId('show-recorded-ink');
    const whole = ink.previousElementSibling as HTMLElement;
    expect(whole.style.visibility).toBe('hidden');
    await wait(700);
    expect(ink.dataset.points).toBe('0');
    await wait(400);
    expect(ink.dataset.points).toBe('1');
    await wait(500);
    expect(ink.dataset.points).toBe('2');
    expect(onIdle).not.toHaveBeenCalled();
    await wait(500);
    expect(ink.dataset.points).toBeUndefined();
    expect(whole.style.visibility).toBe('');
    // The time already spent on the slide goes to the automatic advance.
    const elapsed = onIdle.mock.calls[0]![1] as number;
    expect(elapsed).toBeGreaterThanOrEqual(2000);
    expect(elapsed).toBeLessThan(2200);
  });

  it('asks for the slides without their earlier recording while recording', async () => {
    const { engine, slideCommand } = host();
    const cache = new ShowCache(engine);
    await cache.get(0);
    expect(slideCommand).toHaveBeenLastCalledWith({ cmd: 'show', slide: 0 });
    cache.clear(true);
    await cache.get(0);
    expect(slideCommand).toHaveBeenLastCalledWith({ cmd: 'recordingShow', slide: 0 });
  });

  it('times strokes without recorded times by their samples', () => {
    const s = recorded.layers[1]!.ink!.strokes[0]!;
    const [a] = inkTimeline({ durationMs: 0, strokes: [{ ...s, times: undefined }] });
    expect(a).toMatchObject({ start: 0, offsets: [0, 8, 16] });
    const [b] = inkTimeline({ durationMs: 0, strokes: [{ ...s, times: [100, 150, 400] }] });
    expect(b).toMatchObject({ start: 100, offsets: [0, 50, 300] });
  });
});
