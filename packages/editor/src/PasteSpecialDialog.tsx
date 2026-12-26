/** Paste Special (Ctrl+Alt+V): the forms the clipboard offers, each with what it does. */
import { useTranslation } from '@blueoffice/i18n';
import { Dialog, DialogButtons, DialogField, DialogGroup } from '@blueoffice/ui';
import { useState } from 'react';
import { isLink } from './clipboard/docPaste';

/** What the clipboard holds; `internal`: content copied in BlueDoc, `png`: a picture (base64). */
export interface PasteClip {
  text: string;
  html: string;
  internal: string;
  png?: string;
}

/** The forms of the list, in its order. */
export const PASTE_FORMS = ['document', 'html', 'merge', 'text', 'link', 'picture'] as const;
export type PasteForm = (typeof PASTE_FORMS)[number];

/** The forms `clip` can be pasted in. */
export function formsOf(clip: PasteClip): PasteForm[] {
  const has: Record<PasteForm, boolean> = {
    document: !!clip.internal,
    html: !!clip.html,
    merge: !!clip.internal || !!clip.html,
    text: !!clip.text,
    link: isLink(clip.text),
    picture: !!clip.png,
  };
  return PASTE_FORMS.filter((f) => has[f]);
}

export function PasteSpecialDialog({
  clip,
  onPaste,
  onClose,
}: {
  clip: PasteClip;
  onPaste: (form: PasteForm) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const forms = formsOf(clip);
  const [form, setForm] = useState<PasteForm | undefined>(forms[0]);
  const ok = () => {
    onClose();
    if (form) onPaste(form);
  };
  return (
    <Dialog
      open
      dense
      onOpenChange={(o) => !o && onClose()}
      title={t('paste.title')}
      width={400}
      testId="paste-special"
      footer={<DialogButtons onOk={ok} onCancel={onClose} testId="paste-special-ok" />}
    >
      {form ? (
        <>
          <DialogField text={t('paste.asList')} above>
            <select
              data-testid="paste-special-as"
              data-autofocus
              size={6}
              value={form}
              onChange={(e) => setForm(e.target.value as PasteForm)}
              onDoubleClick={ok}
            >
              {forms.map((f) => (
                <option key={f} value={f}>
                  {t(`paste.forms.${f}`)}
                </option>
              ))}
            </select>
          </DialogField>
          <DialogGroup title={t('paste.result')}>
            <span aria-live="polite">{t(`paste.about.${form}`)}</span>
          </DialogGroup>
        </>
      ) : (
        <p>{t('paste.empty')}</p>
      )}
    </Dialog>
  );
}
