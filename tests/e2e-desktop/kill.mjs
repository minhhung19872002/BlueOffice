// Ends the desktop app from outside at random moments while it types, saves, pastes and keeps
// recovery copies, and looks at what is left: the document must be a whole one, with everything
// that was saved, and the next start must offer the copy with what came after.
//
//   MSEDGEDRIVER=<msedgedriver.exe> BLUEDOC_EXE=<webdriver build> \
//     node tests/e2e-desktop/kill.mjs --app doc|sheet|slide [--rounds 20] [--phase typing|…|trouble] [--seed 1]
//
// Only the process this script started is ended, by its id. Profile, recovery copies and
// documents are in a folder of its own. One JSON line a round, a table at the end; exit code 1
// when something was damaged or lost.
import { spawn, spawnSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { crc32, inflateRawSync } from 'node:zlib';

const { values: opt } = parseArgs({
  options: {
    app: { type: 'string', default: 'doc' },
    rounds: { type: 'string', default: '20' },
    phase: { type: 'string' },
    seed: { type: 'string', default: '1' },
    file: { type: 'string' },
    busy: { type: 'boolean', default: false },
    // Killed this long (ms) after the first input instead of at random: for large files.
    at: { type: 'string' },
    // Time (ms) between two inputs of six characters; 600 is a fast typist.
    pace: { type: 'string', default: '20' },
    // The timers of the product instead of those of the phase.
    real: { type: 'boolean', default: false },
  },
});
const root = fileURLToPath(new URL('../..', import.meta.url));
const exe = process.env.BLUEDOC_EXE;
if (!exe || !existsSync(exe)) throw new Error('BLUEDOC_EXE: the WebDriver build is needed');
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';
const APPS = {
  doc: { corpus: 'doc/phase1-sample.docx', ext: '.docx', text: /^word\/document\.xml$/ },
  sheet: { corpus: 'sheet/cf-1.xlsx', ext: '.xlsx', text: /^xl\/(sharedStrings|worksheets\/)/ },
  slide: {
    corpus: 'slide/slide-text-bullets.pptx',
    ext: '.pptx',
    text: /^ppt\/(slides|notesSlides)\/[a-zA-Z]+\d+\.xml$/,
  },
};
const app = APPS[opt.app];
/** Time between two recovery copies while the phase runs (the product's is 15 s or 10 min). */
const PHASES = { typing: 2000, saving: 2000, pasting: 1000, autosave: 250 };

let seed = Number(opt.seed);
const random = () => {
  seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
  return seed / 2_147_483_648;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let base;
let session;
let driver;
let pid;
let dir;

async function wd(method, path, body) {
  const res = await fetch(`${base}${path}`, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(60_000),
  });
  const json = await res.json();
  if (!res.ok) throw new Error(`${method} ${path}: ${JSON.stringify(json.value).slice(0, 300)}`);
  return json.value;
}
const s = (path) => `/session/${session}${path}`;
const exec = (script, ...args) => wd('POST', s('/execute/sync'), { script, args });

async function waitFor(fn, what, timeout = 40_000) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try {
      last = await fn();
      if (last) return last;
    } catch (e) {
      last = e;
    }
    await sleep(100);
  }
  throw new Error(`timed out waiting for ${what}: ${last}`);
}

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
const alive = (id) => {
  try {
    process.kill(id, 0);
    return true;
  } catch {
    return false;
  }
};

/** The process with this script's own folder on its command line. */
function appPid() {
  const r = spawnSync(
    'powershell',
    [
      '-NoProfile',
      '-NonInteractive',
      '-Command',
      `(Get-CimInstance Win32_Process -Filter "Name='${basename(exe)}'" | ` +
        `Where-Object { $_.CommandLine -like '*${basename(dir)}*' } | Select-Object -First 1).ProcessId`,
    ],
    { encoding: 'utf8' },
  );
  return Number(r.stdout.trim()) || null;
}

/** The most memory the app has used so far, in MB. */
const peak = () =>
  Number(
    spawnSync(
      'powershell',
      ['-NoProfile', '-Command', `[int]((Get-Process -Id ${pid}).PeakWorkingSet64 / 1MB)`],
      { encoding: 'utf8' },
    ).stdout.trim(),
  );

async function start(file) {
  const [port, native] = await freePorts(2);
  base = `http://127.0.0.1:${port}`;
  const args = ['--port', String(port), '--native-port', String(native)];
  if (process.env.MSEDGEDRIVER) args.push('--native-driver', process.env.MSEDGEDRIVER);
  const temp = join(dir, 'temp');
  mkdirSync(temp, { recursive: true });
  driver = spawn('tauri-driver', args, {
    stdio: 'ignore',
    env: {
      ...process.env,
      BLUEOFFICE_E2E_CACHE_DIR: join(dir, 'cache'),
      BLUEOFFICE_E2E_SAVE_DIR: join(dir, 'out'),
      BLUEOFFICE_SYSTEM_FONTS: '0',
      LOCALAPPDATA: join(dir, 'local'),
      APPDATA: join(dir, 'roaming'),
      // The driver leaves a profile of the web view there at every start.
      TEMP: temp,
      TMP: temp,
    },
  });
  await waitFor(async () => (await fetch(`${base}/status`)).ok, 'tauri-driver');
  const created = await wd('POST', '/session', {
    capabilities: {
      alwaysMatch: { browserName: 'wry', 'tauri:options': { application: exe, args: [file] } },
    },
  });
  session = created.sessionId;
  await waitFor(
    () => exec('return window.__TAURI_INTERNALS__?.invoke?.("automation_cache_isolated") ?? false'),
    'the test build with its own cache',
  );
  pid = await waitFor(() => appPid(), 'the process of the app');
  await waitFor(async () => (await wd('GET', s('/title'))).includes(basename(file)), 'the title');
  await waitFor(input, 'the editor');
}

async function stop() {
  const own = pid;
  pid = null;
  if (own && alive(own)) process.kill(own);
  if (own) await waitFor(() => !alive(own), 'the app to end');
  if (driver?.pid)
    spawnSync('taskkill', ['/pid', String(driver.pid), '/T', '/F'], { stdio: 'ignore' });
  driver = null;
  session = null;
}

/** What the keys go to. */
async function input() {
  const script = {
    doc: 'return document.querySelector("[data-app=doc] textarea");',
    sheet: `return document.querySelector('[data-app="sheet"][aria-busy="false"]') &&
      [...document.querySelectorAll("textarea")].find((i) =>
        /Ô đang nhập|Cell editor/.test(i.getAttribute("aria-label") ?? ""));`,
    slide: 'return document.querySelector("[data-testid=notes-editor]");',
  }[opt.app];
  return (await exec(script))?.[ELEMENT];
}
const keys = async (text) => wd('POST', s(`/element/${await input()}/value`), { text });

async function put(token) {
  await keys(opt.app === 'sheet' ? `${token}\uE007` : `${token} `);
  // Notes become part of the slide when they are left.
  if (opt.app === 'slide') await exec('document.activeElement?.blur();');
}

/**
 * The shell's answer about the clipboard comes from this script: the clipboard of the computer is
 * never read. Checked with a command the shell does not have before anything is pasted.
 */
async function ownClipboard() {
  await exec(`const send = window.fetch;
    window.fetch = (url, init) => {
      const command = decodeURIComponent(String(url)).split('/').pop().split('?')[0];
      if (command === 'clipboard_write') {
        const { body } = init;
        const text = typeof body === 'string' ? body : new TextDecoder().decode(body);
        window.killWritten = JSON.parse(text).content;
        return Promise.resolve(new Response('null', {
          headers: { 'content-type': 'application/json', 'Tauri-Response': 'ok' },
        }));
      }
      return command === 'clipboard_read' || command === 'kill_probe'
        ? Promise.resolve(new Response(JSON.stringify(window.killClip ?? { own: [] }), {
            headers: { 'content-type': 'application/json', 'Tauri-Response': 'ok' },
          }))
        : send.call(window, url, init);
    };
    // The web view's own clipboard is that of the computer as well.
    const none = () => Promise.reject(new Error('not in this test'));
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: {
      readText: () => Promise.resolve(window.killClip?.text ?? ''),
      read: none, write: none, writeText: none,
    } });`);
  const probe = 'return window.__TAURI_INTERNALS__.invoke("kill_probe").then((r) => "own" in r);';
  const web = 'return navigator.clipboard.readText().then((t) => t === "");';
  if ((await exec(probe)) !== true || (await exec(web)) !== true)
    throw new Error('the clipboard would be the real one');
}
async function paste(token) {
  await exec(
    `const [token, sheet] = arguments;
    const rows = Array.from({ length: sheet ? 300 : 60 }, (_, i) => token + ' row ' + i);
    window.killClip = {
      own: [],
      text: rows.join('\\n'),
      html: sheet
        ? '<table>' + rows.map((r) => '<tr><td>' + r + '</td><td>7</td></tr>').join('') + '</table>'
        : rows.map((r) => '<p><b>' + r + '</b></p>').join(''),
    };`,
    token,
    opt.app === 'sheet',
  );
  const pressed = await exec(`const b = document.querySelector('[data-command="edit.paste"]');
    (b?.matches('button') ? b : b?.querySelector('button'))?.click();
    return !!b;`);
  if (!pressed) throw new Error('no Paste button');
  // The active cell is the first of the pasted ones.
  if (opt.app === 'sheet')
    await waitFor(
      () =>
        exec(
          `return [...document.querySelectorAll('textarea, input')]
            .some((i) => i.value === arguments[0] + ' row 0');`,
          token,
        ),
      'what was pasted to be in the sheet',
    );
}

/** The members of a zip, each checked; throws when the file is not whole. */
function unzip(file) {
  const buf = readFileSync(file);
  const end = buf.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1'));
  if (end < 0) throw new Error(`no end of the package in ${buf.length} bytes`);
  let at = buf.readUInt32LE(end + 16);
  const out = new Map();
  for (let i = buf.readUInt16LE(end + 10); i > 0; i--) {
    if (buf.readUInt32LE(at) !== 0x02014b50) throw new Error('a damaged list of parts');
    const [n, x, c] = [28, 30, 32].map((o) => buf.readUInt16LE(at + o));
    const name = buf.subarray(at + 46, at + 46 + n).toString();
    const local = buf.readUInt32LE(at + 42);
    const from = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    const raw = buf.subarray(from, from + buf.readUInt32LE(at + 20));
    const data = buf.readUInt16LE(at + 10) === 8 ? inflateRawSync(raw) : raw;
    if (crc32(data) !== buf.readUInt32LE(at + 16)) throw new Error(`${name} is damaged`);
    out.set(name, data);
    at += 46 + n + x + c;
  }
  if (!out.has('[Content_Types].xml')) throw new Error('no content types');
  return out;
}
/** The number of the last token in a document (0: none). */
function last(file) {
  const parts = [...unzip(file)].filter(([n]) => app.text.test(n));
  const text = parts.map(([, b]) => b.toString('utf8').replace(/<[^>]*>/g, '')).join('\n');
  return Math.max(0, ...[...text.matchAll(/K(\d{4})/g)].map((m) => Number(m[1])));
}

/** The recovery copies (their files are named after the key in hex). */
function copies() {
  const cache = join(dir, 'cache');
  return readdirSync(cache)
    .filter((f) => f.endsWith('.bin'))
    .filter((f) => Buffer.from(basename(f, '.bin'), 'hex').toString().endsWith(app.ext))
    .map((f) => join(cache, f));
}

async function round(phase, n) {
  dir = mkdtempSync(join(tmpdir(), 'bo-kill-'));
  for (const d of ['cache', 'out', 'local', 'roaming']) mkdirSync(join(dir, d));
  const file = join(dir, `kill${app.ext}`);
  copyFileSync(opt.file ?? join(root, 'tests/corpus', app.corpus), file);
  const r = { app: opt.app, phase, round: n };
  try {
    await start(file);
    if (!opt.real)
      await exec(
        `const every = arguments[0];
      const timer = window.setInterval.bind(window);
      window.setInterval = (f, ms, ...a) => timer(f, ms === 60000 ? every : ms, ...a);
      localStorage.setItem('bluedoc.autosave.pref', JSON.stringify({ on: true, minutes: 1 }));
      window.dispatchEvent(new Event('bluedoc-autosave-pref'));`,
        PHASES[phase],
      );
    if (phase === 'pasting') await ownClipboard();
    const own = pid;
    r.after = Math.round(1500 + random() * (phase === 'typing' ? 7000 : 4000));
    if (opt.at) r.after = Number(opt.at);
    const end = () => {
      r.killed = Date.now();
      process.kill(own);
    };
    let timer = opt.at ? null : setTimeout(end, r.after);
    const begun = [0];
    let sent = 0;
    let saved = 0;
    try {
      for (let i = 1; i < 2000; i++) {
        const token = `K${String(i).padStart(4, '0')}`;
        begun.push(Date.now());
        timer ??= setTimeout(end, r.after);
        if (phase === 'pasting') await paste(token);
        else await put(token);
        sent = i;
        r.first ??= Date.now();
        if (phase === 'saving') {
          await keys('\uE009s\uE000');
          await sleep(random() * 60);
          // What the file has once stays in it.
          saved = Math.max(saved, last(file));
        } else await sleep(phase === 'pasting' ? 150 : Number(opt.pace));
      }
    } catch (e) {
      if (alive(own) && !r.killed) {
        clearTimeout(timer);
        throw e;
      }
    }
    await waitFor(() => !alive(own), 'the app to be gone');
    await stop();
    Object.assign(r, { sent, saved });
    r.disk = last(file);
    r.left = readdirSync(dir).filter((f) => f.startsWith('~bo') || f.includes('(saved copy'));
    r.copy = Math.max(0, ...copies().map(last));
    // What a copy cut off while it was written has left.
    r.cut = readdirSync(join(dir, 'cache')).filter((f) => f.startsWith('~bo')).length;
    if (r.disk < saved) r.bad = `the file has ${r.disk}, saved was ${saved}`;
    // How long the oldest input was there that is not kept (s).
    const next = begun[Math.max(r.disk, r.copy) + 1];
    r.age = next ? Math.max(0, r.killed - next) / 1000 : 0;
    // With `--at` the table says how old the copy is.
    if (!opt.at && r.first && r.killed - r.first > 3 * PHASES[phase] && !r.copy && !r.disk)
      r.bad = 'nothing was kept though a copy was due';
    if (phase !== 'saving' && r.disk !== 0) r.bad = 'the file changed without a save';
    // The next start.
    await start(file);
    if (r.copy > 0) {
      await waitFor(
        () => exec('return !!document.querySelector("[data-testid=recovery]");'),
        'the offer of the copy',
      );
      await exec(`[...document.querySelectorAll('[data-testid=recovery] button')]
        .find((b) => /Khôi phục|Restore|Recover/.test(b.textContent)).click();`);
      if (opt.app === 'doc') {
        // Beside an open document the copy gets a window of its own.
        const windows = await waitFor(async () => {
          const all = await wd('GET', s('/window/handles'));
          return all.length > 1 && all;
        }, 'the window of the copy');
        const first = await wd('GET', s('/window'));
        await wd('POST', s('/window'), { handle: windows.find((w) => w !== first) });
        await waitFor(async () => (await wd('GET', s('/title'))).includes('kill'), 'its title');
      } else
        await waitFor(
          () => exec('return !document.querySelector("[data-testid=recovery]");'),
          'the copy to open',
        );
      await waitFor(input, 'the editor with the copy');
      await keys('\uE009s\uE000');
      // Not the name it has while it is written.
      const whole = () => readdirSync(join(dir, 'out')).find((f) => !f.startsWith('~bo'));
      const out = await waitFor(whole, 'the saved copy');
      r.recovered = await waitFor(() => last(join(dir, 'out', out)), 'its content');
      if (r.recovered !== r.copy) r.bad = `recovered ${r.recovered} of ${r.copy}`;
      if (last(file) !== r.disk) r.bad = 'the copy went over the file';
    }
    r.lost = sent - Math.max(r.disk, r.copy);
  } catch (e) {
    r.bad = String(e.message).slice(0, 400);
    if (process.env.KILL_SHOT && session)
      await wd('GET', s('/screenshot'))
        .then((b64) => writeFileSync(process.env.KILL_SHOT, Buffer.from(b64, 'base64')))
        .catch(() => {});
  } finally {
    await stop();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
  console.log(JSON.stringify(r));
  return r;
}

/** Tokens of a document that is still there. */
const tokens = (file) => (existsSync(file) ? last(file) : null);

/**
 * The file cannot be written: held by another program, its folder gone, or saved from another
 * window. The file stays as it is and the changes go where the user says (the test build
 * answers the file dialog with the folder `out`), or stay in the window.
 */
async function trouble(name) {
  dir = mkdtempSync(join(tmpdir(), 'bo-kill-'));
  for (const d of ['cache', 'out', 'local', 'roaming', 'docs']) mkdirSync(join(dir, d));
  const file = join(dir, 'docs', `kill${app.ext}`);
  copyFileSync(join(root, 'tests/corpus', app.corpus), file);
  const r = { app: opt.app, trouble: name };
  const save = () => keys('\uE009s\uE000');
  let holder;
  try {
    await start(file);
    if (name === 'locked') {
      holder = spawn('powershell', [
        '-NoProfile',
        '-Command',
        `$f = [IO.File]::Open('${file}', 'Open', 'Read', 'None'); 'held'; Start-Sleep 60`,
      ]);
      await new Promise((done) => holder.stdout.once('data', done));
    }
    if (name === 'gone') renameSync(join(dir, 'docs'), join(dir, 'away'));
    if (name === 'windows') {
      const first = await wd('GET', s('/window'));
      await exec(
        'window.__TAURI_INTERNALS__.invoke("open_window", { query: arguments[0] });',
        `app=${opt.app}&path=${encodeURIComponent(file)}`,
      );
      const other = await waitFor(
        async () => (await wd('GET', s('/window/handles'))).find((w) => w !== first),
        'the second window',
      );
      await wd('POST', s('/window'), { handle: other });
      await waitFor(async () => (await wd('GET', s('/title'))).includes('kill'), 'its title');
      await waitFor(input, 'its editor');
      await put('K0002');
      await sleep(300);
      await save();
      await waitFor(() => tokens(file) === 2, 'the save of the second window');
      await wd('POST', s('/window'), { handle: first });
    }
    await put('K0001');
    await sleep(300);
    await save();
    await sleep(4000);
    r.says = await exec(`return [...document.querySelectorAll(
      '[role=alert],[role=alertdialog],[role=dialog],[role=status]')]
      .map((e) => e.textContent.trim()).filter(Boolean).join(' | ').slice(0, 300);`);
    r.changed = await exec(`const e = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(e); return e.defaultPrevented;`);
    const [out] = readdirSync(join(dir, 'out'));
    r.elsewhere = out ? last(join(dir, 'out', out)) : null;
    if (holder) {
      holder.kill();
      await waitFor(() => holder.exitCode !== null || holder.signalCode, 'the holder to end');
    }
    if (name === 'gone') {
      if (existsSync(join(dir, 'docs'))) r.bad = 'the folder was made again';
      else renameSync(join(dir, 'away'), join(dir, 'docs'));
    }
    r.disk = last(file);
    const left = readdirSync(join(dir, 'docs')).filter((f) => f !== basename(file));
    if (left.length) r.left = left;
    if (r.disk !== (name === 'windows' ? 2 : 0)) r.bad = `the file has ${r.disk}`;
    if (r.elsewhere !== 1 && !r.changed) r.bad = 'the change is nowhere and the window says saved';
  } catch (e) {
    r.bad = String(e.message).slice(0, 400);
  } finally {
    holder?.kill();
    await stop();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
  console.log(JSON.stringify(r));
  return r;
}

/** What one recovery copy of `--file` costs, and how long the window waits for the engine meanwhile. */
async function cost() {
  dir = mkdtempSync(join(tmpdir(), 'bo-kill-'));
  for (const d of ['cache', 'out', 'local', 'roaming']) mkdirSync(join(dir, d));
  const file = join(dir, `kill${app.ext}`);
  copyFileSync(opt.file, file);
  try {
    await start(file);
    await put('K0001');
    // The first change waits for the formula engine of a big workbook: not a part of the copy.
    await sleep(8000);
    const before = peak();
    const [copy, waits, edit] = await exec(
      `const { invoke } = window.__TAURI_INTERNALS__;
      return (async (app) => {
        const sheet = app === 'sheet';
        const read = [], waits = [], edit = [];
        const timed = async (f) => {
          const at = performance.now();
          await f();
          return Math.round(performance.now() - at);
        };
        const ask = () => (sheet ? invoke('sheet_call', { method: 'info', args: [] }) : invoke('engine_init'));
        const change = (i) => {
          if (sheet) return invoke('sheet_call', { method: 'setInputs', args: [0, JSON.stringify([[2, 5, String(i)]])] });
          if (app === 'doc') return invoke('engine_command', { json: JSON.stringify({ cmd: 'insertText', text: 'x' }) });
          return invoke('engine_slide_command', { json: JSON.stringify({ cmd: 'duplicateSlide', index: 0 }) });
        };
        for (let i = 0; i < 5; i++) {
          let going = true;
          const bytes = timed(async () => {
            // As the app does it: taken, then stored by the shell.
            const id = await invoke('copy_take', {
              kind: { sheet: 'xlsx', doc: 'docx', slide: 'pptx' }[app],
            });
            await invoke('copy_store', { id, key: 'kill.cost' });
            going = false;
          });
          let most = 0;
          // When the longest wait began, from the start of the copy.
          let when = 0;
          const begun = performance.now();
          // The first two copies without a change, the others with one.
          if (i > 1) edit.push(await timed(() => change(i)));
          while (going) {
            const at = Math.round(performance.now() - begun);
            const wait = await timed(ask);
            if (wait > most) [most, when] = [wait, at];
            await new Promise((done) => setTimeout(done, 10));
          }
          waits.push(most + ' at ' + when);
          read.push(await bytes);
        }
        return [read, waits, edit];
      })(arguments[0]);`,
      opt.app,
    );
    const line = { app: opt.app, file: basename(opt.file), copy, waits, edit };
    // The engine is in the process of the app, not in those of the web view.
    line.peakMb = [before, peak()];
    console.log(JSON.stringify(line));
  } finally {
    await stop();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
}

/**
 * Cells with a chart, one of them changed since the file was saved, go to another workbook: the
 * chart shows and stores the new number. What the first window wrote to the clipboard is what
 * the second one reads there; the clipboard of the computer is not used. Pictures in `--file`.
 */
async function chart() {
  dir = mkdtempSync(join(tmpdir(), 'bo-kill-'));
  for (const d of ['cache', 'out', 'local', 'roaming']) mkdirSync(join(dir, d));
  const [from, to] = ['kill-from.xlsx', 'kill-to.xlsx'].map((n) => join(dir, n));
  copyFileSync(join(root, 'tests/corpus/sheet/charts-1.xlsx'), from);
  copyFileSync(join(root, 'tests/corpus/sheet/cf-1.xlsx'), to);
  const goTo = async (ref) => {
    const box = await exec(`return [...document.querySelectorAll('input')]
      .find((i) => /^(Hộp tên|Name [Bb]ox)$/.test(i.getAttribute('aria-label') ?? ''));`);
    const at = `/element/${box[ELEMENT]}`;
    await wd('POST', s(`${at}/click`), {});
    await wd('POST', s(`${at}/value`), { text: `\uE009a\uE000${ref}\uE007` });
    await sleep(300);
  };
  const shot = async (name) => {
    await sleep(1000);
    const png = Buffer.from(await wd('GET', s('/screenshot')), 'base64');
    if (opt.file) writeFileSync(join(opt.file, `chart-${name}.png`), png);
  };
  const r = { app: 'sheet', chart: 'to another workbook' };
  try {
    await start(from);
    await ownClipboard();
    await goTo('B3');
    await keys('45\uE007');
    await goTo('A1:M18');
    await keys('\uE009c\uE000');
    const clip = await waitFor(() => exec('return window.killWritten;'), 'the copy');
    await shot('from');
    await stop();
    await start(to);
    await ownClipboard();
    await exec('window.killClip = arguments[0];', clip);
    await goTo('A1');
    await keys('\uE009v\uE000');
    await sleep(1500);
    await shot('to');
    await keys('\uE009s\uE000');
    const xml = await waitFor(() => {
      const part = [...unzip(to)].find(([n]) => /^xl\/charts\/chart\d+\.xml$/.test(n));
      return part?.[1].toString('utf8');
    }, 'the chart in the saved file');
    r.values = [...xml.matchAll(/<c:v>([^<]*)/g)].map((m) => m[1]).join(' ');
    r.reads = /<c:f>[^<]*/.exec(xml)?.[0];
    if (!xml.includes('<c:v>45</c:v>')) r.bad = 'the chart has the old number';
  } catch (e) {
    r.bad = String(e.message).slice(0, 400);
  } finally {
    await stop();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
  console.log(JSON.stringify(r));
  return r;
}

/** Work without a pause: how old (s) the oldest change was that each of five copies brought. */
async function busy() {
  const after = [];
  const putAt = [0];
  let kept = 0;
  let seen = 0;
  while (after.length < 5) {
    putAt.push(Date.now());
    await put(`K${String(putAt.length - 1).padStart(4, '0')}`);
    await sleep(2000);
    const [copy] = copies();
    const stored = copy ? statSync(copy).mtimeMs : 0;
    if (stored !== seen) {
      seen = stored;
      const n = last(copy);
      if (n > kept) after.push(Math.round((stored - putAt[kept + 1]) / 1000));
      kept = n;
    }
    if (Date.now() - putAt[kept + 1] > 700_000) throw new Error(`no copy after ${kept}`);
  }
  return after;
}

/** When the copy of a change is there, with the times of the product. */
async function soon() {
  dir = mkdtempSync(join(tmpdir(), 'bo-kill-'));
  for (const d of ['cache', 'out', 'local', 'roaming']) mkdirSync(join(dir, d));
  const file = join(dir, `kill${app.ext}`);
  copyFileSync(opt.file ?? join(root, 'tests/corpus', app.corpus), file);
  const r = { app: opt.app, soon: basename(opt.file ?? app.corpus), after: [] };
  try {
    await start(file);
    // Later than the first look at an unchanged document.
    await sleep(8000);
    if (opt.busy) r.after = await busy();
    for (let i = 1; !opt.busy && i <= 3; i++) {
      await put(`K000${i}`);
      const at = Date.now();
      await waitFor(() => copies().some((f) => last(f) === i), `copy ${i}`, 700_000);
      r.after.push(Math.round((Date.now() - at) / 1000));
    }
  } catch (e) {
    r.bad = String(e.message).slice(0, 400);
  } finally {
    await stop();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
  console.log(JSON.stringify(r));
  return r;
}

/**
 * A word that was deleted is in no part of the next copy. The copy before has it, so that the
 * search is known to find it. Times of the product.
 */
async function deleted() {
  // One the automatic correction leaves alone.
  const WORD = 'Watermelon';
  dir = mkdtempSync(join(tmpdir(), 'bo-kill-'));
  for (const d of ['cache', 'out', 'local', 'roaming']) mkdirSync(join(dir, d));
  const file = join(dir, `kill${app.ext}`);
  copyFileSync(opt.file ?? join(root, 'tests/corpus', app.corpus), file);
  const parts = () =>
    copies().flatMap((copy) =>
      [...unzip(copy)]
        .filter(
          ([, b]) =>
            b.includes(WORD) ||
            b.includes(Buffer.from(WORD, 'utf16le')) ||
            // In pieces between tags.
            b
              .toString('utf8')
              .replace(/<[^>]*>/g, '')
              .includes(WORD),
        )
        .map(([name]) => name),
    );
  const r = { app: opt.app, deleted: basename(opt.file ?? app.corpus) };
  try {
    await start(file);
    await sleep(8000);
    await put('K0001');
    await put(WORD);
    r.before = await waitFor(() => parts().length && parts(), 'a copy with the word', 120_000);
    if (opt.app === 'sheet') await keys('\uE013\uE017\uE015');
    else await keys('\uE003'.repeat(WORD.length + 1));
    await put('K0002');
    await waitFor(() => copies().some((f) => last(f) === 2), 'the second copy', 200_000);
    r.after = parts();
    if (r.after.length) r.bad = 'the deleted word is in the copy';
  } catch (e) {
    r.bad = String(e.message).slice(0, 400);
    // What is in the copies instead.
    r.copies = copies().map((f) =>
      [...unzip(f)]
        .filter(([n]) => app.text.test(n))
        .map(([, b]) =>
          b
            .toString('utf8')
            .replace(/<[^>]*>/g, '')
            .slice(0, 80),
        ),
    );
  } finally {
    await stop();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
  console.log(JSON.stringify(r));
  return r;
}

const all = [];
if (opt.phase === 'deleted') all.push(await deleted());
if (opt.phase === 'soon') all.push(await soon());
if (opt.phase === 'chart') all.push(await chart());
if (opt.phase === 'cost') await cost();
if (opt.phase === 'trouble')
  for (const name of ['locked', 'gone', 'windows']) all.push(await trouble(name));
for (const phase of Object.keys(PHASES).filter((p) => !opt.phase || p === opt.phase))
  for (let n = 1; n <= Number(opt.rounds); n++) all.push(await round(phase, n));

console.log('\n| App | While | Ended | Damaged or lost | Copy offered | Most not kept |');
console.log('|---|---|---|---|---|---|');
for (const phase of new Set(all.flatMap((r) => r.phase ?? []))) {
  const of = all.filter((r) => r.phase === phase);
  const most = Math.max(...of.map((r) => r.lost ?? 0));
  console.log(
    `| ${opt.app} | ${phase} | ${of.length} | ${of.filter((r) => r.bad).length} | ` +
      `${of.filter((r) => r.recovered).length} | ${most} of ${Math.max(...of.map((r) => r.sent ?? 0))} |`,
  );
}
process.exitCode = all.some((r) => r.bad) ? 1 : 0;
