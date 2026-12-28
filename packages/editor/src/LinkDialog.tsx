/**
 * Insert › Link (Ctrl+K; ECMA-376 Part 1, §17.16.22 hyperlink): to a web page or file, a place in
 * the document or an e-mail address, with the text to display, a screen tip and a target frame.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { BookmarkInfo, EditCommand, EditResult, OutlineItem } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons, DialogField, DialogTabs } from '@blueoffice/ui';
import { useEffect, useState } from 'react';

type Query = (cmd: EditCommand) => Promise<EditResult | null>;
type Page = 'web' | 'place' | 'mail';

/** Frames of a link: none, then the names with a meaning (HTML). */
const FRAMES = ['', '_blank', '_self', '_parent', '_top'] as const;

/** A bare address gets a scheme: an e-mail address `mailto:`, anything else `https://`. */
export function hrefOf(typed: string): string {
  const address = typed.trim();
  if (!address || /^[a-z][\w+.-]*:|^#/i.test(address)) return address;
  return /^[^@\s/]+@[^@\s/]+\.[^@\s/]+$/.test(address) ? `mailto:${address}` : `https://${address}`;
}

/** `mailto:` address with a subject (RFC 6068), and the parts of one. */
export function mailHref(to: string, subject: string): string {
  const address = to.trim().replace(/^mailto:/i, '');
  if (!address) return '';
  const about = subject.trim();
  return `mailto:${address}${about ? `?subject=${encodeURIComponent(about)}` : ''}`;
}
export function mailParts(href: string): { to: string; subject: string } | null {
  const m = /^mailto:([^?]*)(?:\?(.*))?$/i.exec(href);
  if (!m) return null;
  const subject = /(?:^|&)subject=([^&]*)/i.exec(m[2] ?? '')?.[1] ?? '';
  try {
    return { to: m[1]!, subject: decodeURIComponent(subject) };
  } catch {
    return { to: m[1]!, subject };
  }
}

export function LinkDialog({
  current,
  extra,
  ofObject = false,
  query,
  run,
  onClose,
}: {
  /** Target of the link at the caret, if any. */
  current?: string;
  /** Its screen tip and target frame. */
  extra?: { tip?: string; frame?: string };
  /** The link of a picture or shape: there is no text to display. */
  ofObject?: boolean;
  query: Query;
  run: (cmd: EditCommand) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const mail = mailParts(current ?? '');
  const [page, setPage] = useState<Page>(
    mail ? 'mail' : current?.startsWith('#') ? 'place' : 'web',
  );
  const [address, setAddress] = useState(mail || current?.startsWith('#') ? '' : (current ?? ''));
  const [to, setTo] = useState(mail?.to ?? '');
  const [subject, setSubject] = useState(mail?.subject ?? '');
  /** `#bookmark` or `heading:<paragraph>`. */
  const [place, setPlace] = useState(current?.startsWith('#') ? current : '');
  const [display, setDisplay] = useState('');
  /** The selected text: it stays as it is, with its formatting, unless it is changed here. */
  const [selected, setSelected] = useState('');
  const [tip, setTip] = useState(extra?.tip ?? '');
  const [frame, setFrame] = useState(extra?.frame ?? '');
  const [tipOpen, setTipOpen] = useState(false);
  const [headings, setHeadings] = useState<OutlineItem[]>([]);
  const [bookmarks, setBookmarks] = useState<BookmarkInfo[]>([]);

  useEffect(() => {
    let live = true;
    if (!ofObject)
      void query({ cmd: 'copy' }).then((r) => {
        const text = r?.clip?.text ?? '';
        // Several paragraphs have no single text to show.
        if (!live || !text.trim() || /[\r\n]/.test(text)) return;
        setSelected(text);
        setDisplay((d) => d || text);
      });
    void Promise.all([query({ cmd: 'outline' }), query({ cmd: 'bookmarkList' })]).then(([o, b]) => {
      if (!live) return;
      setHeadings((o?.outline ?? []).filter((i) => i.level !== null && i.text.trim() !== ''));
      setBookmarks(b?.bookmarks ?? []);
    });
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const heading = place.startsWith('heading:') ? Number(place.slice(8)) : undefined;
  const href = page === 'web' ? hrefOf(address) : page === 'mail' ? mailHref(to, subject) : place;
  const apply = () => {
    if (!href) return;
    onClose();
    const placeName =
      headings.find((h) => h.para === heading)?.text ??
      (place === '#_top' ? t('docLink.top') : place.slice(1));
    run({
      cmd: 'setLinkWith',
      ...(heading === undefined ? { target: href } : { heading }),
      display: display === selected ? '' : display,
      // Shown when nothing is selected or typed: not every target is an address to read.
      ...(page === 'web' ? {} : { name: page === 'mail' ? to.trim() : placeName }),
      tip,
      frame,
    });
  };
  // The bookmark in use may be a hidden one.
  const named = bookmarks.filter((b) => !b.hidden || `#${b.name}` === place);

  return (
    <>
      <Dialog
        open
        dense
        onOpenChange={(o) => !o && onClose()}
        title={t(current ? 'docLink.editTitle' : 'docLink.title')}
        width={460}
        testId="doc-link-dialog"
        footer={
          <DialogButtons onOk={apply} onCancel={onClose} testId="doc-link-ok">
            {current && (
              <DialogButton
                text={t('docLink.removeLink')}
                testId="doc-link-remove"
                onClick={() => {
                  onClose();
                  run({ cmd: 'setLink', target: '' });
                }}
              />
            )}
          </DialogButtons>
        }
      >
        <div style={{ display: 'flex', gap: 8, alignItems: 'end' }}>
          <div style={{ flex: 1 }}>
            <DialogField text={t('docLink.displayText')} above>
              <input
                data-testid="doc-link-display"
                value={display}
                placeholder={t(ofObject ? 'docLink.ofObject' : 'docLink.displayPlaceholder')}
                disabled={ofObject}
                onChange={(e) => setDisplay(e.target.value)}
              />
            </DialogField>
          </div>
          <DialogButton
            text={t('docLink.screenTip')}
            testId="doc-link-tip"
            onClick={() => setTipOpen(true)}
          />
        </div>
        <DialogTabs
          label={t('docLink.linkTo')}
          testId="doc-link-to"
          value={page}
          onChange={setPage}
          tabs={(['web', 'place', 'mail'] as const).map((id) => ({
            id,
            label: t(`docLink.pages.${id}`),
          }))}
        />
        <div role="tabpanel">
          {page === 'web' && (
            <DialogField text={t('docLink.webAddress')} above>
              <input
                data-testid="doc-link-address"
                data-autofocus
                value={address}
                placeholder="https://"
                onChange={(e) => setAddress(e.target.value)}
              />
            </DialogField>
          )}
          {page === 'place' && (
            <DialogField text={t('docLink.selectPlace')} above>
              <select
                data-testid="doc-link-place"
                data-autofocus
                size={9}
                value={place}
                onChange={(e) => setPlace(e.target.value)}
                onDoubleClick={apply}
              >
                <option value="#_top">{t('docLink.top')}</option>
                <optgroup label={t('docLink.headings')}>
                  {headings.map((h) => (
                    <option key={h.para} value={`heading:${h.para}`}>
                      {'\u2003'.repeat(h.level ?? 0) + h.text}
                    </option>
                  ))}
                </optgroup>
                <optgroup label={t('docLink.bookmarks')}>
                  {named.map((b) => (
                    <option key={b.name} value={`#${b.name}`}>
                      {b.name}
                    </option>
                  ))}
                </optgroup>
              </select>
            </DialogField>
          )}
          {page === 'mail' && (
            <>
              <DialogField text={t('docLink.mailAddress')} above>
                <input
                  data-testid="doc-link-mail"
                  data-autofocus
                  type="email"
                  value={to}
                  onChange={(e) => setTo(e.target.value)}
                />
              </DialogField>
              <DialogField text={t('docLink.subject')} above>
                <input
                  data-testid="doc-link-subject"
                  value={subject}
                  onChange={(e) => setSubject(e.target.value)}
                />
              </DialogField>
            </>
          )}
        </div>
        {page === 'web' && (
          <DialogField text={t('docLink.frame')} width={110}>
            <select
              data-testid="doc-link-frame"
              style={{ flex: 1 }}
              value={frame}
              onChange={(e) => setFrame(e.target.value)}
            >
              {[...new Set<string>([...FRAMES, frame])].map((f) => (
                <option key={f} value={f}>
                  {(FRAMES as readonly string[]).includes(f)
                    ? t(`docLink.frames.${f.slice(1) || 'default'}`)
                    : f}
                </option>
              ))}
            </select>
          </DialogField>
        )}
      </Dialog>
      {tipOpen && <ScreenTipDialog value={tip} onOk={setTip} onClose={() => setTipOpen(false)} />}
    </>
  );
}

function ScreenTipDialog({
  value,
  onOk,
  onClose,
}: {
  value: string;
  onOk: (tip: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [tip, setTip] = useState(value);
  return (
    <Dialog
      open
      dense
      onOpenChange={(o) => !o && onClose()}
      title={t('docLink.tipTitle')}
      width={340}
      testId="doc-link-tip-dialog"
      footer={
        <DialogButtons
          onOk={() => {
            onOk(tip);
            onClose();
          }}
          onCancel={onClose}
          testId="doc-link-tip-ok"
        />
      }
    >
      <DialogField text={t('docLink.tipText')} above>
        <input
          data-testid="doc-link-tip-text"
          data-autofocus
          maxLength={255}
          value={tip}
          onChange={(e) => setTip(e.target.value)}
        />
      </DialogField>
    </Dialog>
  );
}
