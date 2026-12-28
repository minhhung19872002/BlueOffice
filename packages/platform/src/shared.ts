/** Implementations shared by web and desktop. */
import { variantMime } from './fileVariants';
import { FileSaveError, pathName } from './saveTarget';
import type {
  AuthSession,
  DocumentRef,
  DocumentStorage,
  FileAccess,
  MessageBus,
  OfflineCache,
  OpenedFile,
  PreferenceStore,
  RecentFile,
  StoredDocument,
  UpdateStatus,
  UserInfo,
} from './types';

/** i18n key (`updates.*`) and parameters describing an update check result. */
export function updateNotice(s: UpdateStatus): { key: string; params: Record<string, string> } {
  switch (s.state) {
    case 'available':
      return { key: 'updates.available', params: { version: s.version, current: s.current } };
    case 'upToDate':
      return { key: 'updates.upToDate', params: { current: s.current } };
    case 'failed':
      return { key: 'updates.failed', params: { message: s.message } };
    case 'notConfigured':
      return { key: 'updates.notConfigured', params: {} };
    default:
      return { key: 'updates.disabled', params: {} };
  }
}

/** Automatic check at start-up: at most once per `intervalMs` (default one day). */
export function shouldCheckForUpdates(
  lastCheck: number | null,
  now: number,
  intervalMs = 24 * 60 * 60 * 1000,
): boolean {
  if (lastCheck === null || !Number.isFinite(lastCheck)) return true;
  // A clock set back also allows a check.
  return now - lastCheck >= intervalMs || now < lastCheck;
}

/**
 * Preferences in the web view's local storage (web and desktop: the desktop web view keeps
 * its own profile). Blocked storage (private window, sandboxed frame) reads as empty.
 */
export class LocalPreferences implements PreferenceStore {
  private store(): Storage | null {
    try {
      return globalThis.localStorage ?? null;
    } catch {
      return null;
    }
  }
  getItem(key: string): string | null {
    try {
      return this.store()?.getItem(key) ?? null;
    } catch {
      return null;
    }
  }
  setItem(key: string, value: string): void {
    try {
      this.store()?.setItem(key, value);
    } catch {
      // Full or blocked: the preference only lasts for this session.
    }
  }
}

export { BrowserClipboard } from './clipboard';

/** Phase 1: anonymous session. OIDC (redirect / PKCE + deep link) arrives in Phase 6. */
export class AnonymousSession implements AuthSession {
  readonly user: UserInfo | null = null;
  async getAccessToken(): Promise<string | null> {
    return null;
  }
  async signIn(): Promise<void> {
    throw new Error('auth.notAvailable');
  }
  async signOut(): Promise<void> {}
}

/** Tiny IndexedDB key/value store (falls back to memory when IndexedDB is missing). */
export class IndexedDbCache implements OfflineCache {
  private memory = new Map<string, Uint8Array>();
  private db: Promise<IDBDatabase> | null = null;

  constructor(private readonly dbName = 'blueoffice-offline') {}

  private open(): Promise<IDBDatabase> | null {
    if (typeof indexedDB === 'undefined') return null;
    this.db ??= new Promise((resolve, reject) => {
      const req = indexedDB.open(this.dbName, 1);
      req.onupgradeneeded = () => req.result.createObjectStore('kv');
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
    return this.db;
  }

  private async tx<T>(mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest<T>) {
    const db = await this.open();
    if (!db) return null;
    return new Promise<T>((resolve, reject) => {
      const tx = db.transaction('kv', mode);
      const req = f(tx.objectStore('kv'));
      // Written only once the transaction is through: a full disk can end it after the request.
      if (mode === 'readwrite') tx.oncomplete = () => resolve(req.result);
      else req.onsuccess = () => resolve(req.result);
      tx.onabort = () => reject(tx.error ?? req.error);
      req.onerror = () => reject(req.error);
    });
  }

  async get(key: string): Promise<Uint8Array | null> {
    if (!this.open()) return this.memory.get(key) ?? null;
    const v = await this.tx<Uint8Array | undefined>('readonly', (s) => s.get(key));
    return v ?? null;
  }
  async put(key: string, value: Uint8Array): Promise<void> {
    if (!this.open()) {
      this.memory.set(key, value);
      return;
    }
    await this.tx('readwrite', (s) => s.put(value, key));
  }
  async delete(key: string): Promise<void> {
    if (!this.open()) {
      this.memory.delete(key);
      return;
    }
    await this.tx('readwrite', (s) => s.delete(key));
  }
}

/** Recent files kept in localStorage (per origin / per desktop install). */
export class LocalRecentFiles {
  constructor(private readonly key = 'blueoffice.recent') {}
  list(): RecentFile[] {
    try {
      const raw = globalThis.localStorage?.getItem(this.key);
      return raw ? (JSON.parse(raw) as RecentFile[]) : [];
    } catch {
      return [];
    }
  }
  add(file: RecentFile): void {
    const next = [file, ...this.list().filter((f) => f.path !== file.path)].slice(0, 50);
    try {
      globalThis.localStorage?.setItem(this.key, JSON.stringify(next));
    } catch {
      /* storage unavailable: ignore */
    }
  }
}

/**
 * Placeholder storage used until the host injects a real provider
 * (e.g. `LocalStorageProvider` from `@blueoffice/storage-providers`).
 */
export class FileAccessStorage implements DocumentStorage {
  readonly id = 'local';
  constructor(
    private readonly files: FileAccess,
    private readonly accept: string[] = [
      '.docx',
      '.docm',
      '.dotx',
      '.dotm',
      '.doc',
      '.odt',
      '.txt',
      '.md',
      // Web pages and Flat OPC (CORE-FMT-003).
      '.html',
      '.htm',
      '.mht',
      '.mhtml',
      '.xml',
    ],
  ) {}
  async open(_ref?: DocumentRef): Promise<StoredDocument | null> {
    const f = await this.files.openFile(this.accept);
    return f ? this.stored(f.path ?? f.name, f.name, f.bytes) : null;
  }
  adopt(file: OpenedFile): StoredDocument | null {
    return file.path ? this.stored(file.path, file.name, file.bytes) : null;
  }
  private stored(id: string, name: string, bytes: Uint8Array): StoredDocument {
    return {
      ref: { provider: this.id, id, name },
      bytes,
      permissions: { edit: true, download: true, share: false },
    };
  }
  async save(doc: StoredDocument, bytes: Uint8Array): Promise<StoredDocument> {
    // Over the open file where the host can write there, else through the file dialog.
    if (this.files.replaceFile && /[\\/]/.test(doc.ref.id)) {
      const r = await this.files.replaceFile(doc.ref.id, bytes);
      if (r === 'changed' || r === 'failed') throw new FileSaveError(r);
      return { ...doc, bytes, inPlace: r === 'inPlace' ? true : undefined };
    }
    const saved = await this.saveAs(doc.ref.name, bytes);
    if (!saved) throw new FileSaveError('cancelled');
    return saved;
  }
  async saveAs(name: string, bytes: Uint8Array): Promise<StoredDocument | null> {
    const saved = await this.files.saveFile(bytes, name, mimeFor(name));
    if (!saved) return null;
    // The user may have typed another name in the dialog.
    return this.stored(saved, /[\\/]/.test(saved) ? pathName(saved) : name, bytes);
  }
}

export function mimeFor(name: string): string {
  const ext = name.toLowerCase().split('.').pop();
  // Documents, templates, macro-enabled variants, slide shows, theme files (CORE-FMT-001).
  const variant = variantMime(name);
  if (variant) return variant;
  switch (ext) {
    case 'pdf':
      return 'application/pdf';
    case 'png':
      return 'image/png';
    // OpenDocument (ODF 1.3 Part 2, §3.3), the organization's default format.
    case 'odt':
      return 'application/vnd.oasis.opendocument.text';
    case 'ods':
      return 'application/vnd.oasis.opendocument.spreadsheet';
    case 'odp':
      return 'application/vnd.oasis.opendocument.presentation';
    default:
      return 'application/octet-stream';
  }
}

/** Window channel over `BroadcastChannel` (same-origin windows and tabs). */
export class BroadcastBus implements MessageBus {
  private readonly ch: BroadcastChannel;
  constructor(name: string) {
    this.ch = new BroadcastChannel(`blueoffice:${name}`);
  }
  post(msg: unknown): void {
    this.ch.postMessage(msg);
  }
  onMessage(handler: (msg: unknown) => void): () => void {
    const f = (e: MessageEvent) => handler(e.data);
    this.ch.addEventListener('message', f);
    return () => this.ch.removeEventListener('message', f);
  }
  close(): void {
    this.ch.close();
  }
}
