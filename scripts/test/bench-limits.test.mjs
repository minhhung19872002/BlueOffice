// The limits of the performance job: a slow or missing number is an error.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../bench-limits.mjs', import.meta.url));

/** Lines as `bo-cli bench` and criterion print them. */
const LOG = `pages: 300
open+layout+display list (median of 3): 277.7 ms
open+layout+first page display list (median): 277.8 ms
open+display lists of all 300 pages: 369.3 ms (10515731 bytes JSON)
open+export pdf: 1895.9 ms (29969303 bytes)
open+calculate (median of 3): 596.1 ms
edit lookup table cell (10 000 dependents) (median): 27.6 ms
edit one row input (median): 15.3 ms
layout/cold_300_pages   time:   [522.63 ms 533.10 ms 545.23 ms]
layout/edit_one_paragraph_relayout
                        time:   [33.777 ms 34.499 ms 35.106 ms]
recalc/load_and_calc_1m_cells_100k_formulas
                        time:   [338.61 ms 341.39 ms 345.95 ms]
edit/edit_one_cell_row_dependents
                        time:   [438.82 µs 439.49 µs 440.24 µs]
edit/edit_lookup_table_cell
                        time:   [5.9099 ms 5.9436 ms 5.9735 ms]
edit/edit_chain_head    time:   [5.8991 ms 6.0065 ms 6.1016 ms]
`;

function check(log) {
  const dir = mkdtempSync(join(tmpdir(), 'bo-bench-'));
  try {
    const file = join(dir, 'bench.log');
    writeFileSync(file, log);
    const r = spawnSync(process.execPath, [script, file], { encoding: 'utf8' });
    return { status: r.status, failed: r.stdout.split('\n').filter((l) => l.startsWith('FAIL')) };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test('the usual numbers pass', () => {
  assert.deepEqual(check(LOG), { status: 0, failed: [] });
});

test('a number above its limit is an error', () => {
  const slow = check(LOG.replace('[438.82 µs 439.49 µs', '[1.4 ms 1.5 ms'));
  assert.equal(slow.status, 1);
  assert.equal(slow.failed.length, 1);
  assert.match(slow.failed[0], /edit_one_cell_row_dependents: 1\.50 ms/);
});

test('a number that is not there is an error', () => {
  const missing = check(LOG.replace(/^open\+export pdf.*\n/m, ''));
  assert.equal(missing.status, 1);
  assert.match(missing.failed[0], /open\+export pdf: no number/);
});
