// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, SheetView } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NotesLayer, NotesLink } from '../src/notes';

afterEach(cleanup);

type Rect = { x: number; y: number; w: number; h: number };
const toScreen = (r: Rect | null) => r;
const view = { sheet: 0, width: 900, height: 600 } as SheetView;
const none: never[] = [];

function setup() {
  let place: (r: Rect | null) => void = () => undefined;
  const host = {
    exec: vi.fn(async () => []),
    rangeRect: vi.fn(() => new Promise<Rect | null>((done) => (place = done))),
  } as unknown as SheetHost;
  const exec = vi.fn(async (_: SheetCommand) => null);
  const onDone = vi.fn();
  const link = new NotesLink();
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <NotesLayer
        host={host}
        view={view}
        revision={0}
        scale={1}
        headers={null}
        toScreen={toScreen}
        threads={none}
        author=""
        link={link}
        exec={exec}
        onDone={onDone}
      />
    </I18nextProvider>,
  );
  return { link, exec, onDone, place: (r: Rect | null) => act(async () => place(r)) };
}

describe('a new note', () => {
  it('takes the keys before the engine has said where its cell is', async () => {
    const { link, exec, place } = setup();
    // As from the key: the next key must find the note, not the cell under it.
    link.edit({ row: 1, col: 3 });
    const text = document.activeElement as HTMLTextAreaElement;
    expect(screen.getByTestId('note-editor').contains(text)).toBe(true);
    fireEvent.change(text, { target: { value: 'Se' } });
    await place({ x: 200, y: 20, w: 64, h: 15 });
    expect(document.activeElement).toBe(text);
    expect(text.value).toBe('Se');
    expect(screen.getByTestId('note-editor').style.left).toBe('273px');
    await act(async () => fireEvent.keyDown(text, { key: 'Escape' }));
    expect(exec).toHaveBeenCalledWith(
      expect.objectContaining({ cmd: 'setNote', row: 1, col: 3, text: 'Se' }),
    );
  });

  it('does not open for a cell that is not on the screen', async () => {
    const { link, exec, onDone, place } = setup();
    link.edit({ row: 900, col: 3 });
    await place(null);
    expect(screen.queryByTestId('note-editor')).toBeNull();
    expect(exec).not.toHaveBeenCalled();
    expect(onDone).toHaveBeenCalled();
  });
});
