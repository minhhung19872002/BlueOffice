import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import { Length } from './DocDialogs';
import styles from './Editor.module.css';
import own from './EquationOptionsDialog.module.css';
import type { DrawGrid } from './objectAlign';

/** Grid and Guides (Align › Grid Settings): the guides, the drawing grid and what is shown. */
export function DrawGridDialog({
  settings,
  shown,
  language,
  onApply,
  onClose,
}: {
  settings: DrawGrid;
  /** The grid is on the screen. */
  shown: boolean;
  language: string;
  onApply: (settings: DrawGrid, shown: boolean) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [g, setG] = useState(settings);
  const [show, setShow] = useState(shown);
  const set = (p: Partial<DrawGrid>) => setG({ ...g, ...p });
  const key = (k: string) => t(`drawGrid.${k}`);
  const check = (
    id: string,
    checked: boolean,
    onChange: (on: boolean) => void,
    o: { inner?: boolean; disabled?: boolean } = {},
  ) => (
    <label className={`${own.line} ${o.inner ? own.inner : ''}`}>
      <input
        type="checkbox"
        data-testid={`draw-grid-${id}`}
        checked={checked}
        disabled={o.disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>{key(id)}</span>
    </label>
  );
  const length = (id: 'dx' | 'dy' | 'x' | 'y', min: number) => (
    <Length
      label={key(id)}
      twips={g[id] * 20}
      onChange={(tw) => set({ [id]: Math.min(1584, Math.max(min, tw / 20)) })}
      language={language}
      testId={`draw-grid-${id}`}
    />
  );
  const every = (id: 'everyX' | 'everyY') => (
    <label className={styles.field}>
      <span>{key(id)}</span>
      <input
        type="number"
        min={1}
        max={50}
        data-testid={`draw-grid-${id}`}
        value={g[id]}
        disabled={!show}
        onChange={(e) =>
          set({ [id]: Math.min(50, Math.max(1, Math.round(Number(e.target.value)) || 1)) })
        }
      />
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={key('title')}
      testId="draw-grid-dialog"
      width={380}
      footer={
        <>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="draw-grid-ok"
            onClick={() => {
              onApply(g, show);
              onClose();
            }}
          >
            {t('layout.ok')}
          </button>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('layout.cancel')}
          </button>
        </>
      }
    >
      <fieldset className={own.group}>
        <legend>{key('guidesTitle')}</legend>
        {check('guides', g.guides, (guides) => set({ guides }))}
        {check('pageGuides', g.pageGuides, (pageGuides) => set({ pageGuides }), {
          inner: true,
          disabled: !g.guides,
        })}
        {check('marginGuides', g.marginGuides, (marginGuides) => set({ marginGuides }), {
          inner: true,
          disabled: !g.guides,
        })}
      </fieldset>
      <fieldset className={own.group}>
        <legend>{key('snapTitle')}</legend>
        {check('snapObjects', g.snapObjects, (snapObjects) => set({ snapObjects }))}
      </fieldset>
      <fieldset className={own.group}>
        <legend>{key('gridTitle')}</legend>
        <div className={own.stack}>
          {length('dx', 1)}
          {length('dy', 1)}
        </div>
      </fieldset>
      <fieldset className={own.group}>
        <legend>{key('originTitle')}</legend>
        {check('fromMargins', g.fromMargins, (fromMargins) => set({ fromMargins }))}
        {!g.fromMargins && (
          <div className={own.stack}>
            {length('x', 0)}
            {length('y', 0)}
          </div>
        )}
      </fieldset>
      <fieldset className={own.group}>
        <legend>{key('showTitle')}</legend>
        {check('show', show, setShow)}
        <div className={own.stack}>
          {every('everyX')}
          {every('everyY')}
        </div>
        {check('snapHidden', g.snapHidden, (snapHidden) => set({ snapHidden }))}
      </fieldset>
    </Dialog>
  );
}
