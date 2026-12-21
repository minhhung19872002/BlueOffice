import { useTranslation } from '@blueoffice/i18n';
import type { BookmarkInfo } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './Editor.module.css';

/**
 * A bookmark name: a letter first, then letters, digits or `_`, at most 40 characters
 * (ECMA-376 Part 1, §17.13.6.2 @w:name; the limit other applications keep, [MS-OI29500]).
 */
export function validBookmarkName(name: string): boolean {
  return /^\p{L}[\p{L}\p{N}_]{0,39}$/u.test(name);
}

/** Bookmarks in the dialog's order: by name, or by where they start in the document. */
export function sortBookmarks(list: BookmarkInfo[], by: 'name' | 'location'): BookmarkInfo[] {
  const out = [...list];
  if (by === 'name') out.sort((a, b) => a.name.localeCompare(b.name));
  else out.sort((a, b) => a.start.p - b.start.p || a.start.o - b.start.o);
  return out;
}

/** Insert › Links › Bookmark: add one around the selection, delete one, or go to one. */
export function BookmarkDialog({
  list,
  add,
  remove,
  goTo,
  onClose,
}: {
  list: () => Promise<BookmarkInfo[]>;
  add: (name: string) => Promise<string | null>;
  remove: (name: string) => Promise<void>;
  goTo: (name: string) => Promise<void>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [marks, setMarks] = useState<BookmarkInfo[]>([]);
  const [name, setName] = useState('');
  const [by, setBy] = useState<'name' | 'location'>('name');
  const [hidden, setHidden] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const reload = async () => setMarks(await list());
  useEffect(() => {
    // Load once when the dialog opens.
    let live = true;
    void list().then((m) => {
      if (live) setMarks(m);
    });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const shown = sortBookmarks(
    marks.filter((m) => hidden || !m.hidden),
    by,
  );
  const exists = marks.some((m) => m.name === name);
  const valid = validBookmarkName(name);
  const onAdd = async () => {
    const err = await add(name);
    if (err) {
      setError(err);
      return;
    }
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('bookmark.title')}
      testId="bookmark-dialog"
      footer={
        <>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="bookmark-add"
            disabled={!valid}
            onClick={() => void onAdd()}
          >
            {t('bookmark.add')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="bookmark-delete"
            disabled={!exists}
            onClick={() =>
              void (async () => {
                await remove(name);
                setName('');
                await reload();
              })()
            }
          >
            {t('bookmark.delete')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="bookmark-go-to"
            disabled={!exists}
            onClick={() => void goTo(name)}
          >
            {t('bookmark.goTo')}
          </button>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('bookmark.close')}
          </button>
        </>
      }
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('bookmark.name')}</span>
          <input
            data-testid="bookmark-name"
            value={name}
            maxLength={40}
            onChange={(e) => {
              setName(e.target.value);
              setError(null);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && valid) {
                e.preventDefault();
                void onAdd();
              }
            }}
          />
        </label>
        <label className={styles.field}>
          <span>{t('bookmark.list')}</span>
          <select
            data-testid="bookmark-list"
            size={6}
            value={exists ? name : ''}
            onChange={(e) => setName(e.target.value)}
            onDoubleClick={() => exists && void goTo(name)}
          >
            {shown.map((m) => (
              <option key={m.name} value={m.name}>
                {m.name}
              </option>
            ))}
          </select>
        </label>
        <fieldset className={styles.field}>
          <legend>{t('bookmark.sortBy')}</legend>
          <label>
            <input
              type="radio"
              name="bookmark-sort"
              checked={by === 'name'}
              onChange={() => setBy('name')}
            />
            {t('bookmark.byName')}
          </label>
          <label>
            <input
              type="radio"
              name="bookmark-sort"
              checked={by === 'location'}
              onChange={() => setBy('location')}
            />
            {t('bookmark.byLocation')}
          </label>
        </fieldset>
        <label>
          <input type="checkbox" checked={hidden} onChange={(e) => setHidden(e.target.checked)} />
          {t('bookmark.hidden')}
        </label>
      </div>
      {name !== '' && !valid && (
        <p className={styles.hint} role="status" data-testid="bookmark-invalid">
          {t('bookmark.invalid')}
        </p>
      )}
      {error && (
        <p className={styles.hint} role="status">
          {error}
        </p>
      )}
    </Dialog>
  );
}
