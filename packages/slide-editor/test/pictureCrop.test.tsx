// @vitest-environment happy-dom
import type { SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { type MutableRefObject } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CropOverlay, dragCrop, intoPicture, type Crop } from '../src/cropOverlay';
import { CropMenu } from '../src/pictureMenus';
import type { RibbonContext } from '../src/ribbonTabs';
import { pointInPicture } from '../src/transparentColor';

afterEach(cleanup);

const near = (got: readonly number[], want: readonly number[]) =>
  want.forEach((v, i) => expect(got[i]).toBeCloseTo(v, 6));

describe('the crop frame', () => {
  it('follows its handles and stays inside the picture', () => {
    const whole: Crop = [0, 0, 0, 0];
    near(dragCrop(whole, 'w', 0.2, 0.9), [0.2, 0, 0, 0]);
    near(dragCrop(whole, 'se', -0.1, -0.3), [0, 0, 0.1, 0.3]);
    near(dragCrop(whole, 'n', 0, -0.5), whole);
    near(dragCrop([0, 0, 0.5, 0], 'w', 0.9, 0), [0.48, 0, 0.5, 0]);
  });

  it('keeps its size while the picture moves behind it', () => {
    near(dragCrop([0.2, 0.1, 0.2, 0.1], 'move', 0.1, -0.05), [0.1, 0.15, 0.3, 0.05]);
    near(dragCrop([0.2, 0.1, 0.2, 0.1], 'move', 1, 1), [0, 0, 0.4, 0.2]);
  });

  it('reads the pointer along the axes of a turned or mirrored picture', () => {
    near(intoPicture(0, 10, 90, [false, false]), [10, 0]);
    near(intoPicture(10, 5, 0, [true, false]), [-10, 5]);
  });
});

describe('the pixel under the pointer', () => {
  it('is found in a cropped, mirrored and turned picture', () => {
    const frame = { w: 100, h: 50, rot: 0 };
    near(pointInPicture(0, 0, frame, [false, false], [0.2, 0, 0, 0]), [0.6, 0.5]);
    near(pointInPicture(-50, 0, frame, [true, false], [0, 0, 0, 0]), [1, 0.5]);
    near(pointInPicture(0, 50, { ...frame, rot: 90 }, [false, false], [0, 0, 0, 0]), [1, 0.5]);
  });
});

const show = () => {
  const sent: SlideCommand[] = [];
  const run = vi.fn((cmd: SlideCommand) => {
    sent.push(cmd);
    const answers: Record<string, unknown> = {
      pictureInfo: { picture: { fx: {}, crop: [10_000, 0, 0, 0] } },
      picturePreviews: { picture: { previews: ['QUJD'] } },
      shapeFormat: {
        shapeFormat: { box: { x: 100, y: 50, w: 90, h: 60, rot: 0 }, flip: [false, false] },
      },
    };
    return Promise.resolve((answers[cmd.cmd] ?? {}) as SlideEditResult);
  });
  const onExit = vi.fn();
  const leaveRef: MutableRefObject<(() => void) | null> = { current: null };
  render(
    <CropOverlay
      scale={2}
      run={run}
      onExit={onExit}
      leaveRef={leaveRef}
      labels={{ overlay: 'Cropping', handle: (h) => h }}
    />,
  );
  return { sent, onExit, leaveRef };
};

describe('cropping on the slide', () => {
  it('shows the whole picture around its frame', async () => {
    show();
    const o = await screen.findByTestId('crop-overlay');
    // 90 pt are 90 % of the picture: 200 px wide, 20 px of them left of the frame.
    expect(o.style.width).toBe('200px');
    expect(o.style.left).toBe('180px');
  });

  it('moves the edge whose handle is dragged', async () => {
    const { sent } = show();
    const o = await screen.findByTestId('crop-overlay');
    const handle = screen.getByRole('button', { name: 's' });
    fireEvent.pointerDown(handle, { button: 0, clientX: 0, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 5, clientY: 88, pointerId: 1 });
    fireEvent.pointerUp(handle, { pointerId: 1 });
    fireEvent.keyDown(o, { key: 'Escape' });
    // 12 of 120 px.
    expect(sent.at(-1)).toEqual({ cmd: 'pictureCrop', crop: [10_000, 0, 0, 10_000] });
  });

  it('crops once, when it ends', async () => {
    const { sent, onExit } = show();
    await screen.findByTestId('crop-overlay');
    fireEvent.keyDown(screen.getByRole('button', { name: 'e' }), { key: 'ArrowLeft' });
    fireEvent.keyDown(screen.getByRole('button', { name: 'e' }), { key: 'ArrowLeft' });
    expect(sent.some((c) => c.cmd === 'pictureCrop')).toBe(false);
    fireEvent.keyDown(screen.getByTestId('crop-overlay'), { key: 'Enter' });
    expect(sent.filter((c) => c.cmd === 'pictureCrop')).toEqual([
      { cmd: 'pictureCrop', crop: [10_000, 0, 2_000, 0] },
    ]);
    expect(onExit).toHaveBeenCalledTimes(1);
  });

  it('changes nothing when nothing was dragged, and ends from outside', async () => {
    const { sent, onExit, leaveRef } = show();
    await screen.findByTestId('crop-overlay');
    leaveRef.current?.();
    fireEvent.pointerDown(document.body);
    await waitFor(() => expect(onExit).toHaveBeenCalled());
    expect(sent.some((c) => c.cmd === 'pictureCrop')).toBe(false);
  });
});

describe('Crop ▾', () => {
  it('offers the shapes and the ratios beside its commands', async () => {
    const exec = vi.fn();
    const send = vi.fn();
    const c = { t: (k: string) => k, exec } as unknown as RibbonContext;
    render(<CropMenu c={c} send={send} close={vi.fn()} />);
    fireEvent.click(screen.getByText('pictureTools.crop'));
    expect(exec).toHaveBeenLastCalledWith('picture.cropOnSlide');
    fireEvent.click(screen.getByText('slideMenus.aspectRatio'));
    fireEvent.click(await screen.findByText('16:9'));
    expect(send).toHaveBeenLastCalledWith({ cmd: 'pictureCropAspect', ratio: '16:9' });
    fireEvent.click(screen.getByText('slideMenus.cropToShape'));
    const shape = document.querySelector('[data-command="shape.change.ellipse"]');
    expect(shape).not.toBeNull();
    fireEvent.click(shape!);
    expect(send).toHaveBeenLastCalledWith({ cmd: 'pictureCropShape', preset: 'ellipse' });
  });
});
