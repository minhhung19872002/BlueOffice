import type { DocObject } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { currentObject, groupable, keepPicks, objectAt, togglePick } from '../src/DocSelectionPane';

const object = (p: number, more: Partial<DocObject> = {}): DocObject => ({
  kind: 'shape',
  number: p,
  name: '',
  hidden: false,
  alt: '',
  floating: true,
  selection: { anchor: { p, o: 0 }, focus: { p, o: 3 } },
  selected: false,
  ...more,
});

describe('objects picked together', () => {
  it('adds the selected one first, and takes a picked one out', () => {
    const [a, b] = [object(1, { selected: true }), object(2)];
    const both = togglePick([], b, a);
    expect(both).toEqual([a, b]);
    expect(togglePick(both, a, a)).toEqual([b]);
    // The selected object alone: nothing else to pick.
    expect(togglePick([], a, a)).toEqual([]);
  });

  it('starts from the shape just drawn while the caret is still after it', () => {
    const [a, b] = [object(1), object(2)];
    expect(currentObject([a, b], { para: 2, at: 0 })).toBe(b);
    expect(currentObject([a, b], null)).toBeUndefined();
    const chosen = object(1, { selected: true });
    expect(currentObject([chosen, b], { para: 2, at: 0 })).toBe(chosen);
  });

  it('groups floating shapes and pictures, never an embedded or hidden object', () => {
    expect(groupable([object(1), object(2, { kind: 'picture' })])).toBe(true);
    expect(groupable([object(1)])).toBe(false);
    expect(groupable([object(1), object(2, { kind: 'embedded' })])).toBe(false);
    expect(groupable([object(1), object(2, { hidden: true })])).toBe(false);
    expect(groupable([object(1), object(2, { floating: false })])).toBe(false);
  });

  it('keeps the picks while one of them is selected', () => {
    const picked = [object(1), object(2)];
    expect(keepPicks(picked, [object(1, { selected: true }), object(2)])).toHaveLength(2);
    expect(keepPicks(picked, [object(1), object(2)])).toEqual([]);
    expect(keepPicks(picked, [object(1, { selected: true })])).toEqual([]);
  });

  it('finds the object on top at a point', () => {
    const frame = { page: 0, x: 10, y: 10, w: 50, h: 50 };
    const low = object(1, { frame, layer: 5 });
    const top = object(2, { frame: { ...frame, x: 40 }, layer: 1 });
    expect(objectAt([low, top], { page: 0, x: 45, y: 20 })).toBe(low);
    expect(objectAt([low, top], { page: 0, x: 80, y: 20 })).toBe(top);
    expect(objectAt([low, top], { page: 1, x: 45, y: 20 })).toBeUndefined();
    expect(objectAt([{ ...low, floating: false }], { page: 0, x: 45, y: 20 })).toBeUndefined();
  });
});
