/**
 * A file opened from a host (BlueDrive, …) through a BlueOffice server
 * session (docs/bohp.md §B): the host token creates the session, the file is
 * downloaded from it, and "save" becomes a session checkpoint (a new host
 * version). Used by the web embed (`/edit`, token via `@blueoffice/editor-sdk`)
 * and by the desktop deep link (`bluedoc://open?host=…&file=…&token=…`).
 */
import type {
  CommentNoticeResult,
  DocumentStorage,
  FileVersion,
  HandwritingProvider,
  MentionCandidate,
  OpenedFile,
  PeopleDirectory,
  Platform,
  ScriptSchedule,
  ScriptSchedules,
  StoredDocument,
  VersionHistory,
} from '@blueoffice/platform';
import {
  AutoHandwritingProvider,
  ServerAddinCatalog,
  ServerAiProvider,
  ServerRemoteShow,
  ServerTranslationProvider,
  appOfXml,
  defaultDictation,
  isTabularFile,
  defaultHandwriting,
  variantOf,
} from '@blueoffice/platform';
import type { SessionMode } from './mode';
import { OfflineError, reach, type OfflineSaves } from './offline';

/** `DocumentStorage.id` / `DocumentRef.provider` of the session file. */
export const HOSTED_STORAGE = 'blueoffice-session';

export type HostedApp = 'doc' | 'sheet' | 'slide';

/** Subset of the server's `SessionInfo` used by the shells. */
export interface HostedSession {
  sessionId: string;
  sessionToken: string;
  mode: 'edit' | 'comment' | 'view';
  file: { id: string; name: string; version?: string };
  user?: { id: string; name: string; avatarUrl?: string | null };
  allowedOrigins: string[];
  autosaveSeconds?: number;
  /** WebSocket relay for live collaboration (docs/bohp.md §C), relative to the server. */
  collab?: { url: string; protocol?: string };
  /** Configured host name (`bluedrive`, a WOPI host, …). */
  host?: string;
  /**
   * What the host allows besides the mode: `download` = save a copy / export (WOPI
   * `DisableExport`), `print` (WOPI `DisablePrint`). Absent: allowed.
   */
  permissions?: { download?: boolean; print?: boolean; rename?: boolean };
  /** Expiry of the host token (WOPI `access_token_ttl`), ISO 8601; null when unknown. */
  accessTokenExpiresAt?: string | null;
  /** WOPI PostMessage towards the host page (CheckFileInfo `PostMessageOrigin`); null/absent: none. */
  postMessage?: import('./wopiPostMessage').WopiPostMessage | null;
}

/** What opens a session: the host's name, its file id and the user's host token. */
export interface HostFileRef {
  host: string;
  fileId: string;
  accessToken: string;
}

export type FetchLike = (
  url: string,
  init?: { method?: string; headers?: Record<string, string>; body?: BodyInit },
) => Promise<{
  ok: boolean;
  status: number;
  json(): Promise<unknown>;
  arrayBuffer(): Promise<ArrayBuffer>;
}>;

export const appForFile = (name: string): HostedApp => {
  const ext = name.toLowerCase().split('.').pop() ?? '';
  // Templates, macro-enabled variants and slide shows (CORE-FMT-001).
  const variant = variantOf(ext);
  if (variant) return variant.app;
  // SYLK, DIF, formatted text and dBASE tables (CORE-FMT-004).
  if (['xlsb', 'xls', 'ods', 'csv'].includes(ext) || isTabularFile(name)) return 'sheet';
  if (['ppt', 'odp'].includes(ext)) return 'slide';
  return 'doc';
};

/**
 * [`appForFile`] looking into the file when its name does not say: an `.xml` file is a
 * Flat OPC document, workbook or presentation, or an XML Spreadsheet 2003 workbook
 * (CORE-FMT-003).
 */
export const appForFileContent = (name: string, bytes: Uint8Array): HostedApp =>
  (name.toLowerCase().endsWith('.xml') ? appOfXml(bytes) : undefined) ?? appForFile(name);

/** `""` (same origin) or an absolute server URL without the trailing slash. */
export const serverBase = (url: string): string => url.trim().replace(/\/+$/, '');

/** Creates the server session from the host token and downloads the file. */
export async function openSession(
  api: string,
  ref: HostFileRef,
  fetchImpl: FetchLike,
): Promise<{ session: HostedSession; file: OpenedFile }> {
  const res = await reach(() =>
    // `?file=` only steers a proxy that spreads files over several api instances (docs/deploy/README.md).
    fetchImpl(`${api}/api/sessions?file=${encodeURIComponent(ref.fileId)}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ host: ref.host, fileId: ref.fileId, token: ref.accessToken }),
    }),
  );
  if (!res.ok) throw new Error(`session.create ${res.status}`);
  const session = (await res.json()) as HostedSession;
  return { session, file: await downloadSession(api, session, fetchImpl) };
}

/**
 * Downloads the file of a session created elsewhere — e.g. by the form POST of a WOPI host page
 * (docs/wopi-bluedrive.md §3).
 */
export async function downloadSession(
  api: string,
  session: HostedSession,
  fetchImpl: FetchLike,
): Promise<OpenedFile> {
  const contents = await fetchImpl(
    `${api}/api/sessions/${encodeURIComponent(session.sessionId)}/contents`,
    {
      headers: { 'x-session-token': session.sessionToken },
    },
  );
  if (!contents.ok) throw new Error(`session.contents ${contents.status}`);
  const bytes = new Uint8Array(await contents.arrayBuffer());
  return { name: session.file.name, bytes };
}

/**
 * Origins allowed to embed the editor (`GET /api/hosting/origins`, the
 * `AllowedOrigins` of the configured hosts), used before the host is known.
 */
export async function fetchAllowedOrigins(api: string, fetchImpl: FetchLike): Promise<string[]> {
  const res = await fetchImpl(`${api}/api/hosting/origins`);
  if (!res.ok) throw new Error(`hosting.origins ${res.status}`);
  const body = (await res.json()) as { origins?: unknown };
  return Array.isArray(body.origins)
    ? body.origins.filter((o): o is string => typeof o === 'string' && o !== '*')
    : [];
}

/** Why a save did not reach the host. */
export type SaveRefusal = 'token-expired' | 'no-access' | 'conflict' | 'failed';

/** The server answered, but nothing was written to the host: the edits exist only here. */
export class SaveRefusedError extends Error {
  constructor(
    readonly reason: SaveRefusal,
    message: string,
  ) {
    super(message);
  }
}

const refusalOf = (status: number, reason: unknown): SaveRefusal =>
  reason === 'token-expired' || reason === 'no-access'
    ? reason
    : status === 401
      ? 'token-expired'
      : status === 403 || status === 404
        ? 'no-access'
        : status === 409
          ? 'conflict'
          : 'failed';

/**
 * Saves bytes as a new host version (`POST …/checkpoint?save=true`); throws
 * {@link OfflineError} when the server cannot be reached and {@link SaveRefusedError} when
 * the host did not take the file (the room answers that with 200 and `outcome: 'failed'`).
 */
export async function checkpoint(
  api: string,
  session: HostedSession,
  bytes: Uint8Array,
  fetchImpl: FetchLike,
): Promise<unknown> {
  const res = await reach(() =>
    fetchImpl(`${api}/api/sessions/${encodeURIComponent(session.sessionId)}/checkpoint?save=true`, {
      method: 'POST',
      headers: {
        'x-session-token': session.sessionToken,
        'content-type': 'application/octet-stream',
      },
      body: bytes as BodyInit,
    }),
  );
  const body = (await res.json().catch(() => null)) as Record<string, unknown> | null;
  if (!res.ok || body?.outcome === 'failed' || body?.outcome === 'conflict') {
    const status = body?.outcome === 'conflict' ? 409 : res.ok ? 0 : res.status;
    const why = typeof body?.message === 'string' ? body.message : '';
    throw new SaveRefusedError(
      refusalOf(status, body?.reason),
      why || `session.save ${res.status}`,
    );
  }
  return body;
}

/** A rename the server refused; `status` 409 = the file is locked elsewhere, 400 = the host refused the name. */
export class RenameError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

/**
 * Renames the session file on the host (`POST …/rename`; WOPI RenameFile). Resolves the final name the host chose;
 * rejects with the host's reason (e.g. the name is taken).
 */
export async function renameSession(
  api: string,
  session: HostedSession,
  name: string,
  fetchImpl: FetchLike,
): Promise<string> {
  const res = await fetchImpl(
    `${api}/api/sessions/${encodeURIComponent(session.sessionId)}/rename`,
    {
      method: 'POST',
      headers: { 'x-session-token': session.sessionToken, 'content-type': 'application/json' },
      body: JSON.stringify({ name }),
    },
  );
  const body = (await res.json().catch(() => ({}))) as { name?: unknown; detail?: unknown };
  if (!res.ok)
    throw new RenameError(
      typeof body.detail === 'string' ? body.detail : `session.rename ${res.status}`,
      res.status,
    );
  return typeof body.name === 'string' ? body.name : name;
}

/**
 * Version history of the session file (docs/bohp.md §B `…/versions`,
 * `…/versions/{v}/contents`, `…/versions/{v}/restore`; CORE-VERSION-001).
 * Restoring needs edit permission; `onRestored` hears the new version (the
 * collaboration room reloads every participant; without one the shell reloads).
 */
export function sessionVersions(
  api: string,
  session: HostedSession,
  mode: SessionMode,
  fetchImpl: FetchLike,
  onRestored?: (version: string) => void,
): VersionHistory {
  const base = `${api}/api/sessions/${encodeURIComponent(session.sessionId)}/versions`;
  const headers = { 'x-session-token': session.sessionToken };
  const str = (v: unknown): string | null => (typeof v === 'string' ? v : null);
  return {
    fileName: session.file.name,
    canRestore: () => mode.editable,
    list: async () => {
      const res = await fetchImpl(base, { headers });
      if (!res.ok) throw new Error(`session.versions ${res.status}`);
      const body = (await res.json()) as { versions?: unknown };
      const list = Array.isArray(body.versions) ? (body.versions as Record<string, unknown>[]) : [];
      return list
        .filter((v) => typeof v.version === 'string')
        .map((v): FileVersion => {
          const by = v.modifiedBy as { id?: unknown; name?: unknown } | null | undefined;
          return {
            version: v.version as string,
            ...(typeof v.size === 'number' ? { size: v.size } : {}),
            modifiedAt: str(v.modifiedAt),
            modifiedBy: by ? { id: str(by.id) ?? '', name: str(by.name) ?? '' } : null,
            note: str(v.note),
          };
        });
    },
    contents: async (version) => {
      const res = await fetchImpl(`${base}/${encodeURIComponent(version)}/contents`, { headers });
      if (!res.ok) throw new Error(`session.versionContents ${res.status}`);
      return new Uint8Array(await res.arrayBuffer());
    },
    restore: async (version) => {
      if (!mode.editable) throw new Error('session.readOnly');
      const res = await fetchImpl(`${base}/${encodeURIComponent(version)}/restore`, {
        method: 'POST',
        headers,
      });
      if (!res.ok) throw new Error(`session.restore ${res.status}`);
      const v = str(
        ((await res.json().catch(() => null)) as { version?: unknown } | null)?.version,
      );
      const restored = v ?? '';
      if (restored) session.file = { ...session.file, version: restored };
      onRestored?.(restored);
      return { version: restored };
    },
  };
}

/**
 * Server schedules of BlueScript runs of the session file (CORE-SCRIPT-002,
 * `GET|POST /api/sessions/{id}/schedules`, `DELETE …/schedules/{sid}`).
 * Creating one needs edit permission; a 400 is a malformed cron expression.
 */
export function sessionScriptSchedules(
  api: string,
  session: HostedSession,
  fetchImpl: FetchLike,
): ScriptSchedules {
  const base = `${api}/api/sessions/${encodeURIComponent(session.sessionId)}/schedules`;
  const headers = { 'x-session-token': session.sessionToken };
  const str = (v: unknown): string | null => (typeof v === 'string' ? v : null);
  const parse = (v: Record<string, unknown>): ScriptSchedule => ({
    id: String(v.id ?? ''),
    name: str(v.name) ?? '',
    cron: str(v.cron) ?? '',
    enabled: v.enabled !== false,
    nextRunAt: str(v.nextRunAt),
    lastRunAt: str(v.lastRunAt),
    lastStatus: str(v.lastStatus),
    lastError: str(v.lastError),
    consecutiveFailures: typeof v.consecutiveFailures === 'number' ? v.consecutiveFailures : 0,
    disabledReason: str(v.disabledReason),
  });
  return {
    list: async () => {
      const res = await fetchImpl(base, { headers });
      if (!res.ok) throw new Error(`session.schedules ${res.status}`);
      const body = (await res.json()) as { schedules?: unknown };
      const list = Array.isArray(body.schedules)
        ? (body.schedules as Record<string, unknown>[])
        : [];
      return list.map(parse);
    },
    create: async (input) => {
      const res = await fetchImpl(base, {
        method: 'POST',
        headers: { ...headers, 'content-type': 'application/json' },
        body: JSON.stringify({ enabled: true, ...input }),
      });
      if (res.status === 400) throw new Error('schedule.invalidCron');
      if (!res.ok) throw new Error(`session.schedule ${res.status}`);
      return parse((await res.json()) as Record<string, unknown>);
    },
    remove: async (id) => {
      const res = await fetchImpl(`${base}/${encodeURIComponent(id)}`, {
        method: 'DELETE',
        headers,
      });
      if (!res.ok && res.status !== 404) throw new Error(`session.unschedule ${res.status}`);
    },
    runs: async (id) => {
      const res = await fetchImpl(`${base}/${encodeURIComponent(id)}/runs`, { headers });
      if (!res.ok) throw new Error(`session.scheduleRuns ${res.status}`);
      const body = (await res.json()) as { runs?: unknown };
      const list = Array.isArray(body.runs) ? (body.runs as Record<string, unknown>[]) : [];
      return list.map((r) => ({
        startedAt: str(r.startedAt) ?? '',
        durationMs: typeof r.durationMs === 'number' ? r.durationMs : 0,
        status: str(r.status) ?? '',
        error: str(r.error),
        logs: str(r.logs),
        version: str(r.version),
      }));
    },
    setEnabled: async (id, enabled) => {
      const res = await fetchImpl(`${base}/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        headers: { ...headers, 'content-type': 'application/json' },
        body: JSON.stringify({ enabled }),
      });
      if (!res.ok) throw new Error(`session.scheduleEnable ${res.status}`);
      return parse((await res.json()) as Record<string, unknown>);
    },
  };
}

/**
 * People to @mention and comment notifications of the session file
 * (docs/bohp.md §A3 `…/people`, `…/mentions`; CORE-COMMENT-001). A failing
 * search offers nobody (the comment is still posted as text).
 */
export function sessionPeople(
  api: string,
  session: HostedSession,
  fetchImpl: FetchLike,
): PeopleDirectory {
  const base = `${api}/api/sessions/${encodeURIComponent(session.sessionId)}`;
  const str = (v: unknown): string | null => (typeof v === 'string' ? v : null);
  return {
    search: async (query) => {
      try {
        const res = await fetchImpl(`${base}/people?q=${encodeURIComponent(query)}&limit=8`, {
          headers: { 'x-session-token': session.sessionToken },
        });
        if (!res.ok) return [];
        const body = (await res.json()) as { people?: unknown };
        const list = Array.isArray(body.people) ? (body.people as Record<string, unknown>[]) : [];
        return list
          .filter((p) => typeof p.id === 'string' && typeof p.name === 'string')
          .map((p): MentionCandidate => ({
            id: p.id as string,
            name: p.name as string,
            email: str(p.email),
            avatarUrl: str(p.avatarUrl),
            source: p.source === 'collaborator' ? 'collaborator' : 'host',
          }));
      } catch {
        return [];
      }
    },
    notify: async (notice) => {
      const res = await fetchImpl(`${base}/mentions`, {
        method: 'POST',
        headers: { 'x-session-token': session.sessionToken, 'content-type': 'application/json' },
        body: JSON.stringify({
          commentId: notice.commentId,
          text: notice.text,
          app: notice.app,
          mentions: notice.mentions.map((m) => ({ id: m.id, name: m.name })),
          ...(notice.assignee
            ? { assignee: { id: notice.assignee.id, name: notice.assignee.name } }
            : {}),
        }),
      });
      if (!res.ok) throw new Error(`session.mentions ${res.status}`);
      const r = (await res.json()) as Partial<CommentNoticeResult>;
      return {
        recipients: typeof r.recipients === 'number' ? r.recipients : 0,
        host: r.host ?? 'none',
        emails: typeof r.emails === 'number' ? r.emails : 0,
      };
    },
  };
}

/** Editor actions reported to the host's audit log (docs/bohp.md §B `…/audit`). */
export type AuditAction = 'print' | 'export' | 'download';

/** Best effort: an audit report never blocks or fails the user's action. */
export async function reportAudit(
  api: string,
  session: HostedSession,
  action: AuditAction,
  detail: string,
  fetchImpl: FetchLike,
): Promise<void> {
  try {
    await fetchImpl(`${api}/api/sessions/${encodeURIComponent(session.sessionId)}/audit`, {
      method: 'POST',
      headers: { 'x-session-token': session.sessionToken, 'content-type': 'application/json' },
      body: JSON.stringify({ action, detail }),
    });
  } catch {
    // Offline: the action itself already happened locally.
  }
}

/** Offline behaviour of a hosted platform (desktop). */
export interface HostedOffline {
  saves: OfflineSaves;
  host: string;
  /** The live connection is down (saves go to the offline cache without trying). */
  isOffline: () => boolean;
  /** A save was kept locally. */
  onSavedOffline?: () => void;
}

/** Bytes of the open file in its own format, from the engine of `app`. */
export async function currentBytes(platform: Platform, app: HostedApp): Promise<Uint8Array> {
  if (app === 'sheet') {
    if (!platform.sheet) throw new Error('engine.noSheet');
    return platform.sheet.save('xlsx', 0);
  }
  return app === 'slide' ? platform.engine.savePptx() : platform.engine.saveDocx();
}

export const savedName = (name: string, app: HostedApp): string => {
  // A variant of the app's type keeps its extension: the engine keeps the variant.
  if (variantOf(name)?.app === app) return name;
  const base = name.replace(/\.[^.]+$/, '');
  return `${base}.${app === 'sheet' ? 'xlsx' : app === 'slide' ? 'pptx' : 'docx'}`;
};

/**
 * Platform for a hosted file: the session file is "opened by the OS", saving
 * in the file's own format goes to the session instead of the disk / a
 * download, and `onSaved` hears about each new version.
 */
export function hostedPlatform(
  base: Platform,
  opts: {
    api: string;
    session: HostedSession;
    file: OpenedFile;
    app: HostedApp;
    mode: SessionMode;
    fetchImpl: FetchLike;
    onSaved?: (result: unknown, bytes: Uint8Array) => void;
    /** `bytes` are on their way to the host. */
    onSaving?: (bytes: Uint8Array) => void;
    /** A save was refused by the server (shown to the host as an SDK `error`). */
    onSaveError?: (e: unknown) => void;
    /** Keep saves locally while the server is unreachable (desktop). */
    offline?: HostedOffline;
    /** A version was restored (CORE-VERSION-001). */
    onRestored?: (version: string) => void;
  },
): Platform {
  const { api, session, file, app, mode, fetchImpl, offline } = opts;
  // Host version the editor content is based on (offline saves sync against it).
  let baseVersion = session.file.version ?? '';
  const keepOffline = async (bytes: Uint8Array): Promise<unknown> => {
    if (!offline) throw new OfflineError(null);
    await offline.saves.put(
      {
        host: offline.host,
        fileId: session.file.id,
        name: file.name,
        baseVersion,
        savedAt: Date.now(),
      },
      bytes,
    );
    offline.onSavedOffline?.();
    return { outcome: 'offline' };
  };
  const saveVersion = async (bytes: Uint8Array): Promise<unknown> => {
    // The mode can change during the session (edit permission revoked).
    if (!mode.editable) throw new Error('session.readOnly');
    if (offline?.isOffline()) return keepOffline(bytes);
    opts.onSaving?.(bytes);
    let result: unknown;
    try {
      result = await checkpoint(api, session, bytes, fetchImpl);
    } catch (e) {
      if (e instanceof OfflineError && offline) return keepOffline(bytes);
      opts.onSaveError?.(e);
      throw e;
    }
    const v = (result as { version?: unknown } | null)?.version;
    if (typeof v === 'string') baseVersion = v;
    opts.onSaved?.(result, bytes);
    return result;
  };
  const audit = (action: AuditAction, detail: string) =>
    void reportAudit(api, session, action, detail, fetchImpl);
  const save = async (bytes: Uint8Array): Promise<string | null> => {
    await saveVersion(bytes);
    return savedName(file.name, app);
  };
  // The host may forbid copies leaving it and printing (e.g. a mail sensitivity label).
  const canExport = session.permissions?.download !== false;
  const canPrint = session.permissions?.print !== false;
  const ownExt = savedName(file.name, app).split('.').pop() ?? '';
  const ownName = savedName(file.name, app);
  const version = (r: unknown): string | undefined => {
    const v = (r as { version?: unknown } | null)?.version;
    return typeof v === 'string' ? v : undefined;
  };
  const stored = (bytes: Uint8Array, v: string | undefined): StoredDocument => ({
    ref: { provider: HOSTED_STORAGE, id: session.file.id, name: ownName },
    bytes,
    ...(v ? { version: v } : {}),
    permissions: { edit: mode.editable, download: true, share: false },
  });
  // The editors save through `storage` (Ctrl+S, Lưu): the session file goes back to the host.
  const storage: DocumentStorage = {
    id: HOSTED_STORAGE,
    open: (ref) => base.storage.open(ref),
    save: async (doc, bytes) =>
      doc.ref.provider === HOSTED_STORAGE || doc.ref.name === ownName
        ? stored(bytes, version(await saveVersion(bytes)))
        : base.storage.save(doc, bytes),
    saveAs: async (name, bytes) => {
      if (name === ownName) return stored(bytes, version(await saveVersion(bytes)));
      if (!canExport) throw new Error('session.exportDisabled');
      return base.storage.saveAs(name, bytes);
    },
  };
  return {
    ...base,
    storage,
    versions: sessionVersions(api, session, mode, fetchImpl, opts.onRestored),
    people: sessionPeople(api, session, fetchImpl),
    // Translation through the session's server (CORE-LANG-001; unavailable unless configured there).
    translation: new ServerTranslationProvider({
      baseUrl: api,
      session: session.sessionId,
      headers: () => ({ 'x-session-token': session.sessionToken }),
      fetch: (url, init) => fetchImpl(url, init),
    }),
    // BlueAI through the session's server (CORE-AI-001; off unless enabled there).
    ai: new ServerAiProvider({
      baseUrl: api,
      session: session.sessionId,
      headers: () => ({ 'x-session-token': session.sessionToken }),
      fetch: (url, init) => fetchImpl(url, init),
    }),
    // Add-ins of the session's server catalogue (CORE-ADDIN-001; none unless enabled there).
    addins: new ServerAddinCatalog({
      baseUrl: api,
      session: session.sessionId,
      headers: () => ({ 'x-session-token': session.sessionToken }),
      fetch: (url, init) => fetchImpl(url, init),
    }),
    // Dictation through the session's server when configured there, else the base platform's
    // (CORE-LANG-002).
    ...((): Pick<Platform, 'dictation'> => {
      const dictation =
        defaultDictation({
          mode: 'server',
          server: {
            baseUrl: api,
            session: session.sessionId,
            headers: () => ({ 'x-session-token': session.sessionToken }),
          },
        }) ?? base.dictation;
      return dictation ? { dictation } : {};
    })(),
    // Handwriting through the session's server when configured there, the base platform's
    // recogniser for the rest (CORE-INK-002).
    ...((): Pick<Platform, 'handwriting'> => {
      const server = defaultHandwriting({
        mode: 'server',
        server: {
          baseUrl: api,
          session: session.sessionId,
          headers: () => ({ 'x-session-token': session.sessionToken }),
          fetch: (url, init) => fetchImpl(url, init),
        },
      });
      const list = [server, base.handwriting].filter((p): p is HandwritingProvider => !!p);
      const handwriting = list.length > 1 ? new AutoHandwritingProvider(list) : list[0];
      return handwriting ? { handwriting } : {};
    })(),
    ...(mode.editable ? { scriptSchedules: sessionScriptSchedules(api, session, fetchImpl) } : {}),
    // Phone remote and online presentation with the session's secret (SLIDE-REMOTE-001).
    remoteShow: new ServerRemoteShow({
      baseUrl: api,
      session: session.sessionId,
      headers: () => ({ 'x-session-token': session.sessionToken }),
    }),
    files: {
      openFile: base.files.openFile.bind(base.files),
      // Same-format saves go back to the host; other formats (PDF, CSV) go to the disk.
      saveFile: async (bytes, name, mime) => {
        if (name.toLowerCase().endsWith(`.${ownExt}`)) return save(bytes);
        if (!canExport) throw new Error('session.exportDisabled');
        const saved = await base.files.saveFile(bytes, name, mime);
        // Exports leave the host: the host's audit log hears about them (prompt §6A.6).
        if (saved !== null) audit('export', name.split('.').pop()?.toLowerCase() ?? '');
        return saved;
      },
    },
    print: {
      printPdf: async (pdf, title) => {
        if (!canPrint) throw new Error('session.printDisabled');
        await base.print.printPdf(pdf, title);
        audit('print', title);
      },
    },
    // Class instances: copy the methods explicitly (a spread only copies own fields).
    shell: {
      recentFiles: base.shell.recentFiles.bind(base.shell),
      addRecentFile: base.shell.addRecentFile.bind(base.shell),
      ...(base.shell.onOpenLink ? { onOpenLink: base.shell.onOpenLink.bind(base.shell) } : {}),
      onOpenRequest: (handler) => {
        queueMicrotask(() => handler(file));
        return () => {};
      },
    },
  };
}

export type HostCommand = 'save' | 'print' | 'export-pdf' | 'close';

/** Answers host commands (`save`, `print`, `export-pdf`, `close`). */
export function commandHandler(
  platform: Platform,
  app: HostedApp,
  name: string,
): (cmd: HostCommand) => Promise<unknown> {
  return async (cmd) => {
    const pdf = () =>
      app === 'sheet' && platform.sheet ? platform.sheet.exportPdf() : platform.engine.exportPdf();
    switch (cmd) {
      case 'save':
        await platform.files.saveFile(await currentBytes(platform, app), savedName(name, app), '');
        return { saved: true };
      case 'print':
        await platform.print.printPdf(await pdf(), name);
        return null;
      case 'export-pdf':
        await platform.files.saveFile(
          await pdf(),
          name.replace(/\.[^.]+$/, '') + '.pdf',
          'application/pdf',
        );
        return null;
      case 'close':
        return null;
    }
  };
}
