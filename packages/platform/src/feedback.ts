/**
 * Product feedback a signed-in person sends to the BlueOffice server (`POST /api/feedback`),
 * read by administrators in BlueAdmin (contract 11.1, P-OFFICE-13). Text and an optional
 * rating only: no attachments, screenshots or device logs.
 */
import type { AuthSession } from './types';

export type FeedbackKind = 'PRAISE' | 'PROBLEM' | 'SUGGESTION';

export type FeedbackArea = 'doc' | 'sheet' | 'slide' | 'other';

/** Longest text the server accepts. */
export const FEEDBACK_MAX_TEXT = 4000;

export interface FeedbackBody {
  kind: FeedbackKind;
  /** 1–5, or `null` when the person gave none. */
  rating: number | null;
  text: string;
  area: FeedbackArea;
  platform: 'web' | 'desktop';
  appVersion?: string;
  /** The person allows administrators to contact them (only then is their name kept). */
  contactAllowed: boolean;
}

/** Sends `body`; rejects when the server refuses it or cannot be reached. */
export async function sendFeedback(
  api: string,
  auth: AuthSession,
  body: FeedbackBody,
  fetchImpl: (url: string, init?: RequestInit) => Promise<Response> = (u, i) => window.fetch(u, i),
): Promise<void> {
  const token = await auth.getAccessToken().catch(() => null);
  const extra = (await auth.requestHeaders?.().catch(() => ({}))) ?? {};
  const r = await fetchImpl(`${api}/api/feedback`, {
    method: 'POST',
    // Web BFF: its cookie; a bearer token (desktop) needs none (see fetchOrganizationPolicy).
    credentials: token ? 'omit' : 'include',
    headers: {
      'Content-Type': 'application/json',
      Accept: 'application/json',
      ...extra,
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    body: JSON.stringify(body),
  });
  if (!r.ok) throw new Error(`feedback ${r.status}`);
}
