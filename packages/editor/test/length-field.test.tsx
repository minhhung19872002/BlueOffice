// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Field } from '../src/LayoutParagraph';

afterEach(cleanup);

const field = (twips: number, onCommit = vi.fn()) => (
  <Field
    id="rowHeight"
    label="Height:"
    twips={twips}
    per={1440}
    suffix={'"'}
    step={0.1}
    min={0}
    disabled={false}
    onCommit={onCommit}
  />
);
const input = () => screen.getByTestId('layout-rowHeight') as HTMLInputElement;

describe('length field of the ribbon', () => {
  it('keeps what is being typed when the measured height arrives', () => {
    const commit = vi.fn();
    const { rerender } = render(field(0, commit));
    fireEvent.change(input(), { target: { value: '1' } });
    rerender(field(302, commit));
    expect(input().value).toBe('1');
    fireEvent.keyDown(input(), { key: 'Enter' });
    expect(commit).toHaveBeenCalledWith(1440);
    rerender(field(1440, commit));
    expect(input().value).toBe('1');
  });

  it('follows the document when nothing is typed', () => {
    const { rerender } = render(field(0));
    rerender(field(302));
    expect(input().value).toBe('0.21');
    fireEvent.change(input(), { target: { value: 'x' } });
    fireEvent.blur(input());
    rerender(field(720));
    expect(input().value).toBe('0.5');
  });
});
