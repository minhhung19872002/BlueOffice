// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogCheck,
  dialogKeyDown,
  lengthUnit,
  parseSpin,
  POINTS,
  spinText,
} from '../src';

afterEach(cleanup);

describe('dialog parts', () => {
  it('takes the access key out of a label', () => {
    expect(accelText('Li&ne spacing:')).toBe('Line spacing:');
  });

  it('the × of a dialog closes it and stays out of the Tab order', () => {
    const change = vi.fn();
    render(
      <Dialog open onOpenChange={change} title="Name">
        <input />
      </Dialog>,
    );
    const close = screen.getByRole('button', { name: 'Close dialog' });
    expect(close.tabIndex).toBe(-1);
    fireEvent.click(close);
    expect(change).toHaveBeenCalledWith(false);
  });

  it('reads and writes lengths with their unit', () => {
    const inch = lengthUnit('en-US');
    expect(spinText(720, inch)).toBe('0.5"');
    expect(parseSpin('0.25', inch)).toBe(360);
    expect(parseSpin('2.54 cm', inch)).toBe(1440);
    expect(parseSpin('36 pt', inch)).toBe(720);
    expect(parseSpin('abc', inch)).toBeNull();
    expect(spinText(567, lengthUnit('vi-VN'))).toBe('1 cm');
    expect(parseSpin('6', POINTS)).toBe(120);
  });

  it('Alt+letter works a control; a shared letter only moves to it', () => {
    const pressed = vi.fn();
    function Page() {
      const [on, setOn] = useState(false);
      return (
        <div data-testid="page" onKeyDown={dialogKeyDown}>
          <DialogCheck text="&Keep" checked={on} onChange={setOn} testId="keep" />
          <DialogCheck text="&Don't" checked={false} onChange={pressed} testId="dont" />
          <DialogButton text="Set As &Default" onClick={pressed} testId="default" />
        </div>
      );
    }
    render(<Page />);
    const page = screen.getByTestId('page');
    const alt = (key: string) =>
      fireEvent.keyDown(page, { key, code: `Key${key.toUpperCase()}`, altKey: true });
    alt('k');
    expect((screen.getByTestId('keep') as HTMLInputElement).checked).toBe(true);
    alt('d');
    expect(document.activeElement).toBe(screen.getByTestId('dont'));
    alt('d');
    expect(document.activeElement).toBe(screen.getByTestId('default'));
    expect(pressed).not.toHaveBeenCalled();
  });
});
