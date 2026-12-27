// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TimeField, timeOf, timeText } from '../src/timeField';

describe('times on the ribbon', () => {
  afterEach(cleanup);

  it('are written with two digits on both sides', () => {
    expect(timeText(2000)).toBe('02.00');
    expect(timeText(750)).toBe('00.75');
    expect(timeText(75_500)).toBe('75.50');
    expect(timeText(75_500, true)).toBe('01:15.50');
    expect(timeText(0, true)).toBe('00:00.00');
  });

  it('are read however they are typed', () => {
    expect(timeOf('2')).toBe(2000);
    expect(timeOf('2,5')).toBe(2500);
    expect(timeOf(' .75 s')).toBe(750);
    expect(timeOf('01:30.50')).toBe(90_500);
    for (const x of ['', 'abc', '1:2:3', '-1', '99999']) expect(timeOf(x)).toBeNull();
  });

  const field = (ms: number | null, onChange = vi.fn()) => {
    render(
      <TimeField id="t" label="Duration" ms={ms} min={0.1} disabled={false} onChange={onChange} />,
    );
    return {
      box: screen.getByRole<HTMLInputElement>('spinbutton', { name: 'Duration' }),
      onChange,
    };
  };

  it('applies on Enter and on leaving, not after Escape or below the least', () => {
    const { box, onChange } = field(2000);
    expect(box.value).toBe('02.00');
    fireEvent.change(box, { target: { value: '3' } });
    fireEvent.keyDown(box, { key: 'Escape' });
    fireEvent.blur(box);
    fireEvent.change(box, { target: { value: '0' } });
    fireEvent.blur(box);
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(box, { target: { value: '1.5' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.blur(box);
    expect(onChange.mock.calls).toEqual([[1500]]);
  });

  it('steps by a quarter of a second', () => {
    const { box, onChange } = field(600);
    fireEvent.keyDown(box, { key: 'ArrowUp' });
    fireEvent.click(screen.getByTestId('t-down'));
    expect(onChange.mock.calls).toEqual([[750], [500]]);
  });
});
