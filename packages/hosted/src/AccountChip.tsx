/**
 * Sign-in chip of the web and desktop shells (shown only when the server has
 * an OIDC client configured): "Đăng nhập" starts the provider sign-in (web:
 * redirect; desktop: system browser); once signed in it shows the user's name
 * and signs out on click. With `feedback`, a signed-in person also gets a "Góp ý" chip that
 * opens the feedback dialog. With `apps`, the organization's custom app tiles (BlueAdmin
 * contract 2.5) get an "Ứng dụng" chip when there are any.
 */
import { resources, type Language } from '@blueoffice/i18n';
import type { UserInfo } from '@blueoffice/platform';
import { useEffect, useState, type CSSProperties } from 'react';
import { AppTiles, type AppTilesSource } from './AppTiles';
import { FeedbackDialog, feedbackText, type FeedbackTarget } from './Feedback';

type AuthKey = keyof (typeof resources)['vi-VN']['translation']['auth'];

export function authText(lang: Language, key: AuthKey, vars: Record<string, string> = {}) {
  const s: string = resources[lang].translation.auth[key];
  return s.replace(/\{\{(\w+)\}\}/g, (_, k: string) => vars[k] ?? '');
}

/** What the chip needs from a session (`OidcSession`, `DesktopAuth`). */
export interface AccountSession {
  readonly user: UserInfo | null;
  onChange(fn: (u: UserInfo | null) => void): () => void;
  signIn(returnTo?: string): Promise<void>;
  signOut(): Promise<void>;
}

const corner: CSSProperties = {
  position: 'fixed',
  bottom: 30,
  right: 12,
  zIndex: 900,
  display: 'inline-flex',
  gap: 6,
};

const chip: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: 6,
  height: 26,
  padding: '0 10px',
  border: '1px solid var(--bo-border, #d7dde7)',
  borderRadius: 13,
  background: 'var(--bo-surface, #fff)',
  color: 'var(--bo-text, #1b2430)',
  font: '500 12px/20px system-ui, sans-serif',
  boxShadow: '0 1px 3px rgba(0,0,0,.15)',
  cursor: 'pointer',
};

export function AccountChip({
  auth,
  language,
  returnTo,
  onError,
  feedback,
  onFeedbackSent,
  apps,
}: {
  auth: AccountSession;
  language: Language;
  /** Page to come back to after a redirect sign-in (web). */
  returnTo?: string;
  onError?: (e: unknown) => void;
  /** Product feedback for signed-in people (BlueAdmin contract 11.1). */
  feedback?: FeedbackTarget;
  onFeedbackSent?: () => void;
  /** The organization's custom app tiles (BlueAdmin contract 2.5). */
  apps?: AppTilesSource;
}) {
  const [user, setUser] = useState<UserInfo | null>(auth.user);
  const [asking, setAsking] = useState(false);
  const [thanks, setThanks] = useState(false);
  useEffect(() => {
    if (!thanks) return undefined;
    const t = setTimeout(() => setThanks(false), 5000);
    return () => clearTimeout(t);
  }, [thanks]);
  useEffect(() => auth.onChange(setUser), [auth]);
  if (!user) {
    return (
      <div style={corner}>
        <button
          type="button"
          data-testid="account-sign-in"
          style={chip}
          onClick={() => void auth.signIn(returnTo).catch((e: unknown) => onError?.(e))}
        >
          {authText(language, 'signIn')}
        </button>
      </div>
    );
  }
  return (
    <div style={corner}>
      {apps ? (
        <AppTiles
          // Another person: start again from no tiles.
          key={user.id}
          source={apps}
          label={authText(language, 'apps')}
          title={authText(language, 'appsTitle')}
          userId={user.id}
          chipStyle={chip}
        />
      ) : null}
      {feedback ? (
        <>
          {thanks ? (
            <span role="status" data-testid="feedback-sent" style={{ ...chip, cursor: 'default' }}>
              {feedbackText(language, 'sent')}
            </span>
          ) : null}
          <button
            type="button"
            data-testid="feedback-open"
            style={chip}
            onClick={() => setAsking(true)}
          >
            {feedbackText(language, 'open')}
          </button>
          <FeedbackDialog
            open={asking}
            onOpenChange={setAsking}
            language={language}
            target={feedback}
            onSent={() => {
              setThanks(true);
              onFeedbackSent?.();
            }}
          />
        </>
      ) : null}
      <button
        type="button"
        data-testid="account"
        data-user={user.id}
        style={chip}
        title={`${authText(language, 'account', { name: user.name })} — ${authText(language, 'signOut')}`}
        onClick={() => void auth.signOut()}
      >
        {user.name}
      </button>
    </div>
  );
}
