/**
 * "Góp ý" (product feedback) dialog of the web and desktop shells: kind, optional rating, text
 * and consent to be contacted, sent to the BlueOffice server (`sendFeedback`) and read by
 * administrators in BlueAdmin (contract 11.1). No attachments, screenshots or logs.
 */
import { resources, type Language } from '@blueoffice/i18n';
import {
  FEEDBACK_MAX_TEXT,
  type FeedbackArea,
  type FeedbackBody,
  type FeedbackKind,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useId, useState, type CSSProperties } from 'react';

type FeedbackKey = keyof (typeof resources)['vi-VN']['translation']['feedbackForm'];

export function feedbackText(lang: Language, key: FeedbackKey, vars: Record<string, string> = {}) {
  const s: string = resources[lang].translation.feedbackForm[key];
  return s.replace(/\{\{(\w+)\}\}/g, (_, k: string) => vars[k] ?? '');
}

/** What the shell gives the account chip to offer feedback. */
export interface FeedbackTarget {
  area: FeedbackArea;
  platform: 'web' | 'desktop';
  appVersion?: string;
  send(body: FeedbackBody): Promise<void>;
}

const KINDS: FeedbackKind[] = ['PROBLEM', 'SUGGESTION', 'PRAISE'];

const field: CSSProperties = { display: 'flex', flexDirection: 'column', gap: 4, marginBottom: 10 };

export function FeedbackDialog({
  open,
  onOpenChange,
  language,
  target,
  onSent,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  language: Language;
  target: FeedbackTarget;
  /** Called once the server accepted the feedback (the shell shows a notice). */
  onSent?: () => void;
}) {
  const t = (k: FeedbackKey, v?: Record<string, string>) => feedbackText(language, k, v);
  const id = useId();
  const [kind, setKind] = useState<FeedbackKind>('PROBLEM');
  const [rating, setRating] = useState<number | null>(null);
  const [text, setText] = useState('');
  const [contact, setContact] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const ready = text.trim().length > 0 && !busy;

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      await target.send({
        kind,
        rating,
        text: text.trim(),
        area: target.area,
        platform: target.platform,
        ...(target.appVersion ? { appVersion: target.appVersion } : {}),
        contactAllowed: contact,
      });
      setText('');
      setRating(null);
      setContact(false);
      onOpenChange(false);
      onSent?.();
    } catch (e) {
      setError(t('failed', { message: e instanceof Error ? e.message : String(e) }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={t('title')}
      width={460}
      testId="feedback-dialog"
      footer={
        <>
          <button type="button" data-testid="feedback-cancel" onClick={() => onOpenChange(false)}>
            {t('cancel')}
          </button>
          <button
            type="button"
            data-testid="feedback-send"
            disabled={!ready}
            onClick={() => void submit()}
          >
            {busy ? t('sending') : t('send')}
          </button>
        </>
      }
    >
      <fieldset style={{ ...field, border: 'none', padding: 0, margin: '0 0 10px' }}>
        <legend style={{ marginBottom: 4 }}>{t('kind')}</legend>
        <div style={{ display: 'flex', gap: 16 }}>
          {KINDS.map((k) => (
            <label
              key={k}
              style={{ display: 'inline-flex', alignItems: 'center', gap: 4, minHeight: 24 }}
            >
              <input
                type="radio"
                name={`${id}-kind`}
                value={k}
                data-testid={`feedback-kind-${k}`}
                checked={kind === k}
                onChange={() => setKind(k)}
              />
              {t(k)}
            </label>
          ))}
        </div>
      </fieldset>
      <div style={field}>
        <label htmlFor={`${id}-rating`}>{t('rating')}</label>
        <select
          id={`${id}-rating`}
          data-testid="feedback-rating"
          value={rating ?? ''}
          onChange={(e) => setRating(e.target.value ? Number(e.target.value) : null)}
          style={{ minHeight: 24 }}
        >
          <option value="">{t('ratingNone')}</option>
          {[5, 4, 3, 2, 1].map((n) => (
            <option key={n} value={n}>
              {t('ratingValue', { n: String(n) })}
            </option>
          ))}
        </select>
      </div>
      <div style={field}>
        <label htmlFor={`${id}-text`}>{t('text')}</label>
        <textarea
          id={`${id}-text`}
          data-testid="feedback-text"
          rows={6}
          maxLength={FEEDBACK_MAX_TEXT}
          value={text}
          aria-describedby={`${id}-hint`}
          onChange={(e) => setText(e.target.value)}
          style={{ resize: 'vertical', font: 'inherit' }}
        />
        <span id={`${id}-hint`} style={{ fontSize: 12, opacity: 0.8 }}>
          {t('textHint', { max: String(FEEDBACK_MAX_TEXT) })}
        </span>
      </div>
      <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minHeight: 24 }}>
        <input
          type="checkbox"
          data-testid="feedback-contact"
          checked={contact}
          onChange={(e) => setContact(e.target.checked)}
        />
        {t('contact')}
      </label>
      {error ? (
        <p
          role="alert"
          data-testid="feedback-error"
          style={{ margin: '10px 0 0', color: 'var(--bo-danger, #b3261e)' }}
        >
          {error}
        </p>
      ) : null}
    </Dialog>
  );
}
