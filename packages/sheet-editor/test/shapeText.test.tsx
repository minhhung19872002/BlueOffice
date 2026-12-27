// @vitest-environment happy-dom
import type { SheetHost } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { ShapeTextEditor } from '../src/shapeText';

afterEach(cleanup);

const look = {
  text: '',
  font: 'Calibri',
  size: 11,
  insets: [0, 0, 0, 0],
  anchor: 'top',
  align: 'left',
  wrap: true,
};

it('adds what is typed to the text just set, whatever was read before', async () => {
  const reads: ((v: unknown) => void)[] = [];
  const exec = vi.fn((c: { cmd: string }) =>
    c.cmd === 'shapeText' ? new Promise((r) => reads.push(r)) : Promise.resolve(null),
  );
  const editor = (revision: number) => (
    <ShapeTextEditor
      host={{ exec } as unknown as SheetHost}
      sheet={0}
      index={0}
      revision={revision}
      box={{ x: 0, y: 0, w: 90, h: 40 }}
      scale={1}
      label="Text"
      onKey={() => {}}
      onShortcut={() => null}
      onChanged={() => Promise.resolve()}
      fail={() => {}}
      handle={{ current: null }}
      open={false}
      onOpened={() => {}}
      onReady={() => {}}
    />
  );
  const { rerender } = render(editor(1));
  await act(async () => reads[0]!(look));
  const box = screen.getByTestId<HTMLTextAreaElement>('shape-text');
  fireEvent.input(box, { target: { value: 'one' } });
  // The shape is read again while it is typed in; the answer comes after Escape.
  rerender(editor(2));
  await act(async () => fireEvent.keyDown(box, { key: 'Escape' }));
  await act(async () => reads[1]!(look));
  expect(exec).toHaveBeenCalledWith({ cmd: 'setShapeText', sheet: 0, index: 0, text: 'one' });
  expect(box.value).toBe('one');
  fireEvent.input(box, { target: { value: `${box.value}!` } });
  await act(async () => fireEvent.keyDown(box, { key: 'Escape' }));
  expect(exec).toHaveBeenLastCalledWith({ cmd: 'setShapeText', sheet: 0, index: 0, text: 'one!' });
});
