import { screenColorPicker } from './eyeDropper';
import {
  AnonymousSession,
  BroadcastBus,
  BrowserClipboard,
  FileAccessStorage,
  IndexedDbCache,
  LocalPreferences,
  LocalRecentFiles,
} from '../shared';
import type {
  AuthSession,
  DocumentStorage,
  FileAccess,
  FontDescriptor,
  FontSource,
  OpenedFile,
  OrganizationPolicy,
  Platform,
  PrintService,
  ShareOutcome,
  ShellIntegration,
  WindowManager,
} from '../types';
import { WebEngineHost } from './WebEngineHost';
import { createWebSheetHost, webSheetTransport } from './WebSheetHost';
import { browserRegion } from './region';
import { WebSigning } from './signing';
import { WebCodecsVideo } from '../webcodecs';
import { guardUnload, LeaveGuard } from '../unsaved';
import { webSpeech } from '../speech';
import { webMediaCapture } from '../mediaCapture';
import { ServerAiProvider } from '../ai';
import { ServerAddinCatalog } from '../addins';
import { ServerTranslationProvider } from '../translation';
import { assetThesaurus } from '../thesaurus';
import { assetMapDatasets } from '../mapDatasets';
import { ServerRemoteShow } from '../remoteShow';
import { defaultDictation } from '../dictation';
import { defaultHandwriting } from '../handwriting';
import { WebDisplays, presentationReceiverBus } from './displays';
import { FetchRemoteImages } from '../remoteImages';
import { createBrowserQueryData } from '../queryData';
import {
  canCaptureScreen,
  canRecordScreen,
  captureScreenPng,
  recordScreenVideo,
} from './screenCapture';

export { WebSigning } from './signing';
export type { SignatureBackend, WebSigningOptions } from './signing';

export { WebEngineHost, createWebSheetHost, webSheetTransport };
export { createWebAuth, fetchOrganizationPolicy, AUTH_CALLBACK_PATH } from './auth';
export { BffSession } from './bff';
export { registerServiceWorker } from './pwa';

/** A file handle of the File System Access API (WICG spec; only the parts used here). */
export interface FsFileHandle {
  readonly name: string;
  getFile(): Promise<{ name: string; arrayBuffer(): Promise<ArrayBuffer> }>;
  createWritable(): Promise<{ write(data: Blob): Promise<void>; close(): Promise<void> }>;
  queryPermission?(d: { mode: 'readwrite' }): Promise<'granted' | 'denied' | 'prompt'>;
  requestPermission?(d: { mode: 'readwrite' }): Promise<'granted' | 'denied' | 'prompt'>;
}

interface PickerType {
  description: string;
  accept: Record<string, string[]>;
}

/** `window.showOpenFilePicker` / `showSaveFilePicker` (Chromium-based browsers). */
export interface FsPickers {
  showOpenFilePicker(o: { multiple?: boolean; types?: PickerType[] }): Promise<FsFileHandle[]>;
  showSaveFilePicker(o: { suggestedName?: string; types?: PickerType[] }): Promise<FsFileHandle>;
}

/** The pickers when the File System Access API is usable (not under automation: native dialogs cannot be driven). */
export function fileSystemAccess(w: unknown = globalThis): FsPickers | null {
  const g = w as Partial<FsPickers> & { navigator?: { webdriver?: boolean } };
  return typeof g.showOpenFilePicker === 'function' &&
    typeof g.showSaveFilePicker === 'function' &&
    !g.navigator?.webdriver
    ? (g as FsPickers)
    : null;
}

const isAbort = (e: unknown) => e instanceof Error && e.name === 'AbortError';

/** Picker filter for a file name ("Tài liệu (.docx)"). */
function typesFor(name: string, mime: string): PickerType[] {
  const ext = name.includes('.') ? `.${name.split('.').pop()!.toLowerCase()}` : '';
  return ext
    ? [
        {
          description: ext.slice(1).toUpperCase(),
          accept: { [mime || 'application/octet-stream']: [ext] },
        },
      ]
    : [];
}

/**
 * Opening and saving files on the web: the File System Access API when the
 * browser has it (open picker; Save writes back into the file that was
 * opened, other names ask with the save picker), else `<input type=file>`
 * and a download.
 */
export class WebFileAccess implements FileAccess {
  /** Handles of files opened with the picker, by name (Save writes back in place). */
  private readonly handles = new Map<string, FsFileHandle>();

  constructor(private readonly fs: FsPickers | null = fileSystemAccess()) {}

  async openFile(accept: string[]): Promise<OpenedFile | null> {
    if (this.fs) {
      try {
        const [h] = await this.fs.showOpenFilePicker({
          multiple: false,
          types: [
            {
              description: accept.join(', '),
              accept: { 'application/octet-stream': accept.filter((a) => a.startsWith('.')) },
            },
          ],
        });
        if (!h) return null;
        const file = await h.getFile();
        this.handles.set(file.name, h);
        return { name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) };
      } catch (e) {
        if (isAbort(e)) return null;
        // Picker refused (e.g. cross-origin iframe): fall back to the input element.
      }
    }
    return new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = accept.join(',');
      input.style.display = 'none';
      input.addEventListener('change', async () => {
        const file = input.files?.[0];
        input.remove();
        if (!file) return resolve(null);
        resolve({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) });
      });
      input.addEventListener('cancel', () => {
        input.remove();
        resolve(null);
      });
      document.body.appendChild(input);
      input.click();
    });
  }

  async openFiles(accept: string[]): Promise<OpenedFile[]> {
    const read = async (f: {
      name: string;
      arrayBuffer(): Promise<ArrayBuffer>;
    }): Promise<OpenedFile> => ({
      name: f.name,
      bytes: new Uint8Array(await f.arrayBuffer()),
    });
    if (this.fs) {
      try {
        const hs = await this.fs.showOpenFilePicker({
          multiple: true,
          types: [
            {
              description: accept.join(', '),
              accept: { 'application/octet-stream': accept.filter((a) => a.startsWith('.')) },
            },
          ],
        });
        return await Promise.all(hs.map(async (h) => read(await h.getFile())));
      } catch (e) {
        if (isAbort(e)) return [];
        // Picker refused (e.g. cross-origin iframe): fall back to the input element.
      }
    }
    return new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.multiple = true;
      input.accept = accept.join(',');
      input.style.display = 'none';
      input.addEventListener('change', async () => {
        const files = [...(input.files ?? [])];
        input.remove();
        resolve(await Promise.all(files.map(read)));
      });
      input.addEventListener('cancel', () => {
        input.remove();
        resolve([]);
      });
      document.body.appendChild(input);
      input.click();
    });
  }

  async saveFile(bytes: Uint8Array, suggestedName: string, mime: string): Promise<string | null> {
    const blob = new Blob([bytes as BlobPart], { type: mime });
    if (this.fs) {
      try {
        let h = this.handles.get(suggestedName);
        if (h?.requestPermission) {
          const p = (await h.queryPermission?.({ mode: 'readwrite' })) ?? 'prompt';
          if (p !== 'granted' && (await h.requestPermission({ mode: 'readwrite' })) !== 'granted')
            h = undefined;
        }
        h ??= await this.fs.showSaveFilePicker({
          suggestedName,
          types: typesFor(suggestedName, mime),
        });
        const w = await h.createWritable();
        await w.write(blob);
        await w.close();
        this.handles.set(h.name, h);
        return h.name;
      } catch (e) {
        if (isAbort(e)) return null;
        // Not allowed here: download instead.
      }
    }
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = suggestedName;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 30_000);
    return suggestedName;
  }
}

/** Fonts shipped with the app under `<base>/fonts/` (see assets/fonts/manifest.json). */
export class BundledFontSource implements FontSource {
  constructor(private readonly baseUrl: string) {}
  async list(): Promise<FontDescriptor[]> {
    const res = await fetch(`${this.baseUrl}fonts/manifest.json`);
    if (!res.ok) throw new Error(`fonts.manifestMissing (${res.status})`);
    const m = (await res.json()) as { fonts: string[] };
    return m.fonts.map((file) => ({ family: file.split('-')[0] ?? file, file }));
  }
  async load(file: string): Promise<Uint8Array> {
    const res = await fetch(`${this.baseUrl}fonts/${file}`);
    if (!res.ok) throw new Error(`fonts.loadFailed: ${file}`);
    return new Uint8Array(await res.arrayBuffer());
  }
}

/** Web printing: open the engine-generated PDF and use the browser's print. */
export class WebPrint implements PrintService {
  async printPdf(pdf: Uint8Array, title: string): Promise<void> {
    const url = URL.createObjectURL(new Blob([pdf as BlobPart], { type: 'application/pdf' }));
    const frame = document.createElement('iframe');
    frame.style.cssText = 'position:fixed;width:0;height:0;border:0;right:0;bottom:0';
    frame.title = title;
    frame.src = url;
    document.body.appendChild(frame);
    frame.onload = () => {
      frame.contentWindow?.focus();
      frame.contentWindow?.print();
      setTimeout(() => {
        frame.remove();
        URL.revokeObjectURL(url);
      }, 60_000);
    };
  }
}

class WebWindow implements WindowManager {
  readonly leave = new LeaveGuard();
  constructor() {
    if (typeof window !== 'undefined') guardUnload(this.leave, window);
  }
  setTitle(title: string): void {
    document.title = title;
  }
  async openNew(url: string): Promise<void> {
    window.open(url, '_blank', 'noopener');
  }
}

/**
 * Whether `url` may leave the app: `http(s)://host…` or `mailto:…`, written
 * plainly (no whitespace or control characters anywhere).
 */
export function isExternalUrl(url: string): boolean {
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u0020\u007f-\u009f\s]/.test(url)) return false;
  return /^https?:\/\/[^/]/i.test(url) || /^mailto:[^\s]/i.test(url);
}

export class WebShell implements ShellIntegration {
  /** Insert › Screenshot (getDisplayMedia; see `web/screenCapture.ts`). */
  captureScreen = canCaptureScreen() ? captureScreenPng : undefined;
  recordScreen = canRecordScreen() ? recordScreenVideo : undefined;
  pickScreenColor = screenColorPicker();
  private recent = new LocalRecentFiles();
  async recentFiles() {
    return this.recent.list();
  }
  async addRecentFile(file: Parameters<ShellIntegration['addRecentFile']>[0]) {
    this.recent.add(file);
  }
  onOpenRequest(): () => void {
    return () => {};
  }
  /**
   * A link followed in a slide show (SLIDE-ACTION-001): a new tab that cannot
   * reach this page (`rel="noopener noreferrer"`). Anything but `http`, `https`
   * and `mailto` is refused here too, whatever the caller checked.
   */
  /** Web Share API level 2 (files): the system share sheet where the browser has one. */
  async shareFile(file: { name: string; bytes: Uint8Array; type: string }): Promise<ShareOutcome> {
    const nav = typeof navigator === 'undefined' ? null : navigator;
    if (!nav?.share || !nav.canShare) return 'unsupported';
    const f = new File([file.bytes as BlobPart], file.name, { type: file.type });
    if (!nav.canShare({ files: [f] })) return 'unsupported';
    try {
      await nav.share({ files: [f], title: file.name });
      return 'shared';
    } catch (e) {
      // AbortError: the person closed the sheet; NotAllowedError etc.: not available here.
      return e instanceof DOMException && e.name === 'AbortError' ? 'cancelled' : 'unsupported';
    }
  }
  async openExternal(url: string): Promise<void> {
    if (!isExternalUrl(url)) throw new Error('openExternal.refused');
    const a = document.createElement('a');
    a.href = url;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    a.style.display = 'none';
    document.body.appendChild(a);
    a.click();
    a.remove();
  }
}

export interface WebPlatformOptions {
  /** Base URL where `fonts/` and `samples/` are served (default: Vite BASE_URL). */
  baseUrl?: string;
  storage?: (files: FileAccess) => DocumentStorage;
  /** Signed-in session (OIDC, see {@link createWebAuth}); anonymous when absent. */
  auth?: AuthSession;
  /** The organization's policy (see {@link fetchOrganizationPolicy}); absent = no restriction. */
  policy?: OrganizationPolicy;
}

/**
 * Headers of a request to the BlueOffice server: the bearer token of an OIDC session, the
 * anti-forgery header of the server's cookie session (BFF), nothing when anonymous.
 */
export async function serverHeaders(auth?: AuthSession): Promise<Record<string, string>> {
  if (!auth) return {};
  const [token, extra] = await Promise.all([
    auth.getAccessToken().catch(() => null),
    auth.requestHeaders?.() ?? Promise.resolve({}),
  ]);
  return token ? { ...extra, Authorization: `Bearer ${token}` } : { ...extra };
}

/** Build the web platform. */
export function createWebPlatform(opts: WebPlatformOptions = {}): Platform {
  const baseUrl = opts.baseUrl ?? import.meta.env.BASE_URL ?? '/';
  const files = new WebFileAccess();
  const fonts = new BundledFontSource(baseUrl);
  const dictionaries = async () => {
    const get = async (f: string) => {
      const res = await fetch(`${baseUrl}dictionaries/en_US/${f}`);
      if (!res.ok) throw new Error(`dictionary ${f}: ${res.status}`);
      return new Uint8Array(await res.arrayBuffer());
    };
    return [{ aff: await get('en_US.aff'), dic: await get('en_US.dic') }];
  };
  const uiLanguage = () => document.documentElement.lang || 'en-US';
  const engine = new WebEngineHost(fonts, undefined, dictionaries, uiLanguage, browserRegion);
  const env = import.meta.env as Record<string, string | undefined>;
  const signing = new WebSigning(engine, {
    defaults: {
      remoteUrl: env.VITE_BO_REMOTE_SIGN_URL ?? null,
      // The organization's time-stamping authority (BlueAdmin) before the build's default.
      tsaUrl: opts.policy?.signatureTimestampUrl ?? env.VITE_BO_TSA_URL ?? null,
    },
    anchorsUrl: env.VITE_BO_TRUST_ANCHORS_URL ?? `${baseUrl}trust/anchors.pem`,
    // CRL / OCSP through the BlueOffice server (browsers cannot reach CAs: CORS).
    revocationProxy: env.VITE_BO_REVOCATION_PROXY_URL
      ? {
          url: env.VITE_BO_REVOCATION_PROXY_URL,
          auth: async () => {
            const headers = await serverHeaders(opts.auth);
            return Object.keys(headers).length > 0 ? { headers } : {};
          },
        }
      : undefined,
  });
  return {
    kind: 'web',
    files,
    storage: opts.storage ? opts.storage(files) : new FileAccessStorage(files),
    clipboard: new BrowserClipboard(),
    fonts,
    print: new WebPrint(),
    engine,
    auth: opts.auth ?? new AnonymousSession(),
    ...(opts.policy ? { policy: opts.policy } : {}),
    window: new WebWindow(),
    offline: new IndexedDbCache(),
    shell: new WebShell(),
    // A page shown through the Presentation API talks over its presentation connection.
    channel: (name: string) => presentationReceiverBus() ?? new BroadcastBus(name),
    preferences: new LocalPreferences(),
    sheet: createWebSheetHost(fonts, uiLanguage, undefined, dictionaries, browserRegion),
    signing,
    video: new WebCodecsVideo(),
    // W3C Web Speech API (read aloud, CORE-LANG-003).
    speech: webSpeech(),
    // Thesaurus data fetched on first use (`thesaurus/en/en.json.gz`, CORE-THES-001).
    thesaurus: assetThesaurus(baseUrl),
    // Map chart boundary datasets (`maps/<id>/`, CORE-CHART-006).
    mapDatasets: assetMapDatasets(baseUrl),
    // Microphone / camera through getUserMedia + MediaRecorder (recorded shows, SLIDE-REC-001).
    media: webMediaCapture(),
    // Translation through the BlueOffice server (CORE-LANG-001): same origin unless
    // VITE_BO_TRANSLATE_URL names it, `off` = none. The server answers 404 (nothing is sent on)
    // until an administrator configures a translation service.
    ...(env.VITE_BO_TRANSLATE_URL !== 'off'
      ? {
          translation: new ServerTranslationProvider({
            baseUrl: env.VITE_BO_TRANSLATE_URL ?? '',
            headers: () => serverHeaders(opts.auth),
          }),
        }
      : {}),
    // BlueAI through the BlueOffice server (CORE-AI-001): same origin unless VITE_BO_AI_URL names
    // it, `off` = none. The server answers 404 (nothing is sent on) until an administrator
    // enables BlueAI there; the editors then show it as turned off.
    ...(env.VITE_BO_AI_URL !== 'off'
      ? {
          ai: new ServerAiProvider({
            baseUrl: env.VITE_BO_AI_URL ?? '',
            headers: () => serverHeaders(opts.auth),
          }),
        }
      : {}),
    // Add-ins (CORE-ADDIN-001) from the BlueOffice server's catalogue: same origin unless
    // VITE_BO_ADDINS_URL names it, `off` = none. The server answers 404 (no add-ins, no
    // Add-in tab) until an administrator enables `Addins:Enabled`.
    ...(env.VITE_BO_ADDINS_URL !== 'off'
      ? {
          addins: new ServerAddinCatalog({
            baseUrl: env.VITE_BO_ADDINS_URL ?? '',
            headers: () => serverHeaders(opts.auth),
          }),
        }
      : {}),
    // Dictation (CORE-LANG-002): VITE_BO_DICTATION = auto (default: the BlueOffice server when an
    // administrator configured speech to text there, else the browser's recogniser) | browser |
    // server | off; VITE_BO_DICTATION_URL names the server (same origin by default).
    ...((): Pick<Platform, 'dictation'> => {
      const dictation = defaultDictation({
        mode: env.VITE_BO_DICTATION,
        server: {
          baseUrl: env.VITE_BO_DICTATION_URL ?? '',
          headers: () => serverHeaders(opts.auth),
        },
      });
      return dictation ? { dictation } : {};
    })(),
    // Handwriting (CORE-INK-002): VITE_BO_HANDWRITING = auto (default: the BlueOffice server for
    // what an administrator configured there, else the browser's Handwriting Recognition API) |
    // browser | server | off; VITE_BO_HANDWRITING_URL names the server (same origin by default).
    ...((): Pick<Platform, 'handwriting'> => {
      const handwriting = defaultHandwriting({
        mode: env.VITE_BO_HANDWRITING,
        lang: () => document.documentElement.lang || 'en-US',
        server: {
          baseUrl: env.VITE_BO_HANDWRITING_URL ?? '',
          headers: () => serverHeaders(opts.auth),
        },
      });
      return handwriting ? { handwriting } : {};
    })(),
    // Phone remote and online presentation through the BlueOffice server (SLIDE-REMOTE-001): same
    // origin unless VITE_BO_PRESENT_URL names it, `off` = none.
    ...(env.VITE_BO_PRESENT_URL !== 'off'
      ? {
          remoteShow: new ServerRemoteShow({
            baseUrl: env.VITE_BO_PRESENT_URL ?? '',
            headers: () => serverHeaders(opts.auth),
          }),
        }
      : {}),
    displays: new WebDisplays(),
    images: new FetchRemoteImages(),
    // Get & Transform (SHEET-PQ-001): folders from a directory picker; web pages through the
    // BlueOffice server's proxy (same origin unless VITE_BO_WEBDATA_URL names it, `off` = none),
    // which answers 404 until an administrator enables it (docs/deploy/web-data.md).
    dataSources: createBrowserQueryData({
      proxyBaseUrl: env.VITE_BO_WEBDATA_URL === 'off' ? null : (env.VITE_BO_WEBDATA_URL ?? ''),
      headers: () => serverHeaders(opts.auth),
    }),
  };
}
