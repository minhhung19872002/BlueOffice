import { useTranslation } from '@blueoffice/i18n';
import type { DocObject, EditCommand, EditResult } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { ArrowDown, ArrowUp } from 'lucide-react';
import { useEffect, useState } from 'react';
import styles from './PictureStyles.module.css';

/**
 * Selection task pane of BlueDoc: the pictures, shapes and text boxes of the document in
 * reading order (`docObjects`). A click selects the object and shows it; the arrows move a
 * floating one between layers (ECMA-376 Part 1, §20.4.2.3 anchor `relativeHeight`).
 */
export function DocSelectionPane({
  query,
  run,
  refreshKey,
}: {
  /** Reads without an undo step. */
  query: (cmd: EditCommand) => Promise<EditResult | null>;
  run: (cmd: EditCommand) => void;
  /** Changes with the document and the selection. */
  refreshKey: unknown;
}) {
  const { t } = useTranslation();
  const [objects, setObjects] = useState<DocObject[] | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'docObjects' }).then((r) => {
      if (live && r?.objects) setObjects(r.objects);
    });
    return () => {
      live = false;
    };
    // `query` is recreated on every render of the editor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshKey]);
  const current = objects?.find((o) => o.selected);
  const layer = (order: 'forward' | 'backward', Arrow: typeof ArrowUp) => (
    <button
      type="button"
      // Layers of a selected picture only: the engine orders pictures.
      disabled={!current?.floating || current.kind !== 'picture'}
      title={t(`taskPane.selection.${order}`)}
      aria-label={t(`taskPane.selection.${order}`)}
      data-testid={`selection-${order}`}
      onClick={() => run({ cmd: 'pictureOrder', order })}
    >
      <Arrow size={14} aria-hidden />
    </button>
  );
  return (
    <div className={styles.pane} data-testid="doc-selection-pane">
      <div className={styles.paneTools}>
        {layer('forward', ArrowUp)}
        {layer('backward', ArrowDown)}
      </div>
      {objects?.length === 0 && <p className={styles.note}>{t('pictureStyles.noObjects')}</p>}
      {!!objects?.length && (
        <div role="listbox" aria-label={t('taskPane.selection.title')} className={styles.objects}>
          {objects.map((o) => (
            <button
              key={`${o.selection.anchor.p}:${o.selection.anchor.o}`}
              type="button"
              role="option"
              aria-selected={o.selected}
              data-testid="selection-item"
              onClick={() => run({ cmd: 'setSelection', selection: o.selection })}
            >
              <span>{t(`pictureStyles.object.${o.kind}`, { n: o.number })}</span>
              {o.alt && <span className={styles.alt}>{o.alt}</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** Picture Format › Alt Text: the description screen readers speak (§20.4.2.5 docPr `descr`). */
export function AltTextDialog({
  query,
  run,
  onClose,
}: {
  query: (cmd: EditCommand) => Promise<EditResult | null>;
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [object, setObject] = useState<DocObject | null>(null);
  const [text, setText] = useState('');
  useEffect(() => {
    let live = true;
    void query({ cmd: 'docObjects' }).then((r) => {
      const o = r?.objects?.find((x) => x.selected);
      if (!live || !o) return;
      setObject(o);
      setText(o.alt);
    });
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const apply = () => {
    if (object) {
      const { p, o } = object.selection.anchor;
      void run({
        cmd: 'inspectFix',
        fix: { kind: 'altText', target: { kind: 'drawing', para: p, at: o }, text: text.trim() },
      });
    }
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('docRibbon.altText')}
      testId="alt-text-dialog"
      footer={
        <>
          <button type="button" disabled={!object} data-testid="alt-text-ok" onClick={apply}>
            {t('pageSetup.ok')}
          </button>
          <button type="button" onClick={onClose}>
            {t('pictureStyles.cancel')}
          </button>
        </>
      }
    >
      <label className={styles.altForm}>
        {t('pictureStyles.altHint')}
        <textarea
          rows={4}
          data-testid="alt-text"
          // Until the present text arrives, which would replace what is typed.
          readOnly={!object}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
      </label>
    </Dialog>
  );
}
