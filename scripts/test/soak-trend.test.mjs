import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { describe, it } from 'node:test';
import { soakTrend } from '../lib/soak-trend.mjs';

const every30s = (values) => values.map((privateMB, i) => ({ elapsedMs: i * 30_700, privateMB }));

describe('memory soak trend', () => {
  it('a run that ends lower than it began is not growing (CI run 160348344318)', () => {
    // The last value is the final sample: tail start 233.7 MB + the 40.8 MB the run reported.
    const samples = every30s([
      251, 383.8, 366.5, 369.4, 372.8, 301.9, 300.2, 233.7, 275.6, 272.2, 274, 282.7, 284, 280.1,
      279.4, 278.6, 265.1, 269.6, 260.2, 254.9, 274.5,
    ]);
    const t = soakTrend(samples);
    assert.equal(t.growing, false);
    assert.ok(t.growthMB < 0, `growth ${t.growthMB}`);
  });

  // Recorded runs that did leak (docs/perf/RESULTS.md) must still fail.
  for (const name of [
    'round2-soak-ryzen7-7435hs',
    'round3-heap-ryzen7-7435hs',
    'round3-immediate-soak-ryzen7-7435hs',
    'round3-soak-ryzen7-7435hs',
  ]) {
    it(`${name} is growing`, () => {
      const file = new URL(`../../docs/perf/baselines/${name}.json`, import.meta.url);
      const json = JSON.parse(readFileSync(file, 'utf8'));
      assert.equal(soakTrend(json.soak?.samples ?? json.samples).growing, true);
    });
  }

  it('sees a slow steady leak through noise', () => {
    const noise = [0, 25, -20, 10, -5, 18, -12];
    const samples = every30s(Array.from({ length: 21 }, (_, i) => 200 + 3.5 * i + noise[i % 7]));
    assert.equal(soakTrend(samples).growing, true);
  });

  it('has no verdict from fewer than two counted samples', () => {
    assert.equal(soakTrend([]).growing, false);
    assert.equal(soakTrend(every30s([200])).growing, false);
  });
});
