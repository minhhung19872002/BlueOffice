import { useTranslation } from '@blueoffice/i18n';
import type { DocObject, EditCommand, EditResult } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { ArrowDown, ArrowUp, Eye, EyeOff } from 'lucide-react';
import { useEffect, useState } from 'react';
import styles from './PictureStyles.module.css';

/**
 * Selection task pane of BlueDoc: the pictures, shapes and text boxes of the document in
 * reading order (`docObjects`). A click selects the object and shows it, a double click or F2
 * renames it; the arrows move a floating one between layers (ECMA-376 Part 1, §20.4.2.3 anchor
 * `relativeHeight`), the eye hides or shows it (§20.4.2.5 docPr `hidden`).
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
  /** The object whose name is being typed. */
  const [renaming, setRenaming] = useState<string | null>(null);
  const current = objects?.find((o) => o.selected);
  const keyOf = (o: DocObject) => `${o.selection.anchor.p}:${o.selection.anchor.o}`;
  const nameOf = (o: DocObject) => o.name || t(`pictureStyles.object.${o.kind}`, { n: o.number });
  const label = (o: DocObject, change: { name?: string; hidden?: boolean }) =>
    run({
      cmd: 'setDrawingLabel',
      para: o.selection.anchor.p,
      at: o.selection.anchor.o,
      ...change,
    });
  const all = (hidden: boolean) => {
    for (const o of objects ?? []) if (o.floating && o.hidden !== hidden) label(o, { hidden });
  };
  const rename = (o: DocObject, name: string) => {
    setRenaming(null);
    if (name.trim() !== o.name && name.trim() !== nameOf(o)) label(o, { name: name.trim() });
  };
  const layer = (order: 'forward' | 'backward', Arrow: typeof ArrowUp) => (
    <button
      type="button"
      disabled={!current?.floating}
      title={t(`taskPane.selection.${order}`)}
      aria-label={t(`taskPane.selection.${order}`)}
      data-testid={`selection-${order}`}
      onClick={() => run({ cmd: 'pictureOrder', order })}
    >
      <Arrow size={14} aria-hidden />
    </button>
  );
  const wide = (id: string, key: string, onClick: () => void, enabled: boolean) => (
    <button
      type="button"
      className={styles.wide}
      disabled={!enabled}
      data-testid={`selection-${id}`}
      onClick={onClick}
    >
      {t(`pictureStyles.${key}`)}
    </button>
  );
  return (
    <div className={styles.pane} data-testid="doc-selection-pane">
      <div className={styles.paneTools}>
        {wide('show-all', 'showAll', () => all(false), !!objects?.some((o) => o.hidden))}
        {wide(
          'hide-all',
          'hideAll',
          () => all(true),
          !!objects?.some((o) => o.floating && !o.hidden),
        )}
        {wide('rename', 'rename', () => current && setRenaming(keyOf(current)), !!current)}
        {layer('forward', ArrowUp)}
        {layer('backward', ArrowDown)}
      </div>
      {objects?.length === 0 && <p className={styles.note}>{t('pictureStyles.noObjects')}</p>}
      {!!objects?.length && (
        <ul aria-label={t('taskPane.selection.title')} className={styles.objects}>
          {objects.map((o) => (
            <li key={keyOf(o)} data-selected={o.selected}>
              {renaming === keyOf(o) ? (
                <input
                  autoFocus
                  data-testid="selection-name"
                  aria-label={t('pictureStyles.newName', { name: nameOf(o) })}
                  defaultValue={nameOf(o)}
                  onFocus={(e) => e.target.select()}
                  onBlur={(e) => rename(o, e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') rename(o, e.currentTarget.value);
                    else if (e.key === 'Escape') {
                      e.stopPropagation();
                      setRenaming(null);
                    }
                  }}
                />
              ) : (
                <button
                  type="button"
                  aria-current={o.selected}
                  data-testid="selection-item"
                  onClick={() => run({ cmd: 'selectDrawing', selection: o.selection })}
                  onDoubleClick={() => setRenaming(keyOf(o))}
                  onKeyDown={(e) => {
                    if (e.key === 'F2') setRenaming(keyOf(o));
                  }}
                >
                  <span>{nameOf(o)}</span>
                  {o.alt && <span className={styles.alt}>{o.alt}</span>}
                </button>
              )}
              <button
                type="button"
                className={styles.eye}
                data-testid="selection-eye"
                aria-label={t(`pictureStyles.${o.hidden ? 'show' : 'hide'}`, { name: nameOf(o) })}
                title={
                  o.floating
                    ? t(`pictureStyles.${o.hidden ? 'show' : 'hide'}`, { name: nameOf(o) })
                    : t('pictureStyles.inlineShown')
                }
                disabled={!o.floating}
                onClick={() => label(o, { hidden: !o.hidden })}
              >
                {o.hidden ? <EyeOff size={14} aria-hidden /> : <Eye size={14} aria-hidden />}
              </button>
            </li>
          ))}
        </ul>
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
