/** Review › Language: the language the selected text is checked in (§21.1.2.3.9 rPr@lang). */
import { PROOF_LANGUAGES } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import type { SlideCommand } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';

export function SlideLanguageDialog({
  initial,
  run,
  onClose,
}: {
  /** A language to start with. */
  initial: string;
  run: (cmd: SlideCommand) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [lang, setLang] = useState(initial);
  const [skip, setSkip] = useState(false);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('spell.languageTitle')}
      testId="slide-language"
      width={340}
      footer={
        <>
          <button
            type="button"
            data-testid="slide-language-ok"
            onClick={() => {
              run({ cmd: 'formatText', format: { kind: 'lang', lang: skip ? null : lang } });
              onClose();
            }}
          >
            {t('spell.ok')}
          </button>
          <button type="button" onClick={onClose}>
            {t('spell.cancel')}
          </button>
        </>
      }
    >
      <label>
        {t('spell.languageLabel')}{' '}
        <select disabled={skip} value={lang} onChange={(e) => setLang(e.target.value)}>
          {PROOF_LANGUAGES.map((l) => (
            <option key={l} value={l}>
              {t(`spell.lang.${l}`)}
            </option>
          ))}
        </select>
      </label>
      <p>
        <label>
          <input type="checkbox" checked={skip} onChange={(e) => setSkip(e.target.checked)} />{' '}
          {t('spell.noProof')}
        </label>
      </p>
    </Dialog>
  );
}
