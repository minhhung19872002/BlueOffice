/**
 * Mail merge to e-mail without a mail server: every merged message becomes an Internet
 * message file (.eml: RFC 5322 header, MIME RFC 2045–2047 body) in one .zip, to open and
 * send from the person's own mail app.
 */
import type { MailMessage, MailProvider, MailSendResult } from './mailMerge';
import { zipStore } from './zip';

const enc = new TextEncoder();

function base64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(s);
}

/** Base64 in lines of 76 characters (RFC 2045 §6.8). */
const wrap = (b64: string) => b64.replace(/.{1,76}/g, '$&\r\n');

/** A header value: plain ASCII as is, else an encoded word (RFC 2047 §2, "B"). */
export function headerText(value: string): string {
  const clean = value.replace(/[\r\n]+/g, ' ');
  return /^[\x20-\x7e]*$/.test(clean) ? clean : `=?UTF-8?B?${base64(enc.encode(clean))}?=`;
}

/** Quoted parameter value (RFC 2045 §5.1), non-ASCII names as an encoded word. */
const param = (value: string) => `"${headerText(value).replace(/["\\]/g, '')}"`;

/** One message as an .eml file (CRLF line ends). */
export function emlMessage(m: MailMessage, date: Date, boundary = 'bo-merge-boundary'): string {
  const head = [
    `To: ${headerText(m.to)}`,
    `Subject: ${headerText(m.subject)}`,
    `Date: ${date.toUTCString().replace('GMT', '+0000')}`,
    'MIME-Version: 1.0',
    // Mail apps open a message with this header as a draft to send.
    'X-Unsent: 1',
  ];
  const html = [
    'Content-Type: text/html; charset=UTF-8',
    'Content-Transfer-Encoding: base64',
    '',
    wrap(base64(enc.encode(m.html))),
  ].join('\r\n');
  if (!m.attachment) {
    return [...head, html].join('\r\n');
  }
  const a = m.attachment;
  return [
    ...head,
    `Content-Type: multipart/mixed; boundary="${boundary}"`,
    '',
    `--${boundary}`,
    html,
    `--${boundary}`,
    `Content-Type: ${a.contentType}; name=${param(a.name)}`,
    `Content-Disposition: attachment; filename=${param(a.name)}`,
    'Content-Transfer-Encoding: base64',
    '',
    wrap(a.base64.replace(/\s+/g, '')),
    `--${boundary}--`,
    '',
  ].join('\r\n');
}

/** File name of the n-th message: number and recipient, safe on every file system. */
export function emlName(index: number, to: string): string {
  const who = to.replace(/[^\p{L}\p{N}@._-]+/gu, '_').slice(0, 60) || 'message';
  return `${String(index + 1).padStart(3, '0')}-${who}.eml`;
}

/**
 * A `MailProvider` that "sends" by saving the messages as .eml files in one zip
 * (`save` returns null when the person cancels).
 */
export function emlDraftsProvider(
  save: (bytes: Uint8Array, name: string) => Promise<string | null>,
  zipName = 'mail-merge.zip',
): MailProvider {
  return {
    async send(messages: MailMessage[]): Promise<MailSendResult> {
      const now = new Date();
      const files = messages.map((m, i) => ({
        name: emlName(i, m.to),
        data: enc.encode(emlMessage(m, now)),
      }));
      const saved = await save(zipStore(files), zipName);
      return saved === null
        ? { sent: 0, failed: messages.map((_, index) => ({ index, error: 'cancelled' })) }
        : { sent: messages.length, failed: [] };
    },
  };
}
