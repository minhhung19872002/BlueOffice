import { useTranslation } from '@blueoffice/i18n';
import type { SlideShapeFormat } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './SlideEditor.module.css';

/**
 * Alt Text of the selected object (ECMA-376 Part 1, §20.1.2.2.8 cNvPr@descr; [MS-ODRAWXML]
 * `adec:decorative`). Mounted when opened: it starts from the object's text.
 */
export function AltTextDialog({
  shape,
  onClose,
  onSave,
}: {
  shape: Pick<SlideShapeFormat, 'id' | 'descr' | 'decorative'>;
  onClose: () => void;
  onSave: (props: { id: number; descr: string; decorative: boolean }) => void;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState(shape.descr);
  const [decorative, setDecorative] = useState(shape.decorative);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideObject.altTitle')}
      testId="alt-text-dialog"
      footer={
        <>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
          <button
            type="button"
            data-testid="alt-text-save"
            onClick={() => {
              onSave({ id: shape.id, descr: decorative ? '' : text, decorative });
              onClose();
            }}
          >
            {t('slideEditor.ok')}
          </button>
        </>
      }
    >
      <label className={styles.model3dAltLabel}>
        {t('slideObject.altLabel')}
        <textarea
          data-testid="alt-text"
          rows={4}
          value={decorative ? '' : text}
          disabled={decorative}
          onChange={(e) => setText(e.target.value)}
        />
      </label>
      <label>
        <input
          type="checkbox"
          data-testid="alt-text-decorative"
          checked={decorative}
          onChange={(e) => setDecorative(e.target.checked)}
        />{' '}
        {t('slideObject.decorative')}
      </label>
    </Dialog>
  );
}
