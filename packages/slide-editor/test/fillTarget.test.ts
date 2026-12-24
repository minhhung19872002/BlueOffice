import { expect, it } from 'vitest';
import type { SlideEditResult } from '@blueoffice/platform';
import { fillTarget } from '../src/fillTarget';

const state = (kinds: string[], selected: number[] = [], more: object = {}) =>
  ({
    placeholderKinds: kinds,
    placeholderShapes: kinds.map((_, i) => i + 2),
    selection: selected.map((id) => ({ id })),
    ...more,
  }) as unknown as SlideEditResult;

it('a new object goes into the first empty placeholder that takes it, or the selected one', () => {
  expect(fillTarget(state(['title', 'obj', 'obj']), 'picture')).toBe(3);
  expect(fillTarget(state(['title', 'obj', 'obj'], [4]), 'chart')).toBe(4);
  expect(fillTarget(state(['title', 'obj'], [2]), 'table')).toBe(3);
  expect(fillTarget(state(['title', 'pic', 'body']), 'picture')).toBe(3);
});

it('lies free where no placeholder takes it, and in the master views', () => {
  expect(fillTarget(state(['title', 'pic', 'body']), 'chart')).toBeUndefined();
  expect(fillTarget(state(['ctrTitle', 'subTitle']), 'picture')).toBeUndefined();
  expect(fillTarget(state(['obj'], [], { masterView: {} }), 'picture')).toBeUndefined();
  expect(fillTarget(null, 'picture')).toBeUndefined();
});
