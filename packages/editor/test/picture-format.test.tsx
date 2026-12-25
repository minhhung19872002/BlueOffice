// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DocObject, EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BibliographyPanel, CitationPanel } from '../src/CitationMenus';
import { DocSelectionPane, groupable } from '../src/DocSelectionPane';
import { EquationMenuPanel, SymbolMenuPanel } from '../src/InsertMenus';
import {
  ARTISTIC_EFFECTS,
  ArtisticPanel,
  ObjectsSize,
  PictureSize,
  PositionPanel,
} from '../src/PictureFormat';

afterEach(cleanup);
const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);
const at = (q: string) => document.querySelector(q) as HTMLButtonElement;

describe('Picture Format menus', () => {
  it('lists the artistic effects by name when there are no previews', () => {
    const send = vi.fn();
    wrap(<ArtisticPanel send={send} close={() => {}} />);
    const items = screen.getAllByRole('menuitem');
    expect(items).toHaveLength(ARTISTIC_EFFECTS.length);
    expect(items.every((i) => i.textContent === i.title)).toBe(true);
    fireEvent.click(items[1]!);
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('artistic effects show the picture and are sent by their format name', async () => {
    const send = vi.fn();
    const load = vi.fn(async () => ARTISTIC_EFFECTS.map((_, i) => `png${i}`));
    wrap(<ArtisticPanel load={load} send={send} close={() => {}} />);
    await waitFor(() => expect(at('[data-artistic="Blur"] img')).not.toBeNull());
    expect(at('[data-artistic="Marker"] img').getAttribute('src')).toBe(
      'data:image/png;base64,png1',
    );
    expect(at('[data-artistic="Blur"]').getAttribute('aria-label')).toBe('Blur');
    expect(document.querySelectorAll('[data-artistic]').length).toBe(ARTISTIC_EFFECTS.length);
    expect(document.body.textContent).not.toContain('pictureStyles.');
    fireEvent.click(at('[data-artistic="Glass"]'));
    fireEvent.click(at('[data-artistic="none"]'));
    expect(send.mock.calls.map((c) => c[0].name)).toEqual(['artisticGlass', 'none']);
  });

  it('position: places for any picture, exact positions for a floating one', () => {
    const send = vi.fn();
    const { unmount } = wrap(<PositionPanel send={send} close={() => {}} />);
    expect(document.querySelectorAll('[data-place]').length).toBe(10);
    fireEvent.click(at('[data-place="br"]'));
    expect(send).toHaveBeenCalledWith({ cmd: 'picturePosition', position: 'br' });
    expect((screen.getByTestId('position-more') as HTMLButtonElement).disabled).toBe(true);
    unmount();
    const more = vi.fn();
    wrap(<PositionPanel send={send} close={() => {}} onMore={more} />);
    fireEvent.click(screen.getByTestId('position-more'));
    expect(more).toHaveBeenCalled();
  });

  it('a new width keeps the proportions', () => {
    const onResize = vi.fn();
    wrap(<PictureSize size={{ width: 144, height: 72 }} language="en-US" onResize={onResize} />);
    const box = screen.getByTestId('layout-pictureWidth') as HTMLInputElement;
    expect(box.value).toBe('2');
    fireEvent.change(box, { target: { value: '4' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onResize).toHaveBeenCalledWith(288, 144);
  });

  it('several objects: a size they do not share is empty until one is typed', () => {
    const onSide = vi.fn();
    const sizes = [
      { w: 144, h: 72 },
      { w: 144, h: 36 },
    ];
    wrap(<ObjectsSize sizes={sizes} language="en-US" onSide={onSide} />);
    const [w, h] = ['layout-pictureWidth', 'layout-pictureHeight'].map(
      (id) => screen.getByTestId(id) as HTMLInputElement,
    ) as [HTMLInputElement, HTMLInputElement];
    expect([w.value, h.value]).toEqual(['2', '']);
    // An empty box is empty: no unit alone in it.
    expect([w, h].map((x) => x.nextElementSibling?.textContent)).toEqual(['"', '']);
    fireEvent.blur(h);
    expect(onSide).not.toHaveBeenCalled();
    fireEvent.change(h, { target: { value: '1' } });
    fireEvent.keyDown(h, { key: 'Enter' });
    expect(onSide).toHaveBeenCalledWith('h', 72);
  });

  it('the arrows inside the box step the size; a box without an object does nothing', () => {
    const onResize = vi.fn();
    const props = { language: 'en-US', onResize };
    const { unmount } = wrap(<PictureSize size={{ width: 144, height: 72 }} {...props} />);
    const up = document.querySelectorAll('[data-spin="up"]')[1]!;
    fireEvent.mouseDown(up);
    expect(onResize.mock.calls[0]?.[0]).toBeGreaterThan(144);
    unmount();
    onResize.mockClear();
    wrap(<PictureSize size={null} {...props} />);
    fireEvent.mouseDown(document.querySelector('[data-spin="up"]')!);
    expect(onResize).not.toHaveBeenCalled();
  });
});

describe('Selection pane', () => {
  const object = (o: number, more: Partial<DocObject> = {}): DocObject => ({
    kind: 'shape',
    number: o,
    name: '',
    hidden: false,
    alt: '',
    floating: true,
    selection: { anchor: { p: 0, o }, focus: { p: 0, o: o + 3 } },
    selected: false,
    ...more,
  });

  it('floating shapes, text boxes, pictures and groups can be grouped', () => {
    expect(groupable([object(1), object(4, { kind: 'textBox' })])).toBe(true);
    expect(groupable([object(1)])).toBe(false);
    expect(groupable([object(1), object(4, { kind: 'picture' })])).toBe(true);
    expect(groupable([object(1), object(4, { kind: 'embedded' })])).toBe(false);
    expect(groupable([object(1), object(4, { floating: false })])).toBe(false);
  });

  it('Ctrl+click adds to the selected object; in line with the text there is no eye', async () => {
    const objects = [
      object(1, { selected: true }),
      object(4),
      object(7, { kind: 'picture', floating: false }),
    ];
    const run = vi.fn();
    const onPick = vi.fn();
    wrap(
      <DocSelectionPane
        query={async () => ({ objects }) as unknown as EditResult}
        run={run}
        refreshKey={1}
        picked={[]}
        onPick={onPick}
      />,
    );
    const items = await screen.findAllByTestId('selection-item');
    expect(screen.getAllByTestId('selection-eye').length).toBe(2);
    fireEvent.click(items[1]!, { ctrlKey: true });
    expect(onPick).toHaveBeenCalledWith([objects[0], objects[1]]);
    expect(run).not.toHaveBeenCalled();
    fireEvent.click(items[1]!);
    expect(run).toHaveBeenCalledWith({ cmd: 'selectDrawing', selection: objects[1]!.selection });
  });
});

describe('Insert › Symbols menus', () => {
  it('a symbol goes in with one click, the picker is one more', () => {
    const props = { onInsert: vi.fn(), onMore: vi.fn(), close: vi.fn() };
    wrap(<SymbolMenuPanel {...props} />);
    expect(document.querySelectorAll('[data-symbol]').length).toBe(20);
    fireEvent.click(at('[data-symbol="≠"]'));
    expect(props.onInsert).toHaveBeenCalledWith('≠');
    fireEvent.click(at('[data-command="insert.symbol"]'));
    expect(props.onMore).toHaveBeenCalled();
  });

  it('lists the ready-made equations', async () => {
    const eq = { id: 'quadratic', linear: 'x=1' };
    const props = { onPick: vi.fn(), onNew: vi.fn(), close: vi.fn() };
    wrap(<EquationMenuPanel load={async () => [eq]} {...props} />);
    await waitFor(() => expect(at('[data-equation="quadratic"]')).not.toBeNull());
    fireEvent.click(at('[data-equation="quadratic"]'));
    expect(props.onPick).toHaveBeenCalledWith(eq);
    fireEvent.click(screen.getByTestId('equation-new'));
    expect(props.onNew).toHaveBeenCalled();
  });
});

describe('citation menus', () => {
  const source = { kind: 'Book', cited: false, placeholder: false, preview: [], citation: '' };
  const query = (citation?: object) =>
    vi.fn(
      async () =>
        ({
          cite: {
            style: 'APA',
            hasBibliography: false,
            changed: 0,
            citation,
            sources: [
              { ...source, tag: 'An1', fields: { Title: 'Bridges' } },
              { ...source, tag: 'Bi2', fields: { Title: 'Roads' } },
            ],
          },
        }) as unknown as EditResult,
    );

  it('a source is cited with one click, or joins the citation at the caret', async () => {
    const run = vi.fn(async (_: EditCommand) => null);
    const props = { run, language: 'en-US', exec: vi.fn(), close: vi.fn() };
    const { unmount } = wrap(<CitationPanel {...props} query={query()} />);
    fireEvent.click((await screen.findAllByTestId('citation-source'))[1]!);
    expect(run.mock.calls[0]?.[0]).toMatchObject({
      cmd: 'citeInsert',
      citation: { items: [{ tag: 'Bi2' }] },
    });
    unmount();
    wrap(<CitationPanel {...props} query={query({ items: [{ tag: 'An1' }] })} />);
    const [first, second] = await screen.findAllByTestId('citation-source');
    fireEvent.click(first!);
    expect(run).toHaveBeenCalledTimes(1);
    fireEvent.click(second!);
    expect(run.mock.calls[1]?.[0]).toEqual({
      cmd: 'citeEdit',
      citation: { items: [{ tag: 'An1' }, { tag: 'Bi2' }] },
    });
    fireEvent.click(screen.getByTestId('citation-new-source'));
    expect(props.exec).toHaveBeenCalledWith('references.newSource');
  });

  it('the bibliography goes under the chosen heading', () => {
    const run = vi.fn(async (_: EditCommand) => null);
    wrap(<BibliographyPanel run={run} language="en-US" exec={() => {}} close={() => {}} />);
    fireEvent.click(screen.getByTestId('bibliography-worksCited'));
    fireEvent.click(screen.getByTestId('bibliography-none'));
    expect(run.mock.calls.map((c) => (c[0] as { heading?: string }).heading)).toEqual([
      'Works Cited',
      undefined,
    ]);
  });
});
