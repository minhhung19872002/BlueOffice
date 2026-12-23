// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DocObject, EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AltTextDialog, DocSelectionPane } from '../src/DocSelectionPane';
import {
  EFFECT_KINDS,
  effectPresets,
  PictureBorderPanel,
  PictureEffectsPanel,
  QuickStylesPanel,
} from '../src/PictureStyles';

afterEach(cleanup);

const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);
const tile = (id: string) =>
  document.querySelector(`[data-picture-style="${id}"]`) as HTMLButtonElement;

describe('picture styles', () => {
  it('a quick style sends its index', () => {
    const send = vi.fn();
    const close = vi.fn();
    wrap(<QuickStylesPanel send={send} close={close} />);
    expect(document.querySelectorAll('[data-picture-style]').length).toBe(16);
    fireEvent.click(tile('quick:4'));
    expect(send).toHaveBeenCalledWith({ cmd: 'pictureQuickStyle', index: 4 });
    expect(close).toHaveBeenCalled();
  });

  it('the border takes a colour, a weight, a dash or nothing', () => {
    const send = vi.fn();
    wrap(<PictureBorderPanel send={send} close={() => {}} />);
    fireEvent.click(document.querySelector('[data-color="auto"]') as HTMLElement);
    fireEvent.click(document.querySelector('[data-border-weight="2.25"]') as HTMLElement);
    fireEvent.click(document.querySelector('[data-border-dash="dash"]') as HTMLElement);
    expect(send.mock.calls.map((c) => c[0] as unknown)).toEqual([
      { cmd: 'pictureBorder', color: 'none' },
      { cmd: 'pictureBorder', weight: 2.25 },
      { cmd: 'pictureBorder', dash: 'dash' },
    ]);
  });

  it('effects: a kind shows its presets, each with a name of its own', () => {
    const send = vi.fn();
    wrap(<PictureEffectsPanel send={send} close={() => {}} />);
    fireEvent.click(document.querySelector('[data-effect-kind="shadow"]') as HTMLElement);
    fireEvent.click(tile('shadow:outerBottomRight'));
    expect(send).toHaveBeenLastCalledWith({
      cmd: 'pictureEffect',
      kind: 'shadow',
      preset: 'outerBottomRight',
    });
    fireEvent.click(screen.getByText('No Shadow'));
    expect(send).toHaveBeenLastCalledWith({
      cmd: 'pictureEffect',
      kind: 'shadow',
      preset: 'none',
    });
    for (const kind of EFFECT_KINDS) {
      const labels = effectPresets(kind, (k, o) => i18n.t(k, o)).map((p) => p.label);
      expect(new Set(labels).size, kind).toBe(labels.length);
      for (const l of labels) expect(l).not.toMatch(/pictureStyles\.|shapeEffects\./);
    }
  });
});

const object = (o: Partial<DocObject>): DocObject => ({
  kind: 'picture',
  number: 1,
  name: '',
  hidden: false,
  alt: '',
  floating: true,
  selection: { anchor: { p: 2, o: 5 }, focus: { p: 2, o: 8 } },
  selected: false,
  ...o,
});

describe('selection pane and alt text', () => {
  const query = (objects: DocObject[]) =>
    vi.fn(async (_: EditCommand) => ({ objects }) as unknown as EditResult);

  const picks = { picked: [], onPick: () => {} };

  it('lists the objects, selects one and moves the selected picture', async () => {
    const run = vi.fn();
    const objects = [
      object({ selected: true, alt: 'Logo' }),
      object({
        kind: 'textBox',
        selection: { anchor: { p: 4, o: 0 }, focus: { p: 4, o: 3 } },
      }),
    ];
    wrap(<DocSelectionPane query={query(objects)} run={run} refreshKey="a" {...picks} />);
    const items = await screen.findAllByTestId('selection-item');
    expect(items.map((i) => i.textContent)).toEqual(['Picture 1Logo', 'Text Box 1']);
    expect(items[0]?.getAttribute('aria-current')).toBe('true');
    fireEvent.click(items[1] as HTMLElement);
    expect(run).toHaveBeenCalledWith({
      cmd: 'selectDrawing',
      selection: { anchor: { p: 4, o: 0 }, focus: { p: 4, o: 3 } },
    });
    fireEvent.click(screen.getByTestId('selection-backward'));
    expect(run).toHaveBeenLastCalledWith({ cmd: 'pictureOrder', order: 'backward' });
  });

  it('says when there is nothing, and an inline picture has no layer', async () => {
    const { unmount } = wrap(
      <DocSelectionPane query={query([])} run={() => {}} refreshKey="a" {...picks} />,
    );
    expect(await screen.findByText(/no pictures/)).toBeTruthy();
    unmount();
    wrap(
      <DocSelectionPane
        query={query([object({ selected: true, floating: false })])}
        run={() => {}}
        refreshKey="a"
        {...picks}
      />,
    );
    await screen.findByTestId('selection-item');
    expect((screen.getByTestId('selection-forward') as HTMLButtonElement).disabled).toBe(true);
  });

  it('hides, shows and renames an object', async () => {
    const run = vi.fn();
    const objects = [
      object({ selected: true, name: 'Logo' }),
      object({
        hidden: true,
        number: 2,
        selection: { anchor: { p: 9, o: 1 }, focus: { p: 9, o: 4 } },
      }),
      object({
        floating: false,
        number: 3,
        selection: { anchor: { p: 11, o: 0 }, focus: { p: 11, o: 3 } },
      }),
    ];
    wrap(<DocSelectionPane query={query(objects)} run={run} refreshKey="a" {...picks} />);
    const items = await screen.findAllByTestId('selection-item');
    expect(items[0]?.textContent).toBe('Logo');
    const eyes = screen.getAllByTestId('selection-eye') as HTMLButtonElement[];
    // None for the inline one: it cannot be hidden.
    expect(eyes.length).toBe(2);
    expect(eyes[1]?.getAttribute('aria-label')).toBe('Show Picture 2');
    fireEvent.click(eyes[1]!);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setDrawingLabel', para: 9, at: 1, hidden: false });
    run.mockClear();
    // Hide All leaves out the inline one and the one already hidden.
    fireEvent.click(screen.getByTestId('selection-hide-all'));
    expect(run.mock.calls).toEqual([[{ cmd: 'setDrawingLabel', para: 2, at: 5, hidden: true }]]);
    fireEvent.keyDown(items[0]!, { key: 'F2' });
    const box = screen.getByTestId('selection-name') as HTMLInputElement;
    expect(box.value).toBe('Logo');
    fireEvent.change(box, { target: { value: ' Seal ' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setDrawingLabel', para: 2, at: 5, name: 'Seal' });
    // An unchanged automatic name is not written.
    run.mockClear();
    fireEvent.doubleClick(screen.getAllByTestId('selection-item')[1]!);
    fireEvent.keyDown(screen.getByTestId('selection-name'), { key: 'Enter' });
    expect(run).not.toHaveBeenCalled();
  });

  it('alt text of the selected object is read and written', async () => {
    const run = vi.fn(async () => null);
    const onClose = vi.fn();
    wrap(
      <AltTextDialog
        query={query([object({ selected: true, alt: 'Old' })])}
        run={run}
        onClose={onClose}
      />,
    );
    const box = screen.getByTestId('alt-text') as HTMLTextAreaElement;
    // Nothing can be typed before the present text is there: it would be replaced.
    expect(box.readOnly).toBe(true);
    await waitFor(() => expect(box.value).toBe('Old'));
    expect(box.readOnly).toBe(false);
    fireEvent.change(box, { target: { value: ' New ' } });
    fireEvent.click(screen.getByTestId('alt-text-ok'));
    expect(run).toHaveBeenCalledWith({
      cmd: 'inspectFix',
      fix: { kind: 'altText', target: { kind: 'drawing', para: 2, at: 5 }, text: 'New' },
    });
    expect(onClose).toHaveBeenCalled();
  });
});
