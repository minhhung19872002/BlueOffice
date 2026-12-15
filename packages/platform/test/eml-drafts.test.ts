import { describe, expect, it } from 'vitest';
import { emlDraftsProvider, emlMessage, emlName, headerText } from '../src/emlDrafts';

const date = new Date(Date.UTC(2026, 11, 15, 8, 30, 0));

describe('eml drafts', () => {
  it('encodes non-ASCII headers as encoded words and keeps ASCII as is', () => {
    expect(headerText('Hello')).toBe('Hello');
    expect(headerText('Chào')).toBe('=?UTF-8?B?Q2jDoG8=?=');
    expect(headerText('a\r\nBcc: x')).toBe('a Bcc: x');
  });
  it('writes a draft with the HTML body, and an attachment in multipart/mixed', () => {
    const plain = emlMessage({ to: 'an@example.com', subject: 'Hi', html: '<p>x</p>' }, date);
    expect(plain).toContain(
      'To: an@example.com\r\nSubject: Hi\r\nDate: Tue, 15 Dec 2026 08:30:00 +0000',
    );
    expect(plain).toContain('X-Unsent: 1');
    expect(plain).toContain('Content-Type: text/html; charset=UTF-8');
    expect(plain).toContain(btoa('<p>x</p>'));
    const withFile = emlMessage(
      {
        to: 'an@example.com',
        subject: 'Hi',
        html: '<p>x</p>',
        attachment: { name: 'thư.pdf', contentType: 'application/pdf', base64: 'JVBERg==' },
      },
      date,
    );
    expect(withFile).toContain('multipart/mixed; boundary="bo-merge-boundary"');
    expect(withFile).toContain('filename="=?UTF-8?B?dGjGsC5wZGY=?="');
    expect(withFile.trimEnd().endsWith('--bo-merge-boundary--')).toBe(true);
  });
  it('names files by number and recipient', () => {
    expect(emlName(0, 'an@example.com')).toBe('001-an@example.com.eml');
    expect(emlName(11, 'a/b:c')).toBe('012-a_b_c.eml');
  });
  it('saves one zip and reports a cancel as failures', async () => {
    let saved: Uint8Array | null = null;
    const ok = emlDraftsProvider(async (bytes) => {
      saved = bytes;
      return 'x.zip';
    });
    const msgs = [{ to: 'a@x', subject: 's', html: 'h' }];
    expect(await ok.send(msgs)).toEqual({ sent: 1, failed: [] });
    expect(saved).not.toBeNull();
    // A zip starts with a local file header (PK\3\4).
    expect(Array.from((saved as unknown as Uint8Array).slice(0, 4))).toEqual([0x50, 0x4b, 3, 4]);
    const cancel = emlDraftsProvider(async () => null);
    expect((await cancel.send(msgs)).sent).toBe(0);
  });
});
