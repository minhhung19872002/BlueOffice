import { useTranslation } from '@blueoffice/i18n';
import type { DocObject, EditCommand, EditResult } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { ArrowDown, ArrowUp, Eye, EyeOff } from 'lucide-react';
import { useEffect, useState } from 'react';
import styles from './PictureStyles.module.css';

export const keyOf = (o: DocObject) => `${o.kind}:${o.selection.anchor.p}:${o.selection.anchor.o}`;

/** Two or more floating objects that can become a group (an embedded object cannot). */
export function groupable(objects: DocObject[]): boolean {
  return (
    objects.length > 1 &&
    objects.every(
      (o) =>
        o.floating && !o.hidden && o.kind !== 'embedded' && o.kind !== 'ink' && o.kind !== 'canvas',
    )
  );
}

/** The selected object, or the one just drawn (`drawn`): the caret is after that one, not on it. */
export function currentObject(
  objects: DocObject[],
  drawn: { para: number; at: number } | null | undefined,
): DocObject | undefined {
  return (
    objects.find((o) => o.selected) ??
    objects.find(({ selection: { anchor } }) => anchor.p === drawn?.para && anchor.o === drawn.at)
  );
}

/** The objects picked after `o` joins or leaves them; `current` is the one selected so far. */
export function togglePick(
  picked: DocObject[],
  o: DocObject,
  current: DocObject | undefined,
): DocObject[] {
  const from = picked.length > 0 ? picked : current ? [current] : [];
  const rest = from.filter((p) => keyOf(p) !== keyOf(o));
  return rest.length < from.length ? rest : [...from, o];
}

/**
 * The picks after an edit or a move of the selection: they hold while they are the same objects
 * and one of them is selected.
 */
export function keepPicks(picked: DocObject[], objects: DocObject[]): DocObject[] {
  const kept = picked
    .map((p) => objects.find((o) => keyOf(o) === keyOf(p)))
    .filter((o) => o !== undefined);
  return kept.length === picked.length && kept.some((o) => o.selected) ? kept : [];
}

/** The floating objects that lie wholly in a frame dragged on a page (Select Objects). */
export function objectsIn(
  objects: DocObject[],
  a: { page: number; x: number; y: number; w: number; h: number },
): DocObject[] {
  return objects.filter(
    ({ floating, hidden, frame: f }) =>
      floating &&
      !hidden &&
      f?.page === a.page &&
      f.x >= a.x &&
      f.y >= a.y &&
      f.x + f.w <= a.x + a.w &&
      f.y + f.h <= a.y + a.h,
  );
}

/** The floating object on top at a point of a page. */
export function objectAt(
  objects: DocObject[],
  at: { page: number; x: number; y: number },
): DocObject | undefined {
  const hit = objects.filter(
    ({ floating, hidden, frame: f }) =>
      floating &&
      !hidden &&
      f?.page === at.page &&
      at.x >= f.x &&
      at.x <= f.x + f.w &&
      at.y >= f.y &&
      at.y <= f.y + f.h,
  );
  return hit.reduce<DocObject | undefined>(
    (top, o) => (top && (top.layer ?? 0) > (o.layer ?? 0) ? top : o),
    undefined,
  );
}

/**
 * Selection task pane of BlueDoc: the pictures, shapes and text boxes of the document in
 * reading order (`docObjects`). A click selects the object and shows it, a double click or F2
 * renames it; the arrows move a floating one between layers (ECMA-376 Part 1, §20.4.2.3 anchor
 * `relativeHeight`), the eye hides or shows it (§20.4.2.5 docPr `hidden`); an
 * object in line with the text has no eye, as in the reference, which ignores `hidden` there.
 * Ctrl+click picks several objects for Arrange › Group.
 */
export function DocSelectionPane({
  query,
  run,
  refreshKey,
  picked,
  onPick,
}: {
  /** Reads without an undo step. */
  query: (cmd: EditCommand) => Promise<EditResult | null>;
  run: (cmd: EditCommand) => void;
  /** Changes with the document and the selection. */
  refreshKey: unknown;
  /** Objects picked together. */
  picked: DocObject[];
  onPick: (objects: DocObject[]) => void;
}) {
  const { t } = useTranslation();
  const [objects, setObjects] = useState<DocObject[] | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'docObjects' }).then((r) => {
      if (!live || !r?.objects) return;
      setObjects(r.objects);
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
  const nameOf = (o: DocObject) => o.name || t(`pictureStyles.object.${o.kind}`, { n: o.number });
  const label = (o: DocObject, change: { name?: string; hidden?: boolean }) =>
    run({
      cmd: 'setDrawingLabel',
      para: o.selection.anchor.p,
      at: o.selection.anchor.o,
      ...change,
    });
  const isPicked = (o: DocObject) => picked.some((p) => keyOf(p) === keyOf(o));
  const choose = (o: DocObject, more: boolean) => {
    if (!more) {
      onPick([]);
      run({ cmd: 'selectDrawing', selection: o.selection });
    } else if (picked.length > 0 || current) {
      onPick(togglePick(picked, o, current));
    } else {
      onPick([o]);
      run({ cmd: 'selectDrawing', selection: o.selection });
    }
  };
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
            <li key={keyOf(o)} data-selected={picked.length > 0 ? isPicked(o) : o.selected}>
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
                  onClick={(e) => choose(o, e.ctrlKey || e.metaKey)}
                  onDoubleClick={() => setRenaming(keyOf(o))}
                  onKeyDown={(e) => {
                    if (e.key === 'F2') setRenaming(keyOf(o));
                  }}
                >
                  <span>{nameOf(o)}</span>
                  {o.alt && <span className={styles.alt}>{o.alt}</span>}
                </button>
              )}
              {o.floating && (
                <button
                  type="button"
                  className={styles.eye}
                  data-testid="selection-eye"
                  aria-label={t(`pictureStyles.${o.hidden ? 'show' : 'hide'}`, { name: nameOf(o) })}
                  title={t(`pictureStyles.${o.hidden ? 'show' : 'hide'}`, { name: nameOf(o) })}
                  onClick={() => label(o, { hidden: !o.hidden })}
                >
                  {o.hidden ? <EyeOff size={14} aria-hidden /> : <Eye size={14} aria-hidden />}
                </button>
              )}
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
