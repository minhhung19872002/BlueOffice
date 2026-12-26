import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { describe, it } from 'node:test';
import { childReady } from '../lib/child-ready.mjs';

const node = (code) => spawn(process.execPath, ['-e', code], { stdio: ['ignore', 'pipe', 'pipe'] });

describe('childReady', () => {
  it('fails at once, with the output, when the child ends', async () => {
    const start = Date.now();
    const child = node('console.error("dotnet build failed: NU1301"); process.exit(1)');
    await assert.rejects(
      childReady(child, () => Promise.reject(new TypeError('fetch failed')), 'stack', 60_000),
      /stack stopped \(exit code 1\):\n[^]*NU1301/,
    );
    assert.ok(Date.now() - start < 20_000);
  });

  it('resolves when the child answers', async () => {
    const child = node('setInterval(() => {}, 1000)');
    let asked = 0;
    try {
      await childReady(child, async () => ++asked > 1, 'stack', 20_000);
    } finally {
      child.kill();
    }
    assert.equal(asked, 2);
  });

  it('still times out for a child that never answers', async () => {
    const child = node('setInterval(() => {}, 1000)');
    try {
      await assert.rejects(
        childReady(child, async () => false, 'stack', 600),
        /timed out waiting for stack/,
      );
    } finally {
      child.kill();
    }
  });
});
