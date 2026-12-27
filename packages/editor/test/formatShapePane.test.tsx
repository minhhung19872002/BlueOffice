// @vitest-environment happy-dom
import '@blueoffice/i18n';
import type { EditCommand, EditResult, ShapeSettings } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { fieldInstr, fieldParts } from '../src/DocDialogs';
import { FormatShapePane } from '../src/shapeFormat/FormatShapePane';

afterEach(cleanup);

const shape: ShapeSettings = {
  fill: 'FF0000',
  line: { color: '0000FF', weight: 1, dash: 'solid' },
  open: false,
  text: true,
  insets: [7.2, 3.6, 7.2, 3.6],
  anchor: 'ctr',
  style: { fillAlpha: 75_000 },
};

async function open(s: ShapeSettings) {
  const run = vi.fn<(cmd: EditCommand) => void>();
  const query = vi.fn(async () => ({ shapeSettings: s }) as unknown as EditResult);
  render(
    <FormatShapePane
      edit={{ format: { shapeTools: true } } as unknown as EditResult}
      query={query}
      run={run}
      onPicture={() => undefined}
    />,
  );
  await screen.findByTestId('shape-line-kind');
  return run;
}

const type = (id: string, value: string) => {
  const input = screen.getByTestId(id);
  fireEvent.change(input, { target: { value } });
  fireEvent.keyDown(input, { key: 'Enter' });
};

describe('FormatShapePane', () => {
  it('shows the fill and the line and changes them', async () => {
    const run = await open(shape);
    const value = (id: string) => (screen.getByTestId(id) as HTMLInputElement).value;
    const chosen = (id: string) => (screen.getByTestId(id) as HTMLInputElement).checked;
    expect(chosen('shape-fill-kind-solid')).toBe(true);
    expect(value('shape-fill-clear')).toBe('25%');
    type('shape-fill-clear', '40');
    type('shape-line-width', '2,5 pt');
    // The arrows go by a quarter of a point; the slider is one change when it is let go.
    fireEvent.click(screen.getByTestId('shape-line-width-up'));
    const slider = screen.getByTestId('shape-fill-clear-slider');
    fireEvent.change(slider, { target: { value: '50' } });
    fireEvent.change(slider, { target: { value: '60' } });
    expect(value('shape-fill-clear')).toBe('60%');
    fireEvent.pointerUp(slider);
    fireEvent.click(screen.getByTestId('shape-fill-kind-none'));
    expect(run.mock.calls.map(([c]) => c)).toEqual([
      { cmd: 'shapeTransparency', fill: 40 },
      { cmd: 'pictureShapeOutline', weight: 2.5 },
      { cmd: 'pictureShapeOutline', weight: 1.25 },
      { cmd: 'shapeTransparency', fill: 60 },
      { cmd: 'pictureShapeFill', color: 'none' },
    ]);
    // Arrow heads are for lines.
    expect(screen.queryByTestId('shape-head')).toBeNull();
    // A section folds.
    fireEvent.click(screen.getByTestId('shape-section-fill'));
    expect(screen.queryByTestId('shape-fill-kind')).toBeNull();
  });

  it('changes one amount of an effect and keeps the others', async () => {
    const run = await open({
      ...shape,
      style: { effects: { glow: { rad: 12_700 * 5, color: 0x00ff00, alpha: 60_000 } } },
    });
    fireEvent.click(screen.getByTestId('format-shape-tab-effects'));
    type('shape-glow-size', '10');
    expect(run).toHaveBeenCalledWith({
      cmd: 'shapeEffect',
      kind: 'glow',
      preset: 'custom:size=10;color=00FF00;transparency=40',
    });
  });

  it('has the arrow heads of a line but no fill and no text', async () => {
    const run = await open({ ...shape, open: true, text: false });
    expect(screen.queryByTestId('shape-fill-kind')).toBeNull();
    expect(screen.queryByTestId('format-shape-tab-text')).toBeNull();
    fireEvent.change(screen.getByTestId('shape-tail'), { target: { value: 'stealth' } });
    expect(run).toHaveBeenCalledWith({
      cmd: 'shapeLineFormat',
      tail: { kind: 'stealth', w: 'med', len: 'med' },
    });
  });
});

describe('fieldParts', () => {
  it.each([
    'DATE \\@ "d MMMM yyyy"',
    'PAGE \\* ROMAN',
    '= SUM(ABOVE) \\# 0.00',
    'REF _Ref1 \\h',
    'HYPERLINK "https://example.com/a"',
    'AUTHOR \\* MERGEFORMAT',
  ])('takes %s apart and puts it together again', (code) => {
    const p = fieldParts(code);
    expect(fieldInstr(p.kind, p.args, p.picture, p.format)).toBe(code);
  });
});
