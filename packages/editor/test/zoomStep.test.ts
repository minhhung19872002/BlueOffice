import { expect, it } from 'vitest';
import { zoomStep } from '../src/zoomStep';

it('zooms to the next whole ten percent and back', () => {
  expect([1, 1.1, 0.97, 2.3].map((z) => zoomStep(z, 1))).toEqual([1.1, 1.2, 1, 2.4]);
  expect([1, 1.1, 0.97, 2.3].map((z) => zoomStep(z, -1))).toEqual([0.9, 1, 0.9, 2.2]);
});
