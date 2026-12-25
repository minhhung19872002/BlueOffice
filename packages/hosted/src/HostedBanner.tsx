/**
 * Thin notice above the editor of a hosted file: view mode (opened read-only
 * or edit permission revoked mid-session), revoked access, offline /
 * reconnecting, a save the host refused. Edits that exist only in this window can be
 * downloaded from here. Nothing is shown while editing online.
 */
import { resources, type Language } from '@blueoffice/i18n';
import { useCallback, useEffect, useState, useSyncExternalStore, type CSSProperties } from 'react';
import type { DirtyState } from './dirty';
import type { HostedStatus, SessionMode, SessionModeValue } from './mode';

type HostedKey = keyof (typeof resources)['vi-VN']['translation']['hosted'];

/** `hosted.*` string (no React context needed: the banner sits outside the editors). */
export function hostedText(lang: Language, key: HostedKey, vars: Record<string, string> = {}) {
  const s: string = resources[lang].translation.hosted[key];
  return s.replace(/\{\{(\w+)\}\}/g, (_, k: string) => vars[k] ?? '');
}

const style: CSSProperties = {
  position: 'fixed',
  top: 8,
  left: '50%',
  transform: 'translateX(-50%)',
  zIndex: 1000,
  maxWidth: 'calc(100vw - 32px)',
  padding: '4px 12px',
  borderRadius: 6,
  font: '500 13px/20px system-ui, sans-serif',
  boxShadow: '0 1px 4px rgba(0,0,0,.2)',
  pointerEvents: 'none',
};

const button: CSSProperties = {
  marginLeft: 12,
  minHeight: 24,
  padding: '1px 10px',
  border: '1px solid currentColor',
  borderRadius: 4,
  background: '#fff',
  color: 'inherit',
  font: 'inherit',
  cursor: 'pointer',
  pointerEvents: 'auto',
};

export function HostedBanner({
  mode,
  status,
  language,
  file,
}: {
  mode: SessionMode;
  status?: HostedStatus;
  language: Language;
  /** The open file: whether it has edits the host lacks, and how to keep them. */
  file?: { dirty: DirtyState; downloadCopy?: () => Promise<void> };
}) {
  const [m, setM] = useState<SessionModeValue>(mode.value);
  const [initial] = useState<SessionModeValue>(mode.value);
  const [conn, setConn] = useState(status?.value ?? { status: null, ended: null, refused: null });
  const edits = file?.dirty;
  const dirty = useSyncExternalStore(
    useCallback((changed: () => void) => edits?.subscribe(changed) ?? (() => {}), [edits]),
    () => edits?.dirty ?? false,
  );
  useEffect(() => mode.subscribe(setM), [mode]);
  useEffect(() => status?.subscribe(() => setConn(status.value)), [status]);

  let key: HostedKey | null = null;
  if (m === 'revoked' || conn.ended === 'revoked') key = 'revoked';
  else if (conn.ended === 'expired') key = 'expired';
  else if (conn.ended === 'reload') key = 'reload';
  else if (m === 'view' || m === 'comment')
    key = initial === 'edit' ? 'viewRevoked' : m === 'comment' ? 'comment' : 'view';
  else if (conn.status === 'offline') key = 'offline';
  else if (conn.refused)
    key =
      conn.refused === 'no-access'
        ? 'saveNoAccess'
        : conn.refused === 'conflict'
          ? 'saveConflict'
          : 'saveFailed';
  if (!key) return null;
  const refused = key === 'saveNoAccess' || key === 'saveConflict' || key === 'saveFailed';
  const warn = refused || key === 'revoked' || key === 'expired' || key === 'offline';
  // Edits the host will not take any more: say so, and let the user keep them.
  const lost =
    refused || (dirty && (key === 'revoked' || key === 'expired' || key === 'viewRevoked'));
  return (
    <div
      data-testid="hosted-banner"
      data-mode={m}
      data-state={key}
      aria-live={lost ? 'assertive' : 'polite'}
      style={{
        ...style,
        background: warn ? '#fef3c7' : '#e0f2fe',
        color: warn ? '#78350f' : '#0c4a6e',
      }}
    >
      {hostedText(language, key)}
      {lost && !refused && ` — ${hostedText(language, 'editsNotSaved')}`}
      {lost && file?.downloadCopy && (
        <button
          type="button"
          data-testid="hosted-download-copy"
          style={button}
          onClick={() => void file.downloadCopy?.().catch(() => {})}
        >
          {hostedText(language, 'downloadCopy')}
        </button>
      )}
    </div>
  );
}
