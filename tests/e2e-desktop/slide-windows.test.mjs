// View › Window of BlueSlide in the real desktop windows: New Window, Arrange All, Cascade and
// Switch Windows, by the boxes Windows reports.
//
//   BLUESLIDE_EXE=<BlueSlide built with the webdriver feature> MSEDGEDRIVER=<msedgedriver.exe>
//   node --test tests/e2e-desktop/slide-windows.test.mjs
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const cache = mkdtempSync(join(tmpdir(), 'blueoffice-desktop-e2e-cache-'));
process.env.BLUEOFFICE_E2E_CACHE_DIR = cache;
const exe = process.env.BLUESLIDE_EXE ?? join(root, 'target/release/blueslide.exe');
const sample = join(root, 'tests/corpus/slide/slide-text-bullets.pptx');
const port = Number(process.env.TAURI_DRIVER_PORT ?? 4454);
const base = `http://127.0.0.1:${port}`;
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';
const skip = existsSync(exe) ? false : `missing ${exe} (build BlueSlide with webdriver first)`;

let driver;
let session;

async function wd(method, path, body) {
  const res = await fetch(`${base}${path}`, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = await res.json();
  if (!res.ok) throw new Error(`${method} ${path}: ${JSON.stringify(json.value)}`);
  return json.value;
}
const s = (path) => `/session/${session}${path}`;
const exec = (script, args = []) => wd('POST', s('/execute/sync'), { script, args });

async function waitFor(fn, what, timeout = 30_000) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try {
      last = await fn();
      if (last) return last;
    } catch (e) {
      last = e;
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`timed out waiting for ${what}: ${JSON.stringify(last)}${last}`);
}

const click = (css) =>
  waitFor(async () => {
    const el = await wd('POST', s('/element'), { using: 'css selector', value: css });
    await wd('POST', s(`/element/${el[ELEMENT]}/click`), {});
    return true;
  }, css);
/** A command of the Window group, which is one button in a narrow window. */
const inWindowGroup = async (css) => {
  await click('[role="tab"][data-tab="view"]');
  const there = await waitFor(
    () =>
      exec(
        `if (document.querySelector(arguments[0])) return 'yes';
         return document.querySelector('[data-group="window"]') && 'no';`,
        [css],
      ),
    'the Window group',
  );
  if (there === 'no') await click('[data-group="window"] button');
  await click(css);
};
const to = (handle) => wd('POST', s('/window'), { handle });
/** The boxes of the windows as Windows places them, logical pixels. */
async function boxes(handles) {
  const out = [];
  for (const h of handles) {
    await to(h);
    out.push(
      await exec(
        `const i = window.__TAURI_INTERNALS__, label = i.metadata.currentWindow.label;
         return Promise.all(['outer_position', 'inner_size', 'scale_factor'].map((c) =>
           i.invoke('plugin:window|' + c, { label }))).then(([p, z, k]) =>
           ({ x: p.x / k, y: p.y / k, w: z.width / k, h: z.height / k,
              // The page counts in pixels that grow with the text size of Windows.
              area: [screen.availWidth, screen.availHeight].map((v) =>
                (v * devicePixelRatio) / k) }));`,
      ),
    );
  }
  return out;
}
const near = (a, b, by) => Math.abs(a - b) <= by;
/** What the windows look like, for a person (`SHOTS=<folder>`). */
async function shot(name) {
  if (process.env.SHOTS)
    writeFileSync(
      join(process.env.SHOTS, `${name}.png`),
      Buffer.from(await wd('GET', s('/screenshot')), 'base64'),
    );
}

describe('BlueSlide: windows of the desktop app', { skip }, () => {
  let handles;
  before(async () => {
    const args = ['--port', String(port), '--native-port', String(port + 1)];
    if (process.env.MSEDGEDRIVER) args.push('--native-driver', process.env.MSEDGEDRIVER);
    driver = spawn('tauri-driver', args, { stdio: 'ignore' });
    await waitFor(async () => (await fetch(`${base}/status`)).ok, 'tauri-driver');
    const created = await wd('POST', '/session', {
      capabilities: {
        alwaysMatch: {
          browserName: 'wry',
          'tauri:options': { application: exe, args: [sample] },
        },
      },
    });
    session = created.sessionId;
    await waitFor(
      async () => (await wd('GET', s('/title'))).includes('slide-text-bullets'),
      'the deck',
    );
  });

  after(async () => {
    for (const h of (handles ?? []).slice(1)) {
      await to(h)
        .then(() => wd('DELETE', s('/window')))
        .catch(() => {});
    }
    if (handles) await to(handles[0]).catch(() => {});
    if (session) await wd('DELETE', s('')).catch(() => {});
    if (driver?.pid && driver.exitCode === null)
      spawnSync('taskkill', ['/pid', String(driver.pid), '/T', '/F'], { stdio: 'ignore' });
    rmSync(cache, { recursive: true, force: true, maxRetries: 5 });
  });

  it('New Window opens a second one', async () => {
    const first = await wd('GET', s('/window'));
    await click('[role="tab"][data-tab="view"]');
    await click('[data-command="window.new"]');
    const all = await waitFor(async () => {
      const h = await wd('GET', s('/window/handles'));
      return h.length > 1 ? h : null;
    }, 'second window');
    handles = [first, ...all.filter((h) => h !== first)];
    assert.equal(handles.length, 2);
  });

  it('Arrange All puts them side by side over the screen', async () => {
    await to(handles[0]);
    await click('[data-command="window.arrangeAll"]');
    const [a, b] = await waitFor(async () => {
      const v = await boxes(handles);
      return near(v[0].w, v[1].w, 4) && !near(v[0].x, v[1].x, 50) ? v : null;
    }, 'two tiles');
    const [left, right] = a.x < b.x ? [a, b] : [b, a];
    assert.ok(near(left.x + left.w, right.x, 24), JSON.stringify([left, right]));
    assert.ok(near(left.y, right.y, 2));
    assert.ok(near(left.w + right.w, left.area[0], 48), JSON.stringify([left, right]));
    await to(handles[0]);
    await shot('arrange');
  });

  it('Cascade puts them one over the other, this one on top', async () => {
    await to(handles[0]);
    await inWindowGroup('[data-command="window.cascade"]');
    const [front, back] = await waitFor(async () => {
      const v = await boxes(handles);
      return near(v[0].w, v[1].w, 4) && near(v[0].x - v[1].x, 32, 3) ? v : null;
    }, 'a cascade');
    assert.ok(near(front.y - back.y, 32, 3), JSON.stringify([front, back]));
    assert.ok(front.w < front.area[0]);
    await to(handles[0]);
    await waitFor(() => exec('return document.hasFocus();'), 'the focus of the calling window');
    await shot('cascade');
  });

  it('Switch Windows brings the other one to the front', async () => {
    // A new window starts without a presentation, and is no choice until it has one.
    await to(handles[1]);
    await waitFor(
      () =>
        exec(
          `const b = [...document.querySelectorAll('button')].find((e) =>
             /Blank presentation|Bản trình chiếu trống/.test(e.textContent));
           b?.click();
           return !!b;`,
        ),
      'the blank presentation of the Start screen',
    );
    await waitFor(() => exec('return !!document.querySelector("[data-tab=view]");'), 'the editor');
    await to(handles[0]);
    await inWindowGroup('[data-testid="window.switch-menu"]');
    const names = await waitFor(async () => {
      const n = await exec(
        'return [...document.querySelectorAll("[role=menuitemradio]")].map((e) => e.textContent);',
      );
      return n.length > 1 ? n : null;
    }, 'both windows in the list');
    await shot('switch');
    assert.equal(names.length, 2);
    await click('[role="menuitemradio"][aria-checked="false"]');
    await to(handles[1]);
    await waitFor(() => exec('return document.hasFocus();'), 'the focus of the other window');
  });
});
