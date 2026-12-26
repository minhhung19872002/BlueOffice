// @vitest-environment happy-dom
import engine from '../../../crates/bo-engine/src/doc_shapestyle.rs?raw';
import presets from '../../../crates/bo-drawingml/src/pattern.rs?raw';
import en from '../../i18n/src/locales/en-US.json';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DrawingLayout, EditCommand, EditResult } from '@blueoffice/platform';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { DOC_LINES, DOC_SHAPE_GROUPS, changeShape, shapeTool } from '../src/shapeFormat/catalog';
import { DrawingLayoutDialog, layoutChange } from '../src/shapeFormat/LayoutDialog';
import { GalleryPreview } from '../src/shapeFormat/livePreview';
import {
  GRADIENTS,
  SHAPE_STYLES,
  TEXT_GLOWS,
  TEXT_REFLECTIONS,
  TEXT_SHADOWS,
  WORDART_LOOKS,
  lookSteps,
} from '../src/shapeFormat/looks';
import { ShapesGallery } from '../src/shapeFormat/ShapesGallery';
import {
  ShapeFillPanel,
  ShapeOutlinePanel,
  TextEffectsPanel,
  WordArtPanel,
} from '../src/shapeFormat/panels';

/** The body of a table of the engine. */
const table = (name: string) => {
  const from = engine.indexOf(`pub const ${name}: `);
  expect(from, name).toBeGreaterThan(-1);
  const start = engine.indexOf('= [', from);
  return engine.slice(start, engine.indexOf('\n];', start));
};

const i18n = createI18n('en-US');
let mounted: Root | null = null;
beforeAll(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
});
afterEach(() => {
  act(() => mounted?.unmount());
  mounted = null;
  document.body.innerHTML = '';
});
const render = (node: React.ReactNode) => {
  const host = document.body.appendChild(document.createElement('div'));
  mounted = createRoot(host);
  act(() => mounted?.render(<I18nextProvider i18n={i18n}>{node}</I18nextProvider>));
};
const find = (sel: string) => {
  const el = document.querySelector<HTMLElement>(sel);
  if (!el) throw new Error(`no ${sel}`);
  return el;
};
const click = (sel: string) => act(() => find(sel).click());

describe('presets are the engine’s', () => {
  it('text shadows, reflections and glows', () => {
    const names = [...table('TEXT_SHADOWS').matchAll(/\("(\w+)"/g)].map((m) => m[1]);
    expect(TEXT_SHADOWS.map(([n]) => n)).toEqual(names);
    for (const [n] of TEXT_REFLECTIONS) expect(engine).toContain(`"${n}"`);
    const glows = [...table('TEXT_GLOWS').matchAll(/\(([\d.]+), "(\w+)"/g)];
    expect(TEXT_GLOWS.map(([r, c]) => [r, c])).toEqual(glows.map((m) => [Number(m[1]), m[2]]));
  });

  it('WordArt styles: fill, outline, shadow, glow, reflection, gradient', () => {
    const flat = table('WORDART').replace(/\s+/g, '');
    const row =
      /\((?:Some\("(\w+)"\)|None),(?:Some\(\("(\w+)",([\d.]+)\)\)|None),(true|false),(?:Some\("(\w+)"\)|None),(true|false),(?:Some\(\("(\w+)","(\w+)"\)\)|None),?\)/g;
    const looks = [...flat.matchAll(row)].map((m) => ({
      fill: m[1] ?? null,
      line: m[2] ? [m[2], Number(m[3])] : undefined,
      shadow: m[4] === 'true',
      glow: m[5],
      reflection: m[6] === 'true',
      gradient: m[7] ? [m[7], m[8]] : undefined,
    }));
    expect(looks).toHaveLength(12);
    expect(
      WORDART_LOOKS.map((l) => ({
        fill: l.fill,
        line: l.line,
        shadow: !!l.shadow,
        glow: l.glow,
        reflection: !!l.reflection,
        gradient: l.gradient,
      })),
    ).toEqual(looks);
  });

  it('nine gradient directions', () => {
    expect(GRADIENTS).toHaveLength(9);
  });
});

describe('Shapes gallery', () => {
  it('has every kind with lines first, all named', () => {
    const picked: string[] = [];
    render(<ShapesGallery label="Shapes" onPick={(id) => picked.push(id)} />);
    const tiles = [...document.querySelectorAll('[data-shape-preset]')];
    const ids = DOC_SHAPE_GROUPS.flatMap((g) => g.shapes);
    expect(tiles.length).toBe(ids.length);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids.length).toBeGreaterThan(100);
    for (const t of tiles) {
      expect(t.getAttribute('aria-label')).not.toMatch(/presetShapes|shapeFormatDoc/);
      expect(t.querySelector('path')?.getAttribute('d')).toBeTruthy();
    }
    click('[data-shape-preset="heart"]');
    expect(picked).toEqual(['heart']);
  });

  it('gives lines their arrow heads', () => {
    expect(shapeTool('line').then).toEqual([]);
    expect(shapeTool('elbowDoubleArrow')).toMatchObject({
      preset: 'bentConnector3',
      line: true,
      then: [{ cmd: 'shapeLineFormat', head: { kind: 'triangle' }, tail: { kind: 'triangle' } }],
    });
    expect(changeShape('star5')).toEqual([{ cmd: 'pictureShapePreset', preset: 'star5' }]);
    expect(changeShape('line')).toHaveLength(2);
    expect(Object.keys(DOC_LINES)).toHaveLength(9);
  });
});

describe('shape styles', () => {
  it('colour text only where there is text, and undo the shadow and glow of another style', () => {
    expect(new Set(SHAPE_STYLES.map((s) => s.id)).size).toBe(56);
    const fill = SHAPE_STYLES.find((s) => s.kind === 'fill')!;
    expect(lookSteps(fill, false).map((c) => c.cmd)).not.toContain('shapeTextFill');
    expect(lookSteps(fill, true).at(-1)).toEqual({ cmd: 'shapeTextFill', color: 'FFFFFF' });
    expect(lookSteps(fill, false)).toContainEqual({
      cmd: 'shapeEffect',
      kind: 'shadow',
      preset: 'none',
    });
    const raised = SHAPE_STYLES.find((s) => s.kind === 'raised')!;
    // The colour comes before the gradient, which varies it.
    const cmds = lookSteps(raised, false).map((c) => c.cmd);
    expect(cmds.indexOf('pictureShapeFill')).toBeLessThan(cmds.indexOf('shapeGradient'));
  });
});

describe('format panels', () => {
  it('fill, outline and WordArt send the engine’s commands', () => {
    const sent: EditCommand[] = [];
    const pick = (c: EditCommand) => void sent.push(c);
    render(
      <>
        <ShapeFillPanel
          color="4472C4"
          pick={pick}
          onPicture={() => {}}
          loadPatterns={async () => null}
        />
        <ShapeOutlinePanel pick={pick} />
        <WordArtPanel pick={pick} />
      </>,
    );
    click('[data-part="gradient"]');
    click('[data-choice="gradient:dark:3"]');
    click('[data-part="arrows"]');
    click('[data-choice="arrow:both"]');
    click('[data-choice="wordart:hollowBlue"]');
    expect(sent).toEqual([
      { cmd: 'shapeGradient', variation: 'dark', index: 3 },
      { cmd: 'shapeLineFormat', head: { kind: 'triangle' }, tail: { kind: 'triangle' } },
      { cmd: 'wordArtStyle', index: 7 },
    ]);
  });

  it('previews the choice under the pointer and stops when it leaves or the menu closes', async () => {
    const show = vi.fn();
    const sent: EditCommand[] = [];
    await act(async () => {
      render(
        <GalleryPreview show={show}>
          <TextEffectsPanel
            pick={(c) => void sent.push(c)}
            loadWarps={async () => [{ name: 'textWave1', d: 'M0 0L9 9' }]}
          />
        </GalleryPreview>,
      );
    });
    act(() => find('[data-choice="text-shadow:offsetBottom"]').focus());
    expect(show).toHaveBeenLastCalledWith([
      { cmd: 'shapeTextEffect', kind: 'shadow', preset: 'offsetBottom' },
    ]);
    click('[data-part="transform"]');
    const wave = find('[data-choice="warp:textWave1"]');
    expect(wave.getAttribute('aria-label')).not.toContain('shapeEffects');
    act(() => wave.focus());
    expect(show).toHaveBeenLastCalledWith([{ cmd: 'shapeTextWarp', preset: 'textWave1' }]);
    act(() => wave.blur());
    expect(show).toHaveBeenLastCalledWith(null);
    click('[data-part="glow"]');
    click('[data-choice="text-glow:3"]');
    expect(sent).toEqual([{ cmd: 'shapeTextEffect', kind: 'glow', preset: '3' }]);
    show.mockClear();
    act(() => mounted?.unmount());
    mounted = null;
    expect(show).toHaveBeenLastCalledWith(null);
  });
});

describe('Shape Fill › Pattern', () => {
  it('shows the pattern of the shape and sends another with the chosen colours', async () => {
    const sent: EditCommand[] = [];
    render(
      <ShapeFillPanel
        color="4472C4"
        pick={(c) => sent.push(c)}
        onPicture={() => {}}
        loadPatterns={async () => ({
          patterns: [
            { preset: 'pct50', tile: [170, 85, 170, 85, 170, 85, 170, 85] },
            { preset: 'smGrid', tile: [255, 136, 136, 136, 255, 136, 136, 136] },
          ],
          fill: { preset: 'smGrid', fg: 'C00000', bg: 'FFFF00' },
        })}
      />,
    );
    await act(async () => find('[data-part="pattern"]').click());
    const grid = find('[data-choice="pattern:smGrid"]');
    expect(grid.getAttribute('aria-current')).toBe('true');
    expect(grid.getAttribute('aria-label')).toBe('Small grid');
    const color = find('[data-testid="pattern-bg"]') as HTMLInputElement;
    expect(color.value).toBe('#ffff00');
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(
        color,
        '#00b050',
      );
      color.dispatchEvent(new Event('input', { bubbles: true }));
    });
    click('[data-choice="pattern:pct50"]');
    expect(sent).toEqual([{ cmd: 'shapePattern', preset: 'pct50', fg: 'C00000', bg: '00B050' }]);
  });

  it('names every preset of the engine', () => {
    const list = presets.slice(presets.indexOf('PRESETS'), presets.indexOf('];'));
    const names = [...list.matchAll(/"([a-zA-Z]+)"/g)].map((m) => m[1]!);
    expect(names).toHaveLength(36);
    expect(Object.keys(en.shapeFormatDoc.patterns).sort()).toEqual(names.sort());
  });
});

describe('Layout dialog', () => {
  const layout: DrawingLayout = {
    wrap: 'square',
    wrapText: 'bothSides',
    dist: [0, 0, 9, 9],
    horizontal: { relative: 'column', offset: 36 },
    vertical: { relative: 'paragraph', offset: 18 },
    moveWithText: true,
    locked: false,
    overlap: true,
    inCell: true,
    width: 144,
    height: 72,
    lockAspect: true,
    areasH: { margin: [100, 400], page: [0, 600], leftMargin: [0, 100], rightMargin: [500, 100] },
    areasV: { margin: [50, 650], page: [0, 800], topMargin: [0, 50], bottomMargin: [700, 100] },
    rotation: 0,
  };
  const open = async (tab: 'position' | 'size', l: DrawingLayout, answer: object = {}) => {
    const sent: EditCommand[] = [];
    const errors: string[] = [];
    const onClose = vi.fn();
    await act(async () => {
      render(
        <DrawingLayoutDialog
          tab={tab}
          run={async (c) => {
            sent.push(c);
            return answer as EditResult;
          }}
          query={async () => ({ drawingLayout: l }) as unknown as EditResult}
          onError={(e) => errors.push(e)}
          language="en-US"
          onClose={onClose}
        />,
      );
    });
    return { sent, errors, onClose };
  };
  const type = (sel: string, value: string) =>
    act(() => {
      const el = find(sel) as HTMLInputElement;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(el, value);
      el.dispatchEvent(new Event('input', { bubbles: true }));
    });
  const press = (sel: string) => act(async () => find(sel).click());

  it('changes several parts of the layout with one command', async () => {
    const { sent, onClose } = await open('position', layout);
    type('[data-testid="picture-x"]', '-1');
    click('[data-testid="layout-locked"]');
    await press('[data-testid="layout-tab-wrap"]');
    click('[data-testid="layout-wrap-tight"]');
    click('[data-testid="layout-side-left"]');
    await press('[data-testid="picture-position-ok"]');
    expect(sent).toEqual([
      {
        cmd: 'setDrawingLayout',
        horizontal: { relative: 'column', offset: -72 },
        locked: true,
        wrap: 'tight',
        wrapText: 'left',
      },
    ]);
    expect(onClose).toHaveBeenCalled();
  });

  it('sends nothing when nothing changed, and reports a refusal', async () => {
    const same = await open('position', layout);
    await press('[data-testid="picture-position-ok"]');
    expect(same.sent).toEqual([]);
    act(() => mounted?.unmount());
    const bad = await open('size', layout, { error: 'badSize' });
    type('[data-testid="drawing-height"]', '2');
    await press('[data-testid="drawing-size-ok"]');
    // The proportions are kept.
    expect(bad.sent).toEqual([{ cmd: 'setDrawingLayout', height: 144, width: 288 }]);
    expect(bad.errors).toEqual(['badSize']);
  });

  const pick = (sel: string, value: string) =>
    act(() => {
      const el = find(sel) as HTMLSelectElement;
      el.value = value;
      el.dispatchEvent(new Event('change', { bubbles: true }));
    });

  it('sizes and places in percent of the page', async () => {
    const { sent } = await open('size', layout);
    // The relative size starts from the size the object has: 144 of 400 pt.
    click('[data-testid="drawing-width-relative"]');
    expect((find('[data-testid="drawing-width-percent"]') as HTMLInputElement).value).toBe('36');
    type('[data-testid="drawing-width-percent"]', '50');
    pick('[data-testid="drawing-width-percent-of"]', 'page');
    await press('[data-testid="layout-tab-position"]');
    click('[data-testid="layout-x-relative"]');
    type('[data-testid="layout-x-percent"]', '10');
    await press('[data-testid="drawing-size-ok"]');
    // Locked: 300 pt wide, so 150 pt high.
    expect(sent).toEqual([
      {
        cmd: 'setDrawingLayout',
        relativeWidth: { relative: 'page', percent: 50 },
        height: 150,
        horizontal: { relative: 'margin', offset: 36, percent: 10 },
      },
    ]);
  });

  it('turns a percentage back into a length', async () => {
    const { sent } = await open('size', {
      ...layout,
      width: 200,
      relativeWidth: { relative: 'margin', percent: 50 },
      horizontal: { relative: 'margin', offset: 140, percent: 10 },
    });
    click('[data-testid="drawing-width-relative"]');
    await press('[data-testid="layout-tab-position"]');
    click('[data-testid="layout-x-absolute"]');
    await press('[data-testid="drawing-size-ok"]');
    expect(sent).toEqual([
      { cmd: 'setDrawingLayout', width: 200, horizontal: { relative: 'margin', offset: 40 } },
    ]);
  });

  it('changes one side alone once the proportions are unlocked', async () => {
    const { sent } = await open('size', layout);
    click('[data-testid="drawing-lock"]');
    type('[data-testid="drawing-height"]', '2');
    await press('[data-testid="drawing-size-ok"]');
    expect(sent).toEqual([{ cmd: 'setDrawingLayout', height: 144, lockAspect: false }]);
  });

  it('gives no position to an object in line with the text', () => {
    const inline = { ...layout, wrap: 'inline' as const };
    expect(layoutChange(layout, { ...inline, dist: [1, 1, 1, 1] })).toEqual({ wrap: 'inline' });
  });
});
