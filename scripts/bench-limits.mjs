#!/usr/bin/env node
// Limits for the benches of the CI job "Performance targets": reads the output of
// `bo-cli bench` and of criterion, and ends with 1 when a number is above its limit or missing.
//   node scripts/bench-limits.mjs <log>…
// A limit is three times what the GitHub machine (ubuntu-latest) needed on 2026-12-27, so
// noise between machines passes and a big slowdown does not. Milliseconds.
import { readFileSync } from 'node:fs';

/** [start of the line, usual number]. */
const USUAL = [
  // bo-cli bench: 300-page .docx
  ['open+layout+display list (median', 277.7],
  ['open+layout+first page display list (median', 277.8],
  ['open+display lists of all', 369.3],
  ['open+export pdf', 1895.9],
  // bo-cli bench: .xlsx with a million cells
  ['open+calculate (median', 596.1],
  ['edit lookup table cell', 27.6],
  ['edit one row input', 15.3],
  // criterion (middle estimate)
  ['layout/cold_300_pages', 533.1],
  ['layout/edit_one_paragraph_relayout', 34.5],
  ['recalc/load_and_calc_1m_cells_100k_formulas', 341.4],
  ['edit/edit_one_cell_row_dependents', 0.44],
  ['edit/edit_lookup_table_cell', 5.94],
  ['edit/edit_chain_head', 6.01],
];
const FACTOR = 3;
const MS = { ns: 1e-6, µs: 1e-3, us: 1e-3, ms: 1, s: 1e3 };

const files = process.argv.slice(2);
if (files.length === 0) {
  console.error('usage: node scripts/bench-limits.mjs <log>…');
  process.exit(2);
}
const text = files
  .map((f) => readFileSync(f, 'utf8'))
  .join('\n')
  // Colours, and the micro sign in its Greek spelling.
  .replace(/\x1b\[[0-9;]*m/g, '') // eslint-disable-line no-control-regex
  .replaceAll('μs', 'µs');

/** The number behind a name, in ms: `name …: 12.3 ms` or criterion's `name time: [low mid high]`. */
function measured(name) {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const m =
    text.match(new RegExp(`^${escaped}\\s+time:\\s+\\[\\S+ \\S+ ([\\d.]+) (\\S+)`, 'm')) ??
    text.match(new RegExp(`^${escaped}.*: ([\\d.]+) (ns|µs|us|ms|s)\\b`, 'm'));
  return m && m[2] in MS ? Number(m[1]) * MS[m[2]] : null;
}

let bad = 0;
for (const [name, usual] of USUAL) {
  const got = measured(name);
  const limit = usual * FACTOR;
  const ok = got !== null && got <= limit;
  if (!ok) bad += 1;
  const number = got === null ? 'no number in the logs' : `${got.toFixed(2)} ms`;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${number} (limit ${limit.toFixed(2)} ms)`);
}
process.exit(bad ? 1 : 0);
