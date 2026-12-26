// The fidelity report without its validator: an error, and never a file that "passed".
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../fidelity-report.mjs', import.meta.url));

/** Runs the report over one document; `bo-cli convert` copies it, no `dotnet` is on the PATH. */
function report(...flags) {
  const dir = mkdtempSync(join(tmpdir(), 'bo-fidelity-'));
  try {
    mkdirSync(join(dir, 'corpus/doc'), { recursive: true });
    mkdirSync(join(dir, 'bin'));
    writeFileSync(join(dir, 'corpus/doc/tables-01.docx'), 'x');
    const history = join(dir, 'history.csv');
    // An earlier run that had no validator either.
    writeFileSync(history, 'date,commit,group,files,converted,valid_out\n2026-01-01,a,doc,1,1,\n');
    const cli = join(dir, 'cli.cjs');
    writeFileSync(
      cli,
      `const [, name, , , , , to] = process.argv;
       if (/convert$/.test(name)) { require('fs').copyFileSync(process.argv[2], to); process.exit(0); }`,
    );
    const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^path$/i.test(k)));
    const r = spawnSync(
      process.execPath,
      [script, '--corpus', join(dir, 'corpus'), '--report', join(dir, 'r.md')].concat(
        ['--history', history, '--work', join(dir, 'work')],
        flags,
      ),
      {
        encoding: 'utf8',
        env: {
          ...env,
          PATH: join(dir, 'bin'),
          BO_CLI: process.execPath,
          NODE_OPTIONS: `--require "${cli.replaceAll('\\', '/')}"`,
        },
      },
    );
    return {
      status: r.status,
      stderr: r.stderr,
      md: readFileSync(join(dir, 'r.md'), 'utf8'),
      history: readFileSync(history, 'utf8').trim().split('\n').slice(2),
    };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function saysNotRun({ md, history }) {
  assert.match(md, /\| doc \(\.docx\) \| 1 \| 1 \(100\.0 %\) \| chưa chạy \| chưa chạy \|/);
  assert.match(md, /\| doc \| tables \| 1 \| chưa chạy \| chưa chạy \| {2}\| chưa chạy \|/);
  assert.match(md, /\| doc \| chưa chạy \|/);
  assert.equal(history.length, 2);
  for (const line of history) assert.match(line, /,1,1,$/);
}

test('a validator that cannot be built is an error', () => {
  const r = report();
  assert.equal(r.status, 2, r.stderr);
  assert.match(r.stderr, /OpenXmlValidator could not be built/);
  assert.match(r.md, /## OpenXmlValidator chưa chạy/);
  saysNotRun(r);
});

test('--no-validate is no error, and nothing counts as passed', () => {
  const r = report('--no-validate');
  assert.equal(r.status, 0, r.stderr);
  saysNotRun(r);
});
