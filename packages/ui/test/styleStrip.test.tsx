// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { StyleStrip, stripRun } from '../src/StyleStrip';

afterEach(cleanup);
const choices = Array.from({ length: 10 }, (_, i) => ({
  id: `s${i}`,
  label: `Style ${i}`,
  preview: <i />,
}));

describe('StyleStrip', () => {
  it('starts near the current style, which stays among the first four', () => {
    const ids = (current: string | null) => stripRun(choices, current, 6).map((c) => c.id);
    expect(ids(null)).toEqual(['s0', 's1', 's2', 's3', 's4', 's5']);
    expect(ids('s3')[0]).toBe('s0');
    expect(ids('s5')).toEqual(['s4', 's5', 's6', 's7', 's8', 's9']);
    expect(ids('s9')).toEqual(['s6', 's7', 's8', 's9']);
  });

  it('shows the row of the gallery with the current style', () => {
    const many = Array.from({ length: 28 }, (_, i) => ({ id: `s${i}` }));
    const ids = (current: string) => stripRun(many, current, 7, 1).map((c) => c.id);
    // "None", s0–s5 | s6–s12 | s13–s19 | …
    expect(ids('s15')).toEqual(['s13', 's14', 's15', 's16', 's17', 's18', 's19']);
    expect(ids('s2')[0]).toBe('s0');
    // Too far to the right in its row for a short group.
    expect(ids('s18').slice(0, 4)).toContain('s18');
  });

  it('applies a preview at a click and opens the whole gallery with its arrow', () => {
    const pick = vi.fn();
    render(
      <StyleStrip
        label="Styles"
        choices={choices}
        current="s1"
        count={3}
        onPick={pick}
        testId="styles"
      >
        {() => <p>All styles</p>}
      </StyleStrip>,
    );
    expect(screen.getAllByRole('button')).toHaveLength(4);
    expect(screen.getByTestId('styles-strip-s1').getAttribute('aria-pressed')).toBe('true');
    // The document keeps the keyboard.
    expect(fireEvent.mouseDown(screen.getByTestId('styles-strip-s2'))).toBe(false);
    fireEvent.click(screen.getByTestId('styles-strip-s2'));
    expect(pick).toHaveBeenCalledWith('s2');
    fireEvent.click(screen.getByTestId('styles'));
    expect(screen.getByText('All styles')).toBeTruthy();
  });
});
