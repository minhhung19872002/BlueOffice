// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { MenuEntry, MenuLine } from '@blueoffice/ui';
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { MediaController } from '../src/mediaControl';
import { registerShowClip, runShowMediaKey, showKey } from '../src/showKeys';
import { ShowKeysPanel, showMenuLines, type ShowMenuHost } from '../src/showMenu';

afterEach(cleanup);

const key = (k: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {}) =>
  showKey({ key: k, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

describe('keys of the show', () => {
  it('menu, keys, all slides, ink, pointer and subtitles', () => {
    expect(key('F10', { shiftKey: true })).toBe('menu');
    expect(key('ContextMenu')).toBe('menu');
    expect(key('F1')).toBe('help');
    expect(key('s', { ctrlKey: true })).toBe('grid');
    expect(key('m', { ctrlKey: true })).toBe('ink');
    expect(key('a')).toBe('pointer');
    expect(key('=')).toBe('pointer');
    expect(key('j')).toBe('captions');
    // Ctrl+A is the mouse pointer tool, S alone stops the slides: `showAction` has them.
    expect(key('a', { ctrlKey: true })).toBeNull();
    expect(key('s')).toBeNull();
  });

  it('the clip: Alt with a letter, an arrow or a page key', () => {
    expect(key('p', { altKey: true })).toEqual({ media: 'toggle' });
    expect(key(' ', { ctrlKey: true })).toEqual({ media: 'toggle' });
    expect(key('End', { altKey: true })).toEqual({ media: 'nextMark' });
    expect(key('PageUp', { altKey: true, shiftKey: true })).toEqual({ media: 'back' });
    expect(key('ArrowRight', { altKey: true, shiftKey: true })).toEqual({ media: 'stepForward' });
    // A layout that types another letter with Alt: the key counts.
    expect(
      showKey({
        key: 'π',
        code: 'KeyP',
        altKey: true,
        ctrlKey: false,
        shiftKey: false,
        metaKey: false,
      }),
    ).toEqual({ media: 'toggle' });
  });

  it('go to what plays, else to the first clip; without one nothing happens', () => {
    expect(runShowMediaKey('toggle')).toBe(false);
    const clip = (isPlaying: boolean) => ({
      isPlaying,
      toggle: vi.fn(),
      pause: vi.fn(),
      seekBy: vi.fn(),
    });
    const [a, b] = [clip(false), clip(true)];
    const off = [a, b].map((c) => registerShowClip(c as unknown as MediaController));
    expect(runShowMediaKey('toggle')).toBe(true);
    expect(a.toggle).not.toHaveBeenCalled();
    expect(b.toggle).toHaveBeenCalledOnce();
    off[1]!();
    runShowMediaKey('stepBack');
    expect(a.pause).toHaveBeenCalledOnce();
    expect(a.seekBy).toHaveBeenCalledWith(-250);
    off[0]!();
    expect(runShowMediaKey('toggle')).toBe(false);
  });
});

describe('menu of the show', () => {
  const host = (o: Partial<ShowMenuHost> = {}): ShowMenuHost => ({
    first: true,
    onMove: vi.fn(),
    onLastViewed: null,
    onGrid: vi.fn(),
    zoomed: false,
    onZoom: vi.fn(),
    customShows: [],
    onPresenter: vi.fn(),
    cover: 'none',
    onCover: vi.fn(),
    inkShown: true,
    onInkShown: vi.fn(),
    hasInk: false,
    onClearInk: vi.fn(),
    tool: 'pointer',
    onTool: vi.fn(),
    paused: null,
    onPause: vi.fn(),
    onKeys: vi.fn(),
    onEnd: vi.fn(),
    ...o,
  });
  const ids = (lines: MenuLine[]) =>
    lines.flatMap((l) =>
      'separator' in l || !('id' in l) ? [] : [l.id.replace('show.menu.', '')],
    );
  const entry = (lines: MenuLine[], id: string) =>
    lines.find((l) => 'id' in l && l.id === `show.menu.${id}`) as MenuEntry;

  it('moves, screens, pointers and the end; what the show has not is left out', () => {
    const h = host();
    const lines = showMenuLines((k) => k, h);
    expect(ids(lines)).toEqual([
      'next',
      'previous',
      'lastViewed',
      'allSlides',
      'zoomIn',
      'presenter',
      'screen',
      'pointerOptions',
      'keys',
      'end',
    ]);
    expect(entry(lines, 'previous').enabled).toBe(false);
    expect(entry(lines, 'lastViewed').enabled).toBe(false);
    entry(lines, 'next').onSelect?.();
    expect(h.onMove).toHaveBeenCalledWith('next');
    const screens = entry(lines, 'screen').submenu!;
    expect(entry(screens, 'ink').checked).toBe(true);
    entry(screens, 'white').onSelect?.();
    expect(h.onCover).toHaveBeenCalledWith('white');
  });

  it('custom shows, a stopped show and the presenter view', () => {
    const start = vi.fn();
    const lines = showMenuLines(
      (k) => k,
      host({ customShows: [{ name: 'Short', onStart: start }], paused: true, onPresenter: null }),
    );
    expect(ids(lines)).toContain('resume');
    expect(ids(lines)).not.toContain('presenter');
    (entry(lines, 'customShow').submenu![0] as MenuEntry).onSelect?.();
    expect(start).toHaveBeenCalledOnce();
  });

  it('a kiosk offers only its end', () => {
    expect(ids(showMenuLines((k) => k, host(), true))).toEqual(['end']);
  });

  it('every key of the list has a text', () => {
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <ShowKeysPanel onClose={vi.fn()} />
      </I18nextProvider>,
    );
    const panel = screen.getByTestId('show-keys');
    expect(panel.querySelectorAll('dt').length).toBeGreaterThan(25);
    expect(panel.textContent).not.toContain('showMenu.');
    expect(document.activeElement).toBe(screen.getByTestId('show-keys-close'));
  });
});
