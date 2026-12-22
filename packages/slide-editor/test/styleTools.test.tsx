// @vitest-environment happy-dom
import { CommandRegistry } from '@blueoffice/editor';
import { createI18n } from '@blueoffice/i18n';
import type { SlideCommand, SlideLook, SlideStyleGallery } from '@blueoffice/platform';
import type { RibbonItem } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  EFFECT_SETS,
  EffectsPanel,
  QUICK_COLUMNS,
  QUICK_ROWS,
  QuickStylesPanel,
  WORD_ART,
  canConvert,
  registerStyleTools,
  styleItems,
  type StyleState,
} from '../src/styleTools';

afterEach(cleanup);

const i18n = createI18n('en-US');
const t = i18n.t.bind(i18n) as (key: string, o?: Record<string, unknown>) => string;

const look: SlideLook = { fill: ['#112233ff'], lineWidth: 1, line: '#000000ff' };
const gallery: SlideStyleGallery = {
  quick: Array.from({ length: QUICK_ROWS * QUICK_COLUMNS }, () => look),
  columns: QUICK_COLUMNS,
  themeRows: 6,
  wordArt: Array.from({ length: WORD_ART }, () => look),
  effects: EFFECT_SETS.map((id) => ({ id, looks: [look, look] })),
  effect: EFFECT_SETS[1]!,
};

const shape: StyleState = {
  hasDeck: true,
  hasText: true,
  hasSelection: true,
  styleable: true,
  isShape: true,
};

function setup(state: StyleState) {
  const reg = new CommandRegistry<StyleState>();
  const run = vi.fn<(c: SlideCommand) => void>();
  const off = registerStyleTools(reg, { run, slides: () => [2, 3], wordArtText: () => 'Text' });
  const go = (id: string) => reg.execute(id, state);
  return { reg, run, off, go };
}

describe('style commands', () => {
  it('each command sends its engine command', async () => {
    const { run, go } = setup(shape);
    await go('format.quickStyle.8');
    expect(run).toHaveBeenLastCalledWith({ cmd: 'quickStyle', style: 8 });
    await go('insert.wordArt.3');
    expect(run).toHaveBeenLastCalledWith({ cmd: 'insertWordArt', style: 3, text: 'Text' });
    await go('format.wordArt.clear');
    expect(run).toHaveBeenLastCalledWith({ cmd: 'wordArtStyle' });
    await go('slide.reset');
    expect(run).toHaveBeenLastCalledWith({ cmd: 'resetSlide', slides: [2, 3] });
    await go(`design.effects.${EFFECT_SETS[0]}`);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'themeEffects', id: EFFECT_SETS[0] });
  });

  it('nothing runs where it makes no sense', async () => {
    const { run, go } = setup({ ...shape, styleable: false, hasSelection: false, masterView: {} });
    await go('format.quickStyle.0');
    await go('format.wordArt.0');
    await go('slide.reset');
    expect(run).not.toHaveBeenCalled();
  });

  it('only one text shape on a slide becomes a diagram', () => {
    expect(canConvert(shape)).toBe(true);
    expect(canConvert({ ...shape, multi: true })).toBe(false);
    expect(canConvert({ ...shape, hasText: false })).toBe(false);
    expect(canConvert({ ...shape, masterView: {} })).toBe(false);
  });
});

describe('galleries', () => {
  const picked = vi.fn();
  const item = (id: string, label: string): RibbonItem => ({
    id,
    label,
    onSelect: () => picked(id),
  });
  const items = styleItems(t, item);

  it('every tile has its own name', () => {
    for (const list of [items.quick(), items.wordArt('insert'), items.effects(), items.diagrams()])
      expect(new Set(list.map((i) => i.label)).size).toBe(list.length);
  });

  it('Quick Styles: a tile runs its command and closes the gallery', () => {
    const close = vi.fn();
    const quick = items.quick();
    render(
      <QuickStylesPanel t={t} items={quick} load={() => Promise.resolve(gallery)} close={close} />,
    );
    expect(screen.getAllByRole('button')).toHaveLength(QUICK_ROWS * QUICK_COLUMNS);
    fireEvent.click(screen.getByRole('button', { name: quick[9]!.label }));
    expect(picked).toHaveBeenLastCalledWith('format.quickStyle.9');
    expect(close).toHaveBeenCalled();
  });

  it("Effects: the theme's own set is marked", async () => {
    render(
      <EffectsPanel
        items={items.effects()}
        load={() => Promise.resolve(gallery)}
        close={() => undefined}
      />,
    );
    await waitFor(() =>
      expect(screen.getAllByRole('button')[1]!.getAttribute('aria-pressed')).toBe('true'),
    );
    expect(document.querySelectorAll('[aria-pressed="true"]')).toHaveLength(1);
  });
});
