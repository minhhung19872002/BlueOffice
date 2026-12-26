// Desktop E2E: closing a window with unsaved changes asks first. Drives the real Tauri app
// like desktop.test.mjs (same webdriver build and driver, see there); own test folder for
// documents, recovery copies and the WebView profile.
//
//   MSEDGEDRIVER=<msedgedriver.exe> BLUEDOC_EXE=<webdriver build> node --test tests/e2e-desktop/closing.test.mjs
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { afterEach, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { inflateRawSync } from 'node:zlib';

const root = fileURLToPath(new URL('../..', import.meta.url));
const windows = process.platform === 'win32';
const exe =
  process.env.BLUEDOC_EXE ?? join(root, 'target/release', windows ? 'bluedoc.exe' : 'bluedoc');
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';
const port = Number(process.env.TAURI_DRIVER_PORT ?? 4444) + 80;
const base = `http://127.0.0.1:${port}`;
const skip = !existsSync(exe)
  ? `missing ${exe} (build the desktop app first)`
  : !windows && 'closes the window through the Windows message';

let driver;
let session;
let dir;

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
const exec = (script) => wd('POST', s('/execute/sync'), { script, args: [] });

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
  throw new Error(`timed out waiting for ${what}: ${last}`);
}

async function find(css) {
  return (await wd('POST', s('/element'), { using: 'css selector', value: css }))[ELEMENT];
}
const click = async (css) =>
  wd('POST', s(`/element/${await waitFor(() => find(css), css)}/click`), {});
const type = async (element, text) => wd('POST', s(`/element/${element}/value`), { text });
const asks = () =>
  exec('return document.querySelector("[data-testid=unsaved-dialog]")?.textContent ?? "";');

function powershell(script) {
  const r = spawnSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], {
    encoding: 'utf8',
  });
  return r.stdout.trim();
}

/** The process this test started: the one that has the test's own file on its command line. */
function appPid() {
  const own = basename(dir);
  const out = powershell(
    `(Get-CimInstance Win32_Process -Filter "Name='${basename(exe)}'" | ` +
      `Where-Object { $_.CommandLine -like '*${own}*' } | Select-Object -First 1).ProcessId`,
  );
  return Number(out) || null;
}
const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};
/** WM_CLOSE to the main window: what Alt+F4 and the task bar send. */
const closeFromOutside = (pid) =>
  assert.equal(powershell(`(Get-Process -Id ${pid}).CloseMainWindow()`), 'True');

/** Opens a copy of a corpus file in the app; returns its path and the app's process id. */
async function open(corpus) {
  dir = mkdtempSync(join(tmpdir(), 'bo-closing-'));
  const file = join(dir, basename(corpus));
  copyFileSync(join(root, 'tests/corpus', corpus), file);
  mkdirSync(join(dir, 'cache'));
  const args = ['--port', String(port), '--native-port', String(port + 1)];
  if (process.env.MSEDGEDRIVER) args.push('--native-driver', process.env.MSEDGEDRIVER);
  driver = spawn('tauri-driver', args, {
    stdio: 'ignore',
    env: { ...process.env, BLUEOFFICE_E2E_CACHE_DIR: join(dir, 'cache') },
  });
  await waitFor(async () => (await fetch(`${base}/status`)).ok, 'tauri-driver');
  const created = await wd('POST', '/session', {
    capabilities: {
      alwaysMatch: { browserName: 'wry', 'tauri:options': { application: exe, args: [file] } },
    },
  });
  session = created.sessionId;
  const isolated = await waitFor(
    () => exec('return window.__TAURI_INTERNALS__?.invoke?.("automation_cache_isolated") ?? false'),
    'webdriver build with separate test cache',
  );
  assert.equal(isolated, true);
  await waitFor(async () => (await wd('GET', s('/title'))).includes(basename(file)), 'the title');
  const pid = await waitFor(() => appPid(), 'the process of the app');
  return { file, pid };
}

/** One member of a zip, enough for the parts of a document. */
function part(file, name) {
  const buf = readFileSync(file);
  let at = buf.readUInt32LE(buf.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1')) + 16);
  while (buf.readUInt32LE(at) === 0x02014b50) {
    const [n, x, c] = [28, 30, 32].map((o) => buf.readUInt16LE(at + o));
    if (buf.subarray(at + 46, at + 46 + n).toString() === name) {
      const local = buf.readUInt32LE(at + 42);
      const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
      const data = buf.subarray(start, start + buf.readUInt32LE(at + 20));
      return (buf.readUInt16LE(at + 10) === 8 ? inflateRawSync(data) : data).toString('utf8');
    }
    at += 46 + n + x + c;
  }
  return '';
}

describe('closing a desktop window', { skip }, () => {
  afterEach(async () => {
    if (session) await wd('DELETE', s('')).catch(() => {});
    session = null;
    if (driver?.pid && driver.exitCode === null)
      spawnSync('taskkill', ['/pid', String(driver.pid), '/T', '/F'], { stdio: 'ignore' });
    if (dir) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  });

  const DOC = 'doc/review-01-insert-delete.docx';

  async function typeInDocument(text) {
    await type(await waitFor(() => find('textarea'), 'the text input'), text);
    await waitFor(
      () => exec('return document.querySelector("[data-app=doc]")?.textContent.length > 0;'),
      'the editor',
    );
    // The text reaches the document a moment after the key.
    await new Promise((r) => setTimeout(r, 1500));
  }

  it('closes an unchanged document at once', async () => {
    const { pid, file } = await open(DOC);
    const before = readFileSync(file);
    closeFromOutside(pid);
    await waitFor(() => !alive(pid), 'the window to close', 15_000);
    assert.ok(readFileSync(file).equals(before));
  });

  it('asks for a changed document; Esc keeps the window, Save writes the file', async () => {
    const { pid, file } = await open(DOC);
    await typeInDocument('Chưa lưu ');
    closeFromOutside(pid);
    assert.match(await waitFor(asks, 'the question'), /review-01-insert-delete\.docx/);
    await wd('POST', s('/actions'), {
      actions: [
        {
          type: 'key',
          id: 'keys',
          actions: [
            { type: 'keyDown', value: '\uE00C' },
            { type: 'keyUp', value: '\uE00C' },
          ],
        },
      ],
    });
    await waitFor(async () => (await asks()) === '', 'the question to go');
    assert.ok(alive(pid), 'Esc keeps the window');

    // The button of the title bar asks as well.
    await click('[data-testid="window-buttons"] button:last-child');
    await waitFor(asks, 'the question again');
    await click('[data-testid="unsaved-save"]').catch(() => {});
    await waitFor(() => !alive(pid), 'the window to close', 20_000);
    assert.ok(part(file, 'word/document.xml').includes('Chưa lưu'));
  });

  it('Don’t save closes and leaves the file as it was', async () => {
    const { pid, file } = await open(DOC);
    const before = readFileSync(file);
    await typeInDocument('Bỏ đi ');
    closeFromOutside(pid);
    await waitFor(asks, 'the question');
    await click('[data-testid="unsaved-discard"]').catch(() => {});
    await waitFor(() => !alive(pid), 'the window to close', 20_000);
    assert.ok(readFileSync(file).equals(before));
  });

  it('closes even when the shell refuses the page’s own close', async () => {
    const { pid, file } = await open(DOC);
    const before = readFileSync(file);
    await typeInDocument('Bỏ đi ');
    // The answer of the shell to `destroy` when the window lacks the permission for it.
    await exec(`const send = window.fetch;
      window.fetch = (url, init) =>
        decodeURIComponent(String(url)).includes('plugin:window|destroy')
          ? Promise.resolve(
              new Response('window.destroy not allowed', {
                headers: { 'content-type': 'text/plain', 'Tauri-Response': 'error' },
              }),
            )
          : send.call(window, url, init);`);
    closeFromOutside(pid);
    await waitFor(asks, 'the question');
    await click('[data-testid="unsaved-discard"]').catch(() => {});
    await waitFor(() => !alive(pid), 'the window to close', 20_000);
    assert.ok(readFileSync(file).equals(before));
  });

  it('saves the cell that is still being typed in BlueSheet', async () => {
    const { pid, file } = await open('sheet/cf-1.xlsx');
    const cell = await waitFor(
      async () =>
        (
          await exec(
            'return [...document.querySelectorAll("textarea")].find((i) => /Ô đang nhập|Cell editor/.test(i.getAttribute("aria-label") ?? "")) ?? null;',
          )
        )?.[ELEMENT],
      'the cell editor',
    );
    await type(cell, 'chưa bấm Enter');
    closeFromOutside(pid);
    await waitFor(asks, 'the question');
    await click('[data-testid="unsaved-save"]').catch(() => {});
    await waitFor(() => !alive(pid), 'the window to close', 20_000);
    const text = part(file, 'xl/sharedStrings.xml') + part(file, 'xl/worksheets/sheet1.xml');
    assert.ok(text.includes('chưa bấm Enter'));
  });
});
