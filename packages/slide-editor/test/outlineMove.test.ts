import { describe, expect, it } from 'vitest';
import { foldedLines, moveLine, type OutlineLine } from '../src/outlineModel';

const title = (text: string, slide: number): OutlineLine => ({
  kind: 'title',
  level: 0,
  text,
  slide,
});
const bullet = (text: string): OutlineLine => ({ kind: 'bullet', level: 0, text, slide: null });
const lines = [title('A', 0), bullet('a1'), bullet('a2'), title('B', 1), bullet('b1')];
const texts = (l: OutlineLine[]) => l.map((x) => x.text).join(' ');

describe('outline: moving and folding', () => {
  it('a bullet changes places with its neighbour, on into the next slide', () => {
    const down = moveLine(lines, 1, 1)!;
    expect(texts(down.lines)).toBe('A a2 a1 B b1');
    expect(down.focus).toBe(2);
    expect(texts(moveLine(lines, 2, 1)!.lines)).toBe('A a1 B a2 b1');
    expect(texts(moveLine(lines, 4, -1)!.lines)).toBe('A a1 a2 b1 B');
  });

  it('the first line stays a title; titles and the ends do not move', () => {
    expect(moveLine(lines, 1, -1)).toBeNull();
    expect(moveLine(lines, 3, -1)).toBeNull();
    expect(moveLine(lines, 4, 1)).toBeNull();
  });

  it('a folded slide shows its title only', () => {
    expect(foldedLines(lines, new Set([0]))).toEqual([false, true, true, false, false]);
    expect(foldedLines(lines, new Set())).not.toContain(true);
  });
});
