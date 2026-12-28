/**
 * Desktop platform (Tauri 2). The engine runs natively in the Tauri process
 * (`apps/desktop/src-tauri`), exposing the same {@link EngineHost} API as the
 * WASM worker. Binary payloads use Tauri's raw IPC bodies (no JSON arrays).
 */
import { screenColorPicker } from '../web/eyeDropper';
import { invoke } from '@tauri-apps/api/core';
import { emit, listen } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { DesktopClipboard } from '../clipboard';
import { FileAccessStorage, LocalPreferences, LocalRecentFiles } from '../shared';
import type { ReplaceResult } from '../saveTarget';
import { DesktopDisplays } from './displays';
import type {
  CollabChange,
  DocInfo,
  DocumentStorage,
  EditResult,
  EngineHost,
  FileAccess,
  FontDescriptor,
  FontSource,
  GlyphOutline,
  HostFileLink,
  MessageBus,
  NativePageRaster,
  OfflineCache,
  TakenCopy,
  OpenedFile,
  PageDisplayList,
  PeerRects,
  ShowVideoInfo,
  ShowVideoOptions,
  SlideBox,
  TimedCommand,
  Platform,
  PrinterInfo,
  PrintService,
  PrintTarget,
  FileTimes,
  FolderContents,
  RecentFile,
  ShellIntegration,
  SignatureReport,
  SignerKind,
  SigningDefaults,
  SigningService,
  SignRequest,
  SlideCommand,
  SlideEditResult,
  UpdateService,
  UpdateStatus,
  WindowChrome,
  WindowManager,
} from '../types';
import { RpcSheetHost, type SheetMethod, type SheetRpc } from '../sheet';
import type { SlideExportOptions } from '../slideExport';
import type { PrintOptions, PrintPreview } from '../print';
import { DesktopAuth, type DesktopScheme } from './auth';
import { initWindowChrome, type ChromeInfo } from './chrome';
import { interceptClose } from './closing';
import { answerRestart } from './restart';
import { watchSession } from './session';
import { LeaveGuard } from '../unsaved';
import { WebCodecsVideo } from '../webcodecs';
import { FetchRemoteImages } from '../remoteImages';
import { webSpeech } from '../speech';
import { assetThesaurus } from '../thesaurus';
import { assetMapDatasets } from '../mapDatasets';
import { fromBase64 } from '../web/signing';
import type { PickedFolder, QueryDataSources } from '../sheetQuery';
import { webDictation } from '../dictation';
import { webHandwriting } from '../handwriting';
import { webMediaCapture } from '../mediaCapture';
import {
  canCaptureScreen,
  canRecordScreen,
  captureScreenPng,
  recordScreenVideo,
} from '../web/screenCapture';

export { DesktopAuth, DESKTOP_OIDC_PATH, isOidcCallback } from './auth';
export { DesktopChrome, initWindowChrome, MAX_BUTTON_EVENT } from './chrome';
export type { ChromeInfo, ChromeWindowApi } from './chrome';
export { interceptClose, type CloseApi } from './closing';
export type { DesktopAuthOptions, DesktopScheme } from './auth';

/** Minimal `invoke` signature so tests can inject a fake. */
export type Invoke = <T>(
  cmd: string,
  args?: Record<string, unknown> | Uint8Array,
  options?: { headers: Record<string, string> },
) => Promise<T>;

const toBytes = (v: ArrayBuffer | Uint8Array | number[]): Uint8Array =>
  v instanceof Uint8Array ? v : v instanceof ArrayBuffer ? new Uint8Array(v) : Uint8Array.from(v);

/** Native engine via Tauri commands. */
export class NativeEngineHost implements EngineHost {
  readonly backend = 'native' as const;
  private ready: Promise<void> | undefined;
  private gpuAvailable: Promise<boolean> | undefined;
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  init(): Promise<void> {
    // Share the initialization across editors and sheet commands.
    return (this.ready ??= this.call<number>('engine_init').then((faces) => {
      if (!faces) throw new Error('engine.nativeUnavailable');
    }));
  }
  open(bytes: Uint8Array, name: string, password?: string): Promise<DocInfo> {
    const headers: Record<string, string> = { 'x-file-name': encodeURIComponent(name) };
    if (password) headers['x-password'] = encodeURIComponent(password);
    return this.call<DocInfo>('engine_open', bytes, { headers });
  }
  async getPage(index: number): Promise<PageDisplayList> {
    return JSON.parse(await this.call<string>('engine_page', { index })) as PageDisplayList;
  }
  async getNativePageRaster(
    page: PageDisplayList,
    scale: number,
    base?: number,
  ): Promise<NativePageRaster | null> {
    this.gpuAvailable ??= this.call<boolean>('engine_gpu_available').catch(() => false);
    if (!(await this.gpuAvailable)) return null;
    try {
      const data = toBytes(
        await this.call<ArrayBuffer>('engine_gpu_page', {
          json: JSON.stringify(page),
          scale,
          base: base ?? null,
        }),
      );
      // Header: id, page width, page height, band left, top, width, height (u32 LE).
      if (data.byteLength < 28) return null;
      const header = new DataView(data.buffer, data.byteOffset, 28);
      const [id, width, height, left, top, bandWidth, bandHeight] = [0, 1, 2, 3, 4, 5, 6].map((i) =>
        header.getUint32(i * 4, true),
      ) as [number, number, number, number, number, number, number];
      if (!width || !height || bandWidth * bandHeight * 4 !== data.byteLength - 28) return null;
      if (left + bandWidth > width || top + bandHeight > height) return null;
      return {
        width,
        height,
        id,
        band: { left, top, width: bandWidth, height: bandHeight },
        pixels: data.subarray(28),
      };
    } catch {
      // Unsupported display-list commands and GPU errors keep the normal renderer intact.
      return null;
    }
  }
  async getGlyphOutlines(face: number, glyphs: number[]): Promise<GlyphOutline[]> {
    return JSON.parse(
      await this.call<string>('engine_glyph_outlines', { face, glyphs }),
    ) as GlyphOutline[];
  }
  async exportPdf(): Promise<Uint8Array> {
    return toBytes(await this.call<ArrayBuffer>('engine_export_pdf'));
  }
  newDocument(name: string): Promise<DocInfo> {
    return this.call<DocInfo>('engine_new', { name });
  }
  async command(cmd: TimedCommand): Promise<EditResult> {
    return JSON.parse(
      await this.call<string>('engine_command', { json: JSON.stringify(cmd) }),
    ) as EditResult;
  }
  async insertImage(bytes: Uint8Array, name: string): Promise<EditResult> {
    return JSON.parse(
      await this.call<string>('engine_insert_image', bytes, {
        headers: { 'x-file-name': encodeURIComponent(name) },
      }),
    ) as EditResult;
  }
  async getMedia(name: string): Promise<Uint8Array> {
    return toBytes(await this.call<ArrayBuffer>('engine_media', { name }));
  }
  async saveDocx(): Promise<Uint8Array> {
    return toBytes(await this.call<ArrayBuffer>('engine_save_docx'));
  }
  getSlideNotes(index: number): Promise<string> {
    return this.call<string>('engine_slide_notes', { index });
  }
  async savePptx(): Promise<Uint8Array> {
    return toBytes(await this.call<ArrayBuffer>('engine_save_pptx'));
  }
  async exportSlides(options: SlideExportOptions): Promise<Uint8Array> {
    return toBytes(
      await this.call<ArrayBuffer>('engine_slide_export', { json: JSON.stringify(options) }),
    );
  }
  async printPdf(options: PrintOptions): Promise<Uint8Array> {
    return toBytes(
      await this.call<ArrayBuffer>('engine_print_pdf', { json: JSON.stringify(options) }),
    );
  }
  async printPreview(options: PrintOptions, index: number): Promise<PrintPreview> {
    return JSON.parse(
      await this.call<string>('engine_print_preview', { json: JSON.stringify(options), index }),
    ) as PrintPreview;
  }
  async slideCommand(cmd: SlideCommand): Promise<SlideEditResult> {
    return JSON.parse(
      await this.call<string>('engine_slide_command', { json: JSON.stringify(cmd) }),
    ) as SlideEditResult;
  }
  async slideInsertPicture(bytes: Uint8Array, name: string): Promise<SlideEditResult> {
    return JSON.parse(
      await this.call<string>('engine_slide_insert_picture', bytes, {
        headers: { 'x-file-name': encodeURIComponent(name) },
      }),
    ) as SlideEditResult;
  }
  beginSave(): Promise<number> {
    return this.call<number>('engine_begin_save');
  }
  async markSaved(save?: number): Promise<void> {
    await this.call<null>('engine_mark_saved', { save: save ?? null });
  }
  async collabStart(seed: boolean, clientId?: number): Promise<CollabChange> {
    return JSON.parse(
      await this.call<string>('engine_collab_start', { seed, client: clientId ?? 0 }),
    ) as CollabChange;
  }
  async collabApply(change: string): Promise<EditResult> {
    return JSON.parse(
      await this.call<string>('engine_collab_apply', { json: change }),
    ) as EditResult;
  }
  async collabPeers(selections: [number, number][]): Promise<PeerRects[]> {
    return JSON.parse(
      await this.call<string>('engine_collab_peers', { json: JSON.stringify(selections) }),
    ) as PeerRects[];
  }
  async collabStop(): Promise<void> {
    await this.call<null>('engine_collab_stop');
  }
  async slideCollabStart(seed: boolean, clientId: number): Promise<CollabChange> {
    return JSON.parse(
      await this.call<string>('engine_slide_collab_start', { seed, client: clientId }),
    ) as CollabChange;
  }
  async slideCollabApply(change: string): Promise<SlideEditResult> {
    return JSON.parse(
      await this.call<string>('engine_slide_collab_apply', { json: change }),
    ) as SlideEditResult;
  }
  async slideCollabPeers(keys: string[]): Promise<({ slide: number; rect: SlideBox } | null)[]> {
    return JSON.parse(
      await this.call<string>('engine_slide_collab_peers', { json: JSON.stringify(keys) }),
    ) as ({ slide: number; rect: SlideBox } | null)[];
  }
  async videoBegin(opts: ShowVideoOptions): Promise<ShowVideoInfo> {
    return JSON.parse(
      await this.call<string>('engine_video_begin', { json: JSON.stringify(opts) }),
    ) as ShowVideoInfo;
  }
  async videoFrame(index: number, png = false): Promise<Uint8Array> {
    return toBytes(await this.call<ArrayBuffer>('engine_video_frame', { index, png }));
  }
  async videoGifAdd(index: number): Promise<void> {
    await this.call<null>('engine_video_gif_add', { index });
  }
  async videoGifFinish(): Promise<Uint8Array> {
    return toBytes(await this.call<ArrayBuffer>('engine_video_gif_finish'));
  }
  async videoEnd(): Promise<void> {
    await this.call<null>('engine_video_end');
  }
  dispose(): void {}
}

/** Transport to the native BlueSheet engine (apps/desktop/src-tauri/src/sheet_cmds.rs). */
function nativeSheetRpc(call: Invoke): SheetRpc {
  return async (method: SheetMethod, args: unknown[]) => {
    if (method === 'open') {
      const headers: Record<string, string> = {
        'x-file-name': encodeURIComponent(String(args[1])),
      };
      if (typeof args[2] === 'string' && args[2])
        headers['x-password'] = encodeURIComponent(args[2]);
      return call('sheet_open', args[0] as Uint8Array, { headers });
    }
    if (method === 'save' || method === 'exportPdf' || method === 'printPdf') {
      return toBytes(await call<ArrayBuffer>('sheet_binary', { method, args }));
    }
    return call('sheet_call', { method, args });
  };
}

/** BlueSheet engine running natively (apps/desktop/src-tauri/src/sheet_cmds.rs). */
export function createNativeSheetHost(call: Invoke = invoke as Invoke): RpcSheetHost {
  return new RpcSheetHost(nativeSheetRpc(call));
}

/** Real disk access through native dialogs. */
export class DesktopFileAccess implements FileAccess {
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  async openFile(accept: string[]): Promise<OpenedFile | null> {
    const picked = await this.call<{ name: string; path: string } | null>('pick_file', {
      extensions: accept.map((a) => a.replace(/^\./, '')),
    });
    if (!picked) return null;
    const bytes = toBytes(await this.call<ArrayBuffer>('read_file', { path: picked.path }));
    return { name: picked.name, path: picked.path, bytes };
  }
  async saveFile(bytes: Uint8Array, suggestedName: string): Promise<string | null> {
    return this.call<string | null>('save_file', bytes, {
      headers: { 'x-file-name': encodeURIComponent(suggestedName) },
    });
  }
  async replaceFile(path: string, bytes: Uint8Array): Promise<ReplaceResult> {
    return this.call<ReplaceResult>('replace_file', bytes, {
      headers: { 'x-file-path': encodeURIComponent(path) },
    });
  }
  async openPath(path: string): Promise<OpenedFile> {
    const bytes = toBytes(await this.call<ArrayBuffer>('read_file', { path }));
    return { name: path.split(/[\\/]/).pop() ?? path, path, bytes };
  }
}

/** A folder as the `pick_folder` / `read_folder` commands return it. */
interface NativeFolder {
  name: string;
  path: string;
  files: { name: string; data: string }[];
}

const toFolder = (f: NativeFolder): PickedFolder => ({
  name: f.name,
  path: f.path,
  files: f.files.map((x) => ({ name: x.name, bytes: fromBase64(x.data) })),
});

/** Get & Transform sources on the desktop: native folder dialog, direct web requests. */
export class DesktopQueryData implements QueryDataSources {
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  async pickFolder(): Promise<PickedFolder | null> {
    const f = await this.call<NativeFolder | null>('pick_folder');
    return f ? toFolder(f) : null;
  }
  async readFolder(path: string): Promise<PickedFolder> {
    return toFolder(await this.call<NativeFolder>('read_folder', { path }));
  }
  async fetchWeb(url: string): Promise<Uint8Array> {
    try {
      return toBytes(await this.call<ArrayBuffer>('fetch_web', { url }));
    } catch (e) {
      throw new Error(typeof e === 'string' ? e : 'network', { cause: e });
    }
  }
}

/**
 * Offline cache in a local folder (`<app data>/offline`, prompt §3.4
 * "desktop = thư mục cache cục bộ"): survives restarts and web view resets,
 * holds offline saves of host files and the crash-recovery copy.
 */
export class DesktopDiskCache implements OfflineCache {
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  async get(key: string): Promise<Uint8Array | null> {
    try {
      return toBytes(await this.call<ArrayBuffer>('cache_get', { key }));
    } catch (e) {
      if (String(e).includes('cache:missing')) return null;
      throw e;
    }
  }
  async put(key: string, value: Uint8Array): Promise<void> {
    await this.call('cache_put', value, { headers: { 'x-cache-key': encodeURIComponent(key) } });
  }
  async delete(key: string): Promise<void> {
    await this.call('cache_delete', { key });
  }
  async take(kind: 'docx' | 'xlsx' | 'pptx'): Promise<TakenCopy> {
    const id = await this.call<number>('copy_take', { kind });
    return {
      store: (key) => this.call<void>('copy_store', { id, key }),
      forget: () => this.call<void>('copy_forget', { id }),
    };
  }
}

/** Desktop uses the fonts compiled into the native engine (same list/order as the web). */
export class NativeFontSource implements FontSource {
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  async list(): Promise<FontDescriptor[]> {
    const files = await this.call<string[]>('bundled_fonts');
    return files.map((file) => ({ family: file.split('-')[0] ?? file, file }));
  }
  async load(): Promise<Uint8Array> {
    throw new Error('fonts.nativeOnly');
  }
}

/**
 * OS print UI (apps/desktop/src-tauri/src/print.rs): the PDF opens in a print
 * window whose web view print dialog starts (Windows WebView2, macOS
 * WKWebView); elsewhere the default PDF viewer prints it.
 */
export class DesktopPrint implements PrintService {
  /** Label of the last print window (`null`: the default viewer was used). */
  lastWindow: string | null = null;
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  async printPdf(pdf: Uint8Array, title: string): Promise<void> {
    this.lastWindow = await this.call<string | null>('print_pdf', pdf, {
      headers: { 'x-file-name': encodeURIComponent(title) },
    });
  }
  printers(): Promise<PrinterInfo[]> {
    return this.call<PrinterInfo[]>('printers');
  }
  printerProperties(printer: string): Promise<boolean> {
    return this.call<boolean>('printer_properties', { printer });
  }
  async printTo(
    app: 'doc' | 'slide' | 'sheet',
    options: PrintOptions,
    to: PrintTarget,
  ): Promise<void> {
    await this.call<null>(app === 'sheet' ? 'sheet_print_to' : 'engine_print_to', {
      json: JSON.stringify(options),
      to,
    });
  }
}

/** Auto-update through the Tauri updater (apps/desktop/src-tauri/src/update.rs). */
export class DesktopUpdates implements UpdateService {
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  async check(): Promise<UpdateStatus> {
    try {
      return await this.call<UpdateStatus>('update_check');
    } catch (e) {
      return { state: 'failed', message: e instanceof Error ? e.message : String(e) };
    }
  }
  install(): Promise<boolean> {
    return this.call<boolean>('update_install');
  }
}

/** Digital signatures in the native process (`sign_cmds.rs`, ADR-0007). */
export class DesktopSigning implements SigningService {
  readonly kinds: SignerKind[] = ['file', 'token', 'remote'];
  constructor(private readonly call: Invoke = invoke as Invoke) {}
  defaults(): Promise<SigningDefaults> {
    return this.call<SigningDefaults>('sign_defaults');
  }
  listTokenCertificates(module: string) {
    return this.call<import('../types').TokenCertificate[]>('sign_token_certificates', { module });
  }
  async sign(bytes: Uint8Array, request: SignRequest): Promise<Uint8Array> {
    return toBytes(
      await this.call<ArrayBuffer>('sign_document', bytes, {
        headers: { 'x-sign-request': encodeURIComponent(JSON.stringify(request)) },
      }),
    );
  }
  async verify(bytes: Uint8Array): Promise<SignatureReport> {
    return JSON.parse(await this.call<string>('verify_document', bytes)) as SignatureReport;
  }
}

/** Events the shell sends to this window only (files and links go to the window used last). */
async function listenHere<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  return getCurrentWebviewWindow().listen<T>(event, (e) => handler(e.payload));
}

class DesktopWindow implements WindowManager {
  /** Set by {@link DesktopPlatform.initChrome} where the app title bar is the caption. */
  chrome?: WindowChrome;
  closeDocument?: () => Promise<void>;
  readonly leave = new LeaveGuard();
  constructor(private readonly call: Invoke) {}
  setTitle(title: string): void {
    document.title = title;
    void this.call('set_title', { title }).catch(() => {});
  }
  /** Opens a native window; `url` is an app query such as `?app=sheet`. */
  async openNew(url: string): Promise<void> {
    const query = url.includes('?') ? url.slice(url.indexOf('?') + 1) : url;
    await this.call<string>('open_window', { query });
  }
  /** Tiles the document windows on this window's monitor (View › Arrange All). */
  setVisible(visible: boolean): Promise<void> {
    return this.call('set_window_visible', { visible });
  }

  arrangeAll(): Promise<number> {
    return this.call<number>('arrange_windows');
  }
  /** Puts them one over the other, a step apart (View › Cascade). */
  cascade(): Promise<number> {
    return this.call<number>('arrange_windows', { cascade: true });
  }
  /** Restores and focuses this window (View › Switch Windows). */
  async focus(): Promise<void> {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    const w = getCurrentWindow();
    await w.unminimize();
    await w.setFocus();
  }
}

type WindowApp = 'doc' | 'sheet' | 'slide';

/** Which editor opens a file (by extension). */
export function appForPath(name: string): WindowApp {
  if (/\.(xlsx|xlsm|xltx|xltm|xlsb|xls|ods|csv|slk|sylk|dif|prn|dbf)$/i.test(name)) return 'sheet';
  if (/\.(pptx|pptm|potx|potm|ppsx|ppsm|ppt|odp)$/i.test(name)) return 'slide';
  return 'doc';
}

/** Stored BlueOffice server setting (deep links to host files). */
const SERVER_KEY = 'blueoffice.desktop.server';

class DesktopShell implements ShellIntegration {
  /** Insert › Screenshot (getDisplayMedia; see `web/screenCapture.ts`). */
  captureScreen = canCaptureScreen() ? captureScreenPng : undefined;
  recordScreen = canRecordScreen() ? recordScreenVideo : undefined;
  pickScreenColor = screenColorPicker();
  private recent = new LocalRecentFiles('blueoffice.desktop.recent');
  constructor(private readonly call: Invoke) {}
  inputLanguage(): Promise<string | null> {
    return this.call<string | null>('input_language').catch(() => null);
  }
  async recentFiles(): Promise<RecentFile[]> {
    return this.recent.list();
  }
  async addRecentFile(file: RecentFile): Promise<void> {
    this.recent.add(file);
  }
  fileTimes(path: string): Promise<FileTimes> {
    return this.call<FileTimes>('file_times', { path });
  }
  listFolder(path: string, extensions: readonly string[]): Promise<FolderContents> {
    return this.call<FolderContents>('list_folder', { path, extensions });
  }
  async revealFile(path: string): Promise<void> {
    await this.call<null>('reveal_file', { path });
  }
  onOpenLink(handler: (link: HostFileLink) => void): () => void {
    let disposed = false;
    void this.call<HostFileLink | null>('startup_link').then((l) => {
      if (l && !disposed) handler(l);
    });
    const un = listenHere<HostFileLink>('open-link', (link) => {
      if (!disposed) handler(link);
    });
    return () => {
      disposed = true;
      void un.then((f) => f());
    };
  }
  async serverUrl(): Promise<string | null> {
    // The environment (deployment / tests) wins over the user's setting.
    const env = await this.call<string | null>('server_url').catch(() => null);
    if (env) return env;
    try {
      return localStorage.getItem(SERVER_KEY);
    } catch {
      return null;
    }
  }
  async setServerUrl(url: string | null): Promise<void> {
    try {
      if (url) localStorage.setItem(SERVER_KEY, url.trim().replace(/\/+$/, ''));
      else localStorage.removeItem(SERVER_KEY);
    } catch {
      // Storage unavailable: the environment variable still works.
    }
  }
  async serverFromEnvironment(): Promise<boolean> {
    return !!(await this.call<string | null>('server_url').catch(() => null));
  }
  hasLaunchRequest(): Promise<boolean> {
    // A window opened for a forwarded file (`?path=`) shows that file, not the Start screen.
    if (typeof window !== 'undefined' && new URLSearchParams(window.location.search).has('path')) {
      return Promise.resolve(true);
    }
    return this.call<boolean>('has_launch_request').catch(() => false);
  }
  async getSetting(key: string): Promise<string | null> {
    try {
      return localStorage.getItem(`blueoffice.desktop.${key}`);
    } catch {
      return null;
    }
  }
  async setSetting(key: string, value: string | null): Promise<void> {
    try {
      if (value === null) localStorage.removeItem(`blueoffice.desktop.${key}`);
      else localStorage.setItem(`blueoffice.desktop.${key}`, value);
    } catch {
      // Storage unavailable: the setting lasts for this run only.
    }
  }
  async openExternal(url: string): Promise<void> {
    await this.call('open_url', { url });
  }
  onAuthCallback(handler: (url: string) => void): () => void {
    let disposed = false;
    const un = listen<string>('auth-callback', (e) => {
      if (!disposed) handler(e.payload);
    });
    return () => {
      disposed = true;
      void un.then((f) => f());
    };
  }
  onOpenRequest(handler: (file: OpenedFile) => void): () => void {
    let disposed = false;
    const query = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search);
    // The editor shown in this window (the shell picks it from the file's type).
    let shown: WindowApp | null = null;
    const openPath = async (path: string) => {
      const name = path.split(/[\\/]/).pop() ?? path;
      const target = appForPath(name);
      if (shown && shown !== target) {
        // This window already edits another kind of document: keep it and
        // open the file in a new window of the right app.
        const q = `app=${target}&path=${encodeURIComponent(path)}`;
        await this.call<string>('open_window', { query: q });
        return;
      }
      const bytes = toBytes(await this.call<ArrayBuffer>('read_file', { path }));
      if (disposed) return;
      shown = target;
      handler({ name, path, bytes });
    };
    const routed = query.get('path');
    if (routed) {
      // A window opened for a file forwarded to another window.
      void openPath(routed);
    } else if (query.get('start') !== '1') {
      // File passed on the command line (file association), not for a new empty window …
      void this.call<string | null>('startup_file').then((p) => {
        if (p) void openPath(p);
      });
    }
    // … or forwarded later by a second instance / deep link.
    const un = listenHere<string>('open-file', (path) => void openPath(path));
    return () => {
      disposed = true;
      void un.then((f) => f());
    };
  }
}

/** Window channel over Tauri events (every window of the app hears them). */
export class TauriBus implements MessageBus {
  private readonly me = Math.random().toString(36).slice(2);
  private readonly event: string;
  private readonly unlisten: (() => void)[] = [];
  constructor(name: string) {
    this.event = `bo-channel-${name.replace(/[^A-Za-z0-9_-]/g, '_')}`;
  }
  post(msg: unknown): void {
    void emit(this.event, { from: this.me, msg }).catch(() => {});
  }
  onMessage(handler: (msg: unknown) => void): () => void {
    let un: (() => void) | null = null;
    let done = false;
    void listen<{ from: string; msg: unknown }>(this.event, (e) => {
      if (e.payload.from !== this.me) handler(e.payload.msg);
    }).then((f) => {
      if (done) f();
      else un = f;
    });
    const off = () => {
      done = true;
      un?.();
    };
    this.unlisten.push(off);
    return off;
  }
  close(): void {
    for (const f of this.unlisten.splice(0)) f();
  }
}

export interface DesktopPlatformOptions {
  storage?: (files: FileAccess) => DocumentStorage;
  invoke?: Invoke;
  /** App of this shell: picks the sign-in redirect scheme (`bluedoc://auth/oidc`). */
  scheme?: DesktopScheme;
  /** Base URL of bundled assets. */
  baseUrl?: string;
  /** Last work before the window closes (a hosted session saves its version). */
  closing?: () => Promise<unknown> | undefined;
  /** What Windows shows when unsaved changes hold back a sign-out or shutdown. */
  unsavedReason?: () => string;
  /** Ends the document of the only window: the Start screen takes its place. */
  startScreen?: () => void;
}

/** The desktop platform; `auth` is configured with the BlueOffice server once known. */
export interface DesktopPlatform extends Platform {
  auth: DesktopAuth;
  updates: UpdateService;
  /**
   * Window chrome (ADR-0016): tags `<html>` with the OS (UI font) and, where the app title bar
   * is the caption, gives `window.chrome`. Await once before the first render.
   */
  initChrome(): Promise<ChromeInfo | null>;
}

/** Build the desktop platform. */
export function createDesktopPlatform(opts: DesktopPlatformOptions = {}): DesktopPlatform {
  const call = opts.invoke ?? (invoke as Invoke);
  const files = new DesktopFileAccess(call);
  const shell = new DesktopShell(call);
  const engine = new NativeEngineHost(call);
  let sheetReady: Promise<void> | undefined;
  const windows = new DesktopWindow(call);
  const { startScreen } = opts;
  if (startScreen)
    windows.closeDocument = async () => {
      if ((await call<number>('document_windows').catch(() => 1)) < 2) return startScreen();
      // Answered already: the close request does not ask again.
      windows.leave.handOver();
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().close();
    };
  return {
    kind: 'desktop',
    initChrome: () => {
      void interceptClose(windows.leave, opts.closing).catch(() => {});
      void answerRestart({
        guard: windows.leave,
        listen: listenHere,
        answer: (answer) => call('leave_answer', { answer }),
        show: () => windows.focus(),
        closing: opts.closing,
        accept: (input) => {
          document.body.inert = !input;
        },
      }).catch(() => {});
      void watchSession({
        guard: windows.leave,
        listen: listenHere,
        hold: (unsaved) =>
          call('session_hold', {
            reason: unsaved ? (opts.unsavedReason?.() ?? 'Unsaved changes') : null,
          }),
        close: async () => {
          const { getCurrentWindow } = await import('@tauri-apps/api/window');
          await getCurrentWindow().close();
        },
      }).catch(() => {});
      return initWindowChrome(windows, call as Parameters<typeof initWindowChrome>[1]);
    },
    files,
    storage: opts.storage ? opts.storage(files) : new FileAccessStorage(files),
    clipboard: new DesktopClipboard(call),
    fonts: new NativeFontSource(call),
    print: new DesktopPrint(call),
    engine,
    auth: new DesktopAuth({
      scheme: opts.scheme ?? 'bluedoc',
      shell,
      // BlueID: discovery / token endpoint and the loopback redirect through the shell (oidc_cmds.rs).
      native: {
        http: (url, form) =>
          call<{ status: number; body: string }>('oidc_http', { url, form: form ?? null }),
        loopback: () => call<number>('oidc_loopback_start'),
      },
      onStorageChange: (fn) => globalThis.addEventListener?.('storage', fn),
    }),
    window: windows,
    offline: new DesktopDiskCache(call),
    preferences: new LocalPreferences(),
    shell,
    channel: (name: string) => new TauriBus(name),
    sheet: new RpcSheetHost(nativeSheetRpc(call), () => (sheetReady ??= engine.init())),
    signing: new DesktopSigning(call),
    updates: new DesktopUpdates(call),
    // The webview (WebView2 / WebKitGTK) encodes when it has WebCodecs; else GIF / PNG only.
    video: new WebCodecsVideo(),
    // The webview's Web Speech API (WebView2: the Windows voices) for read aloud.
    speech: webSpeech(),
    // Thesaurus data bundled with the app's front end, read on first use (CORE-THES-001).
    thesaurus: assetThesaurus(opts.baseUrl ?? import.meta.env?.BASE_URL ?? '/'),
    // Map chart boundary datasets bundled with the front end (CORE-CHART-006).
    mapDatasets: assetMapDatasets(opts.baseUrl ?? import.meta.env?.BASE_URL ?? '/'),
    // The webview's recogniser when it has one (WebView2 may not; CORE-LANG-002); the
    // dictation UI says so when it is missing or fails to start.
    ...((): Pick<Platform, 'dictation'> => {
      const dictation = webDictation();
      return dictation ? { dictation } : {};
    })(),
    // The webview's Handwriting Recognition API when it has one (CORE-INK-002); without it the
    // ink → text / math commands say they are unavailable.
    ...((): Pick<Platform, 'handwriting'> => {
      const handwriting = webHandwriting(
        globalThis,
        () => document.documentElement.lang || 'en-US',
      );
      return handwriting ? { handwriting } : {};
    })(),
    // Microphone / camera through getUserMedia + MediaRecorder (recorded shows, SLIDE-REC-001).
    media: webMediaCapture(),
    displays: new DesktopDisplays(call),
    images: new FetchRemoteImages(),
    dataSources: new DesktopQueryData(call),
  };
}
