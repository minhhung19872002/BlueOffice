// The whole browser suite: the web specs, those that share the system clipboard, then
// collaboration on the real server. Each part runs whatever the ones before it said, and one red
// part fails the run. (A project with `dependencies` does not start after a red one, and `a && b`
// stops at the first: both hid tests behind an unrelated failure.)
//
// Single specs: `pnpm --filter @blueoffice/e2e exec playwright test a.spec.ts --no-deps`.
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.argv.length > 2) {
  console.error('run-all.mjs takes no arguments; for single specs use `playwright test <spec>`.');
  process.exit(2);
}

const cwd = dirname(fileURLToPath(import.meta.url));
const cli = createRequire(import.meta.url).resolve('@playwright/test/cli');
const parts = [
  { name: 'web', args: ['--project=chromium'] },
  {
    name: 'clipboard',
    args: ['--project=clipboard', '--no-deps', '--output=test-results-clipboard'],
    env: { PLAYWRIGHT_HTML_OUTPUT_DIR: 'playwright-report-clipboard' },
  },
  { name: 'collaboration', args: ['-c', 'playwright.collab.config.ts'] },
];

const results = parts.map(({ name, args, env }) => {
  console.log(`\n=== ${name}`);
  const r = spawnSync(process.execPath, [cli, 'test', ...args], {
    cwd,
    stdio: 'inherit',
    env: { ...process.env, ...env },
  });
  if (r.error) console.error(r.error.message);
  return { name, ok: r.status === 0 };
});

console.log('');
for (const { name, ok } of results) console.log(`${ok ? 'passed' : 'FAILED'}  ${name}`);
process.exitCode = results.every((r) => r.ok) ? 0 : 1;
