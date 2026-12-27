import { BlueEditor } from '@blueoffice/editor';
import { connectHost, type EditorEvent, type InitPayload } from '@blueoffice/editor-sdk';
import {
  HostedBanner,
  HostedChrome,
  HostedClosed,
  OfflineError,
  OfflineSaves,
  appForFile,
  fetchAllowedOrigins,
  hostedText,
  joinWindowSession,
  offlinePlatform,
  openHosted,
  serverBase,
  wantsChrome,
  keepHostToken,
  hostReadyWatch,
  wopiMessenger,
  type TokenKeeper,
  RenameError,
  SaveRefusedError,
  type DirtyState,
  type HostedEditor,
  type FetchLike,
  type HostedApp,
  type HostedSession,
} from '@blueoffice/hosted';
import {
  OidcSession,
  WINDOW_PARAM,
  fetchLauncherTiles,
  sendFeedback,
  type Platform,
} from '@blueoffice/platform';
import {
  AUTH_CALLBACK_PATH,
  BffSession,
  createWebAuth,
  createWebPlatform,
  fetchOrganizationPolicy,
  registerServiceWorker,
} from '@blueoffice/platform/web';
import { BlueSheetEditor } from '@blueoffice/sheet-editor';
import { BlueSlideEditor, RemotePage, WatchView } from '@blueoffice/slide-editor';
import { LocalStorageProvider } from '@blueoffice/storage-providers';
import { setRibbonDefaults, type ThemeSetting } from '@blueoffice/ui';
import { createI18n } from '@blueoffice/i18n';
import { StrictMode, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { AccountChip, authText } from './Account';
import { presentRoute, resolveRoute, type AppId } from './routes';

// The web app is only a shell: it builds the WebPlatform and embeds the editor.
const base = import.meta.env.BASE_URL;
const api = serverBase((import.meta.env.VITE_API_BASE as string | undefined) ?? '');
const fetchImpl = window.fetch.bind(window) as FetchLike;
const params = new URLSearchParams(window.location.search);
// English by default, like the desktop apps. `?lang=` (a link, or the WOPI host's `ui=`) wins
// for this page; otherwise the person's own choice (BlueDoc › View › Language) is remembered.
const LANGUAGE_KEY = 'blueoffice.language';
const asLanguage = (v: string | null | undefined): 'vi-VN' | 'en-US' | null =>
  v === 'vi-VN' || v === 'en-US' ? v : null;
const storedLanguage = (): string | null => {
  try {
    return window.localStorage.getItem(LANGUAGE_KEY);
  } catch {
    return null;
  }
};
let language: 'vi-VN' | 'en-US' =
  asLanguage(params.get('lang')) ?? asLanguage(storedLanguage()) ?? 'en-US';
document.documentElement.lang = language === 'vi-VN' ? 'vi' : 'en';
// The web apps look like the online office apps: a light title bar and tab strip, the
// simplified one-row ribbon (until the person picks another layout) and no rulers.
// `blueoffice.webLayout = classic` keeps the desktop-like look (the E2E specs use it).
const onlineLook = ((): boolean => {
  try {
    return window.localStorage.getItem('blueoffice.webLayout') !== 'classic';
  } catch {
    return true;
  }
})();
if (onlineLook) {
  document.documentElement.dataset.chrome = 'light';
  setRibbonDefaults({ simplified: true });
}
function rememberLanguage(l: 'vi-VN' | 'en-US'): void {
  document.documentElement.lang = l === 'vi-VN' ? 'vi' : 'en';
  try {
    window.localStorage.setItem(LANGUAGE_KEY, l);
  } catch {
    // Private mode: the choice lasts for this page only.
  }
}
const root = createRoot(document.getElementById('root')!);
const relPath = window.location.pathname.replace(base, '/');
const isEmbed = relPath.startsWith('/edit');

// PWA: the app shell, the WASM engine and the fonts stay available offline (`src/sw.ts`).
if (import.meta.env.PROD) void registerServiceWorker(`${base}sw.js`, base);

function Editor({
  app,
  platform,
  theme,
}: {
  app: AppId;
  platform: Platform;
  theme?: ThemeSetting;
}) {
  return app === 'sheet' ? (
    <BlueSheetEditor
      platform={platform}
      language={language}
      onLanguageChange={rememberLanguage}
      {...(theme ? { theme } : {})}
    />
  ) : app === 'slide' ? (
    <BlueSlideEditor
      platform={platform}
      language={language}
      audience={params.get('audience') ?? undefined}
      onLanguageChange={rememberLanguage}
      {...(theme ? { theme } : {})}
    />
  ) : (
    <BlueEditor
      platform={platform}
      app={app}
      language={language}
      ruler={!onlineLook}
      onLanguageChange={rememberLanguage}
      {...(theme ? { theme } : {})}
      sampleUrl={`${base}samples/phase1-sample.docx`}
    />
  );
}

/** One-line notice over the editor (offline saves and syncs of host files, sign-in errors). */
function Notice({ text }: { text: string }) {
  return (
    <div
      data-testid="hosted-notice"
      role="status"
      style={{
        position: 'fixed',
        bottom: 30,
        left: '50%',
        transform: 'translateX(-50%)',
        zIndex: 1000,
        maxWidth: 'calc(100vw - 32px)',
        padding: '4px 12px',
        borderRadius: 6,
        background: '#e0f2fe',
        color: '#0c4a6e',
        font: '500 13px/20px system-ui, sans-serif',
        boxShadow: '0 1px 4px rgba(0,0,0,.2)',
      }}
    >
      {text}
    </div>
  );
}

const APP_NAMES: Record<HostedApp, string> = {
  doc: 'BlueDoc',
  sheet: 'BlueSheet',
  slide: 'BlueSlide',
};

/** Editor below the host chrome (embed). */
function Framed({
  init,
  app,
  fileName,
  dirty,
  onClose,
  children,
}: {
  init: InitPayload;
  app: HostedApp;
  fileName: string;
  dirty?: DirtyState;
  onClose: (reason: 'close' | 'back') => void;
  children: ReactNode;
}) {
  const ui = init.ui ?? {};
  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
      {wantsChrome(ui) && (
        <HostedChrome
          ui={ui}
          appName={APP_NAMES[app]}
          fileName={fileName}
          {...(dirty ? { dirty } : {})}
          language={language}
          theme={init.theme ?? 'auto'}
          onBack={() => onClose('back')}
          onShare={() => events?.('share-requested', { fileId: init.fileId })}
          onClose={() => onClose('close')}
        />
      )}
      <div style={{ flex: 1, minHeight: 0 }}>{children}</div>
    </div>
  );
}

let events: ((e: EditorEvent, payload?: unknown) => void) | null = null;

/**
 * Hosted in an iframe (BlueDrive, …, prompt §6A.2): the token arrives via
 * postMessage, the file comes from the server session, saves become host
 * versions and the session's collaboration room is joined
 * (`@blueoffice/hosted`). Theme, host chrome (brand, Back / Share / Close)
 * and the requested mode come from the host's `BlueOffice.open` options;
 * saving while offline keeps a local copy (IndexedDB) that is synced through
 * `…/sync` the next time the file is opened.
 */
async function embed(platform: Platform): Promise<void> {
  // Hosts allowed to embed: fixed at build time, or the server's configured hosts.
  const built = String(import.meta.env.VITE_EMBED_ORIGINS ?? '')
    .split(',')
    .map((o) => o.trim())
    .filter(Boolean);
  const allowedOrigins = built.length
    ? built
    : await fetchAllowedOrigins(api, fetchImpl).catch(() => []);
  const conn = connectHost({
    parent: window.parent,
    self: window as unknown as Parameters<typeof connectHost>[0]['self'],
    allowedOrigins,
  });
  events = (e, payload) => conn.emit(e, payload);
  const fail = (code: string, e: unknown) =>
    conn.emit('error', { code, message: e instanceof Error ? e.message : String(e) });
  let notice: string | undefined;
  let content: ReactNode = null;
  const render = () =>
    root.render(
      <StrictMode>
        {notice ? <Notice text={notice} /> : null}
        {content}
      </StrictMode>,
    );
  const say = (text: string | undefined) => {
    notice = text;
    render();
  };
  const init = await conn.ready;
  if (init.lang === 'en-US' || init.lang === 'vi-VN') language = init.lang;
  const theme = init.theme ?? 'auto';
  const saves = new OfflineSaves(platform.offline);
  let closed = false;
  const showClosed = (reason: 'close' | 'back' | 'command', saved: boolean) => {
    closed = true;
    notice = undefined;
    content = <HostedClosed language={language} theme={theme} />;
    render();
    conn.emit('closed', { reason, saved });
    return { saved };
  };
  try {
    let synced: string | undefined;
    const h = await openHosted({
      platform,
      language,
      api,
      base: api || window.location.href,
      ref: init,
      requestedMode: init.mode,
      fetchImpl,
      offline: saves,
      onSaved: (r) => conn.emit('saved', r),
      onSaveError: (e) => fail('save-failed', e),
      onSavedOffline: () => say(hostedText(language, 'savedOffline')),
      onOfflineSync: (r) => {
        synced =
          r.outcome === 'saved'
            ? hostedText(language, 'syncedOffline', { version: r.version ?? '' })
            : hostedText(language, 'conflictCopy', { name: r.conflictCopy?.name ?? '' });
        conn.emit('saved', { ...r, offline: true });
      },
      onCollaborators: (c) => conn.emit('collaborators-changed', c),
      onEnded: (r) => {
        // After a restore the host content is authoritative: start over.
        if (r === 'reload') window.location.reload();
        else if (r === 'revoked' || r === 'expired') fail(r, `session.${r}`);
      },
    });
    h.dirty.subscribe((dirty) => conn.emit('dirty', { dirty }));
    const close = async (reason: 'close' | 'back' | 'command') => {
      if (closed) return { saved: false };
      const { saved } = await h.close();
      return showClosed(reason, saved);
    };
    conn.onCommand((cmd) => (cmd === 'close' ? close('command') : h.command(cmd)));
    content = (
      <Framed
        init={init}
        app={h.app}
        fileName={h.file.name}
        dirty={h.dirty}
        onClose={(r) => void close(r)}
      >
        <HostedBanner mode={h.mode} status={h.status} language={language} file={h} />
        <Editor app={h.app} platform={h.platform} theme={theme} />
      </Framed>
    );
    say(synced);
    conn.emit('ready', { mode: h.mode.value });
  } catch (e: unknown) {
    // No server: edit the last downloaded version (or the pending offline save).
    const copy = e instanceof OfflineError ? await saves.getCopy(init.host, init.fileId) : null;
    if (!copy) return fail('open-failed', e);
    const p = offlinePlatform(platform, saves, copy, () =>
      say(hostedText(language, 'savedOffline')),
    );
    conn.onCommand(async (cmd) => {
      if (cmd === 'close') return closed ? { saved: false } : showClosed('command', false);
      throw new Error(`session.offline (${cmd})`);
    });
    const app = appForFile(copy.meta.name);
    content = (
      <Framed
        init={init}
        app={app}
        fileName={copy.meta.name}
        onClose={(r) => void showClosed(r, false)}
      >
        <Editor app={app} platform={p} theme={theme} />
      </Framed>
    );
    say(hostedText(language, 'offlineCopy'));
    conn.emit('ready', { mode: 'edit', offline: true });
  }
}

/** Key under which the WOPI form-POST page leaves the BlueOffice session (docs/wopi-bluedrive.md §3). */
const WOPI_SESSION_KEY = 'blueoffice.wopi.session';

/**
 * Editor opened by a WOPI host page: the host POSTed its token to the server, which created the
 * session and left it in `sessionStorage`. This page only passes on a renewed token (see
 * `keepHostToken`) and never stores one. No SDK
 * handshake: a WOPI host does not speak `@blueoffice/editor-sdk`.
 */
async function wopiEmbed(platform: Platform): Promise<void> {
  const say = (text: string) => root.render(<Notice text={text} />);
  const raw = window.sessionStorage.getItem(WOPI_SESSION_KEY);
  const session = raw ? (JSON.parse(raw) as HostedSession) : null;
  if (!session?.sessionId) {
    say(hostedText(language, 'wopiNoSession'));
    return;
  }
  const hostReady = hostReadyWatch(window);
  let tokens: TokenKeeper | null = null;
  try {
    const h: HostedEditor = await openHosted({
      platform,
      language,
      api,
      base: api || window.location.href,
      onSaveError: (e) => {
        if (e instanceof SaveRefusedError && e.reason === 'token-expired') tokens?.ask();
      },
      ref: { host: session.host ?? 'wopi', fileId: session.file.id, accessToken: '' },
      session,
      fetchImpl,
      onEnded: (r) => {
        if (r === 'reload') window.location.reload();
        // Edits that were not saved stay on the screen: the banner offers a copy of them.
        else if ((r === 'revoked' || r === 'expired') && !h.dirty.dirty)
          say(hostedText(language, 'wopiEnded'));
      },
    });
    // WOPI PostMessage (CheckFileInfo PostMessageOrigin): loaded, Close, Share, Versions, rename, first edit.
    const pm = session.postMessage ?? null;
    const host = pm
      ? wopiMessenger(pm, window.parent, window, Date.now, hostReady(pm.origin))
      : null;
    // A document open for longer than the host token lives gets a new one without a reload.
    if (host) {
      tokens = keepHostToken({
        api,
        session,
        messenger: host,
        fetchImpl,
        // The save the old token was refused for.
        onRenewed: () => {
          if (h.status.value.refused === 'token-expired') void h.command('save').catch(() => {});
        },
      });
      h.client?.on('control', (m) => {
        if (m.type === 'save-error' && m.reason === 'token-expired') tokens?.ask();
      });
    }
    const chrome = {
      showClose: !!pm?.close,
      showShare: !!pm?.sharing,
      showVersions: !!pm?.versions,
      showRename: !!h.rename,
    };
    const rename = h.rename;
    const show = (name: string) => {
      document.title = `${name} – ${APP_NAMES[h.app]}`;
      root.render(
        <StrictMode>
          <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
            {wantsChrome(chrome) && (
              <HostedChrome
                ui={chrome}
                appName={APP_NAMES[h.app]}
                fileName={name}
                dirty={h.dirty}
                language={language}
                theme="auto"
                onClose={() => void h.close().finally(() => host?.send('UI_Close'))}
                onShare={() => host?.send('UI_Sharing')}
                onVersions={() => host?.send('UI_FileVersions')}
                {...(rename
                  ? {
                      onRename: async (next: string) => {
                        const final = await rename(next).catch((e: unknown) => {
                          // 409: another application holds the file's lock; 400 keeps the host's reason.
                          throw e instanceof RenameError && e.status === 409
                            ? new Error(hostedText(language, 'renameLocked'))
                            : e;
                        });
                        host?.send('File_Rename', { NewName: final });
                        show(final);
                      },
                    }
                  : {})}
              />
            )}
            <HostedBanner mode={h.mode} status={h.status} language={language} file={h} />
            <div style={{ flex: 1, minHeight: 0 }}>
              <Editor app={h.app} platform={h.platform} />
            </div>
          </div>
        </StrictMode>,
      );
    };
    show(h.file.name);
    host?.send('App_LoadingStatus', { DocumentLoadedTime: Date.now() });
    if (host && pm?.editNotification) {
      const stop = h.dirty.subscribe((d) => {
        if (!d) return;
        host.send('Edit_Notification');
        stop();
      });
    }
    // Unsaved edits are saved when the host page closes the frame or the tab.
    window.addEventListener('pagehide', () => void h.close());
  } catch (e: unknown) {
    say(
      hostedText(language, 'wopiOpenFailed', {
        message: e instanceof Error ? e.message : String(e),
      }),
    );
  }
}

/** Standalone web app: local files, optional OIDC sign-in (server `Auth:WebClient`). */
async function standalone(): Promise<void> {
  const auth: OidcSession | BffSession | null = await createWebAuth({ api, base }).catch(
    () => null,
  );
  let notice: string | undefined;
  // BlueID through the server (BFF): a failed sign-in comes back as ?signin_error=.
  const signinError = params.get('signin_error');
  if (auth instanceof BffSession && signinError) {
    notice = authText(language, 'signInFailed', { message: signinError });
  }
  if (auth instanceof OidcSession && relPath === `/${AUTH_CALLBACK_PATH}`) {
    try {
      const back = await auth.handleRedirect(window.location.href);
      window.history.replaceState(null, '', back.startsWith('/') ? back : base);
    } catch (e) {
      notice = authText(language, 'signInFailed', {
        message: e instanceof Error ? e.message : String(e),
      });
      window.history.replaceState(null, '', `${base}doc`);
    }
  }
  // An expired token is refreshed (or the session dropped) before the editor starts.
  await auth?.getAccessToken().catch(() => null);
  const { app, redirect } = resolveRoute(window.location.pathname, base);
  if (redirect) {
    // Old routes (/write, /docs, /sheets, /slides) keep working.
    window.history.replaceState(null, '', redirect + window.location.search + window.location.hash);
  }
  // The product's display name until the editor names its document (ADR-0006).
  document.title = createI18n(language).t(`appTitle.${app}`);
  // The organization's policy (BlueAdmin): signing, BlueScript, time-stamping authority.
  const policy = await fetchOrganizationPolicy(api, auth);
  let platform = createWebPlatform({
    storage: (files) => new LocalStorageProvider(files),
    ...(auth ? { auth } : {}),
    ...(policy ? { policy } : {}),
  });
  // A window of View › New Window: the same document, edits shared with the other window.
  const windowId = params.get(WINDOW_PARAM);
  if (windowId) {
    const w = await joinWindowSession({ platform, app, id: windowId }).catch(() => null);
    if (w) platform = w.platform;
  }
  // File › Close: the app without a document, as it starts.
  const shown = platform.window;
  shown.closeDocument = async () => {
    // Answered already: the browser does not ask again.
    shown.leave?.handOver();
    window.location.assign(window.location.pathname);
  };
  root.render(
    <StrictMode>
      {notice ? <Notice text={notice} /> : null}
      {auth ? (
        <AccountChip
          auth={auth}
          language={language}
          returnTo={window.location.pathname + window.location.search}
          feedback={{
            area: app,
            platform: 'web',
            send: (body) => sendFeedback(api, auth, body),
          }}
          apps={{ load: () => fetchLauncherTiles(api, auth) }}
        />
      ) : null}
      <Editor app={app} platform={platform} />
    </StrictMode>,
  );
}

/**
 * The phone remote and the online presentation viewer (SLIDE-REMOTE-001): no sign-in, the
 * token in the link is all they have (`docs/deploy/security.md`).
 */
function present(route: { kind: 'remote' | 'watch'; token: string }): void {
  const options = { baseUrl: api };
  // Vietnamese unless the link asks for English (?lang=en-US), like the editors.
  const lang = language;
  document.documentElement.lang = lang;
  root.render(
    <StrictMode>
      {route.kind === 'remote' ? (
        <RemotePage token={route.token} options={options} language={lang} />
      ) : (
        <WatchView
          platform={createWebPlatform({ storage: (files) => new LocalStorageProvider(files) })}
          token={route.token}
          options={options}
          language={lang}
        />
      )}
    </StrictMode>,
  );
}

const presenting = presentRoute(window.location.pathname, base);
if (presenting) {
  present(presenting);
} else if (isEmbed && params.get('wopi') === '1') {
  void wopiEmbed(createWebPlatform({ storage: (files) => new LocalStorageProvider(files) }));
} else if (isEmbed) {
  void embed(createWebPlatform({ storage: (files) => new LocalStorageProvider(files) }));
} else {
  void standalone();
}
