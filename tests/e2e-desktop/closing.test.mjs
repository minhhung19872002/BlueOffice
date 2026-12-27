// Desktop E2E: closing a window with unsaved changes asks first. Drives the real Tauri app
// like desktop.test.mjs (same webdriver build and driver, see there); own test folder for
// documents, recovery copies and the WebView profile.
//
//   MSEDGEDRIVER=<msedgedriver.exe> BLUEDOC_EXE=<webdriver build> node --test tests/e2e-desktop/closing.test.mjs
import { spawn, spawnSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
} from 'node:fs';
import { connect, createServer } from 'node:net';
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
const skip = !existsSync(exe)
  ? `missing ${exe} (build the desktop app first)`
  : !windows && 'closes the window through the Windows message';

let driver;
let ports = [];
let base;
let session;
let dir;
let app;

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

const WM_QUERYENDSESSION = 0x11;
const WM_ENDSESSION = 0x16;
/** What Windows sends at a sign-out, to the window of this test only: the session goes on. */
const sessionMessage = (pid, message) =>
  Number(
    powershell(`$t = Add-Type -PassThru -Name W -Namespace T -MemberDefinition '
        [DllImport("user32.dll")] public static extern System.IntPtr SendMessageTimeout(
          System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l, uint f, uint ms, out System.IntPtr r);'
      $h = (Get-Process -Id ${pid}).MainWindowHandle
      $r = [System.IntPtr]::new(-1)
      if ($h -ne 0) { [void]$t::SendMessageTimeout($h, ${message}, 0, 0, 0, 10000, [ref]$r) }
      $r.ToInt64()`),
  );

/** Ports nobody listens on; all are held until the last is known, so they differ. */
async function freePorts(count) {
  const servers = [];
  for (let i = 0; i < count; i++) {
    const server = createServer();
    await new Promise((ok, no) => server.once('error', no).listen(0, '127.0.0.1', ok));
    servers.push(server);
  }
  const found = servers.map((server) => server.address().port);
  await Promise.all(servers.map((server) => new Promise((done) => server.close(done))));
  return found;
}
const listens = (port) =>
  new Promise((done) => {
    const socket = connect(port, '127.0.0.1');
    const end = (answer) => {
      socket.destroy();
      done(answer);
    };
    socket.once('connect', () => end(true)).once('error', () => end(false));
  });

/** Starts tauri-driver on ports of its own; its output is in the error when it does not answer. */
async function startDriver() {
  ports = await freePorts(2);
  base = `http://127.0.0.1:${ports[0]}`;
  const args = ['--port', String(ports[0]), '--native-port', String(ports[1])];
  if (process.env.MSEDGEDRIVER) args.push('--native-driver', process.env.MSEDGEDRIVER);
  const child = spawn('tauri-driver', args, {
    stdio: ['ignore', 'pipe', 'pipe'],
    env: {
      ...process.env,
      BLUEOFFICE_E2E_CACHE_DIR: join(dir, 'cache'),
      // The list of the installed fonts is kept in the user's folder.
      BLUEOFFICE_SYSTEM_FONTS: '0',
    },
  });
  driver = child;
  let log = '';
  let ended = false;
  const keep = (text) => {
    log = (log + text).slice(-8000);
  };
  child.stdout.on('data', keep);
  child.stderr.on('data', keep);
  child.on('error', (e) => {
    ended = true;
    keep(`${e}\n`);
  });
  child.on('exit', (code, signal) => {
    ended = true;
    keep(`tauri-driver exited with ${code ?? signal}\n`);
  });
  try {
    await waitFor(
      async () =>
        ended || (await fetch(`${base}/status`, { signal: AbortSignal.timeout(5000) })).ok,
      'tauri-driver',
    );
    if (ended) throw new Error('tauri-driver ended before it answered');
  } catch (e) {
    throw new Error(`${e.message}\n--- tauri-driver ${args.join(' ')} ---\n${log}`, { cause: e });
  }
}

/** Ends the driver, the WebView driver and the app, and waits until all three are gone. */
async function stopDriver() {
  const child = driver;
  const own = app;
  driver = null;
  app = null;
  if (child?.pid && child.exitCode === null && child.signalCode === null)
    spawnSync('taskkill', ['/pid', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
  if (own && alive(own))
    spawnSync('taskkill', ['/pid', String(own), '/T', '/F'], { stdio: 'ignore' });
  if (child?.pid)
    await waitFor(() => child.exitCode !== null || child.signalCode !== null, 'the driver to end');
  for (const port of ports)
    await waitFor(async () => !(await listens(port)), `port ${port} to be free`);
  ports = [];
  if (own) await waitFor(() => !alive(own), 'the app to end');
}

/** Opens a copy of a corpus file in the app; returns its path and the app's process id. */
async function open(corpus) {
  dir = mkdtempSync(join(tmpdir(), 'bo-closing-'));
  const file = join(dir, basename(corpus));
  copyFileSync(join(root, 'tests/corpus', corpus), file);
  mkdirSync(join(dir, 'cache'));
  await startDriver();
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
  app = pid;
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
    try {
      await stopDriver();
    } finally {
      if (dir) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      dir = null;
    }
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

  it('asks the other windows before the app restarts into an update', async () => {
    const { pid, file } = await open(DOC);
    const before = readFileSync(file);
    const first = await wd('GET', s('/window'));
    const query = `app=doc&path=${encodeURIComponent(file)}`;
    await exec(
      `window.__TAURI_INTERNALS__.invoke("open_window", { query: ${JSON.stringify(query)} })`,
    );
    const other = await waitFor(
      async () => (await wd('GET', s('/window/handles'))).find((w) => w !== first),
      'the second window',
    );
    const show = (handle) => wd('POST', s('/window'), { handle });
    const restart = async () => {
      await show(first);
      await exec(`window.mayRestart = undefined;
        void window.__TAURI_INTERNALS__.invoke("automation_all_may_leave")
          .then((r) => { window.mayRestart = r; });`);
      await show(other);
      await waitFor(asks, 'the question in the other window');
    };
    const answer = async () => {
      await show(first);
      await waitFor(
        async () => (await exec('return window.mayRestart ?? null;')) !== null,
        'the answer',
      );
      return exec('return [window.mayRestart, document.body.inert];');
    };
    await show(other);
    await waitFor(async () => (await wd('GET', s('/title'))).includes(basename(file)), 'the title');
    await typeInDocument('Chưa lưu ');

    await restart();
    await click('[data-testid="unsaved-cancel"]');
    assert.deepEqual(await answer(), [false, false]);
    assert.ok(alive(pid));
    await restart();
    await click('[data-testid="unsaved-discard"]');
    assert.deepEqual(await answer(), [true, true]);
    assert.ok(readFileSync(file).equals(before));
  });

  it('holds a sign-out back for unsaved changes only, keeps a copy and asks', async () => {
    const { pid, file } = await open(DOC);
    const cache = join(dir, 'cache');
    assert.equal(sessionMessage(pid, WM_QUERYENDSESSION), 1);
    // Cache files are named after their key in hex.
    const copies = () =>
      readdirSync(cache).filter((f) =>
        Buffer.from(basename(f, '.bin'), 'hex').toString().endsWith('.docx'),
      );
    assert.deepEqual(copies(), []);
    await typeInDocument('Chưa lưu ');
    assert.equal(sessionMessage(pid, WM_QUERYENDSESSION), 0);
    await waitFor(asks, 'the question');
    const [copy] = copies();
    assert.ok(part(join(cache, copy), 'word/document.xml').includes('Chưa lưu'));
    // The user goes back to the window.
    sessionMessage(pid, WM_ENDSESSION);
    await click('[data-testid="unsaved-cancel"]');
    await waitFor(async () => (await asks()) === '', 'the question to go');
    assert.ok(alive(pid));
    assert.equal(sessionMessage(pid, WM_QUERYENDSESSION), 0);
    await waitFor(asks, 'the question again');
    await click('[data-testid="unsaved-save"]').catch(() => {});
    await waitFor(() => !alive(pid), 'the window to close', 20_000);
    assert.ok(part(file, 'word/document.xml').includes('Chưa lưu'));
  });

  it('File › Close ends the window beside others, and leaves the last one on the Start screen', async () => {
    const { pid, file } = await open(DOC);
    const before = readFileSync(file);
    const first = await wd('GET', s('/window'));
    const query = `app=doc&path=${encodeURIComponent(file)}`;
    await exec(
      `window.__TAURI_INTERNALS__.invoke("open_window", { query: ${JSON.stringify(query)} })`,
    );
    const handles = () => wd('GET', s('/window/handles'));
    const other = await waitFor(
      async () => (await handles()).find((w) => w !== first),
      'the second window',
    );
    const close = async () => {
      await waitFor(
        async () => (await wd('GET', s('/title'))).includes(basename(file)),
        'the title',
      );
      await typeInDocument('Chưa lưu ');
      await click('[data-testid="file-tab"]');
      await click('[data-testid="backstage"] [data-command="file.close"]');
      await waitFor(asks, 'the question');
    };
    await wd('POST', s('/window'), { handle: other });
    await close();
    await click('[data-testid="unsaved-discard"]');
    await waitFor(async () => (await handles()).length === 1, 'the second window to go');
    await wd('POST', s('/window'), { handle: first });
    await close();
    await click('[data-testid="unsaved-discard"]');
    await waitFor(
      () => exec('return !!document.querySelector(\'[data-testid="start-screen"]\');'),
      'the Start screen',
    );
    assert.ok(alive(pid));
    assert.ok(readFileSync(file).equals(before));
    // Nothing is left to ask about.
    closeFromOutside(pid);
    await waitFor(() => !alive(pid), 'the window to close', 20_000);
  });
});
