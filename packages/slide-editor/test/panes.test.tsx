// @vitest-environment happy-dom
import { cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { EngineHost } from '@blueoffice/platform';
import { NotesPane, NOTES_MIN } from '../src/NotesPane';
import { CoverMasks, coverMask, useSlideCovers } from '../src/covers';
import { useInputLanguage } from '../src/inputLanguage';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
// This test environment has no storage of its own.
beforeEach(() => {
  const kept = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => kept.get(k) ?? null,
    setItem: (k: string, v: string) => void kept.set(k, v),
  });
});

describe('NotesPane', () => {
  const pane = () => (
    <NotesPane label="Notes" resizeLabel="Height">
      text
    </NotesPane>
  );
  const height = () => screen.getByTestId('notes-pane').style.height;

  it('opens at one line, follows the keyboard and is remembered', () => {
    const { unmount } = render(pane());
    expect(height()).toBe(`${NOTES_MIN}px`);
    const bar = screen.getByRole('separator', { name: 'Height' });
    fireEvent.keyDown(bar, { key: 'ArrowUp' });
    fireEvent.keyDown(bar, { key: 'ArrowUp' });
    expect(bar.getAttribute('aria-valuenow')).toBe('64');
    fireEvent.keyDown(bar, { key: 'ArrowDown' });
    expect(height()).toBe('48px');
    unmount();
    render(pane());
    expect(height()).toBe('48px');
    // A double click: one line again.
    fireEvent.doubleClick(screen.getByRole('separator'));
    expect(height()).toBe(`${NOTES_MIN}px`);
  });

  it('is dragged by its upper edge and never less than a line', () => {
    render(pane());
    const bar = screen.getByRole('separator');
    fireEvent.pointerDown(bar, { clientY: 500, pointerId: 1 });
    fireEvent.pointerMove(bar, { clientY: 400, pointerId: 1 });
    expect(height()).toBe('132px');
    fireEvent.pointerMove(bar, { clientY: 700, pointerId: 1 });
    expect(height()).toBe(`${NOTES_MIN}px`);
    fireEvent.pointerUp(bar, { clientY: 450, pointerId: 1 });
    expect(height()).toBe('82px');
    expect(localStorage.getItem('bo.slide.notesHeight')).toBe('82');
  });
});

describe('covers', () => {
  it('asks once per change for the shapes given and masks only those covered', async () => {
    const slideCommand = vi.fn(async () => ({ slideCovers: [{ id: 7, d: 'M0 0Z' }] }));
    const engine = { slideCommand } as unknown as EngineHost;
    function Probe({ ids }: { ids: number[] }) {
      const covers = useSlideCovers(engine, 1, 2, ids);
      return (
        <svg data-seven={coverMask(covers, 'ph', 7)} data-eight={coverMask(covers, 'ph', 8)}>
          <CoverMasks covers={covers} layer="ph" width={100} height={50} />
        </svg>
      );
    }
    const { container, rerender } = render(<Probe ids={[]} />);
    expect(slideCommand).not.toHaveBeenCalled();
    rerender(<Probe ids={[8, 7, 8]} />);
    const svg = container.querySelector('svg')!;
    await waitFor(() => expect(svg.getAttribute('data-seven')).toBe('url(#ph-cover-7)'));
    expect(svg.getAttribute('data-eight')).toBeNull();
    expect(container.querySelector('mask#ph-cover-7 path')?.getAttribute('d')).toBe('M0 0Z');
    rerender(<Probe ids={[7, 8]} />);
    expect(slideCommand.mock.calls).toEqual([[{ cmd: 'slideCovers', slide: 2, ids: [7, 8] }]]);
  });
});

describe('useInputLanguage', () => {
  it('reads the keyboard at start and after a key that may switch it', async () => {
    let now = 'en-US';
    const shell = { inputLanguage: vi.fn(async () => now) };
    const { result } = renderHook(() => useInputLanguage(shell));
    await waitFor(() => expect(result.current()).toBe('en-US'));
    now = 'vi-VN';
    fireEvent.keyUp(window, { key: 'a' });
    expect(shell.inputLanguage).toHaveBeenCalledTimes(1);
    fireEvent.keyUp(window, { key: 'Shift' });
    await waitFor(() => expect(result.current()).toBe('vi-VN'));
  });
});
