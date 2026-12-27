// @vitest-environment happy-dom
import { cleanup, fireEvent, render } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EditOpening, playKeys, putText, type HeldKey } from '../src/cellTyping';

afterEach(cleanup);

const key = (k: string, more: Partial<HeldKey> = {}): HeldKey => ({
  key: k,
  code: '',
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  ...more,
});

function Box({ opening, onEnter }: { opening?: EditOpening; onEnter?: (text: string) => void }) {
  const [text, setText] = useState('abc');
  return (
    <textarea
      aria-label="box"
      value={text}
      onChange={(e) => setText(e.target.value)}
      onKeyDown={(e) => {
        if (opening?.hold(e)) return;
        if (e.key !== 'Enter') return;
        e.preventDefault();
        onEnter?.(text);
        setText('');
      }}
    />
  );
}

describe('typing order of a cell', () => {
  it('plays keys back in order, each one on the result of the one before', () => {
    const entered: string[] = [];
    const box = render(<Box onEnter={(t) => entered.push(t)} />).getByLabelText(
      'box',
    ) as HTMLTextAreaElement;
    box.setSelectionRange(3, 3);
    const keys = [
      'd',
      'ArrowLeft',
      'ArrowLeft',
      'x',
      'y',
      'Backspace',
      'Delete',
      'Enter',
      'n',
      'ế',
    ];
    playKeys(
      () => box,
      keys.map((k) => key(k)),
    );
    expect(entered).toEqual(['abxd']);
    expect(box.value).toBe('nế');
  });

  it('leaves the text alone for shortcuts, and takes a pair of surrogates as one letter', () => {
    const box = render(<Box />).getByLabelText('box') as HTMLTextAreaElement;
    putText(() => box, 'a😀b', 3);
    playKeys(
      () => box,
      [key('c', { ctrlKey: true }), key('Backspace'), key('@', { ctrlKey: true, altKey: true })],
    );
    expect(box.value).toBe('a@b');
  });

  it('holds keys while an edit opens, not those of an input method', () => {
    const opening = new EditOpening();
    const box = render(<Box opening={opening} />).getByLabelText('box');
    const keys = opening.begin()!;
    expect(opening.begin()).toBeNull();
    // `false`: the default action was prevented.
    expect(fireEvent.keyDown(box, { key: 'x' })).toBe(false);
    expect(fireEvent.keyDown(box, { key: 'Process' })).toBe(true);
    fireEvent.keyDown(box, { key: 'Shift' });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(keys.map((k) => k.key)).toEqual(['x', 'Enter']);
    expect(opening.done(keys)).toBe(true);
    expect(fireEvent.keyDown(box, { key: 'x' })).toBe(true);
    // Given up by a click: nothing to open.
    const again = opening.begin()!;
    opening.cancel();
    expect(opening.done(again)).toBe(false);
  });

  it('sets the caret once: what is typed before the next frame stays in place', () => {
    const frames: FrameRequestCallback[] = [];
    const raf = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((f) => {
      frames.push(f);
      return 0;
    });
    const box = render(<Box />).getByLabelText('box') as HTMLTextAreaElement;
    putText(() => box, 'one\n', 4);
    playKeys(() => box, [key('t')]);
    frames.forEach((f) => f(0));
    playKeys(() => box, [key('w'), key('o')]);
    expect(box.value).toBe('one\ntwo');
    raf.mockRestore();
  });
});
