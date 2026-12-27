import { useTranslation } from '@blueoffice/i18n';
import type { AutoCorrectOptions, EditCommand, EditResult } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import ac from './AutoCorrectDialog.module.css';
import { saveAutoCorrect } from './AutoCorrectDialog';
import styles from './Editor.module.css';

/** The options of an engine that knows the lists of Math AutoCorrect. */
type Options = AutoCorrectOptions &
  Required<
    Pick<AutoCorrectOptions, 'mathReplace' | 'mathOutside' | 'mathEntries' | 'mathFunctions'>
  >;

/** Math AutoCorrect: what is replaced while an equation is typed, and the names that are functions
 * there (Recognized Functions). */
export function MathAutoCorrectDialog({
  run,
  onClose,
}: {
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const key = (k: string) => t(`mathAutoCorrect.${k}`);
  const [opts, setOpts] = useState<Options | null>(null);
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [name, setName] = useState('');

  useEffect(() => {
    let live = true;
    void run({ cmd: 'autoCorrect' }).then((r) => {
      const o = r?.autocorrect;
      if (live && o) {
        setOpts({
          ...o,
          mathReplace: o.mathReplace ?? true,
          mathOutside: o.mathOutside ?? false,
          mathEntries: o.mathEntries ?? [],
          mathFunctions: o.mathFunctions ?? [],
        });
      }
    });
    return () => {
      live = false;
    };
  }, [run]);
  if (!opts) return null;

  const patch = (p: Partial<Options>) => setOpts({ ...opts, ...p });
  const typed = from.trim();
  const listed = opts.mathEntries.find((e) => e.from === typed);
  const add = () => {
    if (!typed || !to) return;
    const rest = opts.mathEntries.filter((e) => e.from !== typed);
    patch({ mathEntries: [...rest, { from: typed, to }] });
    setFrom('');
    setTo('');
  };
  const fn = name.trim();
  const known = opts.mathFunctions.includes(fn);
  const addName = () => {
    if (!/^[A-Za-z]+$/.test(fn) || known) return;
    patch({ mathFunctions: [...opts.mathFunctions, fn].sort((a, b) => a.localeCompare(b)) });
    setName('');
  };
  const ok = async () => {
    await run({ cmd: 'autoCorrect', options: opts });
    saveAutoCorrect(opts);
    onClose();
  };
  const entries = opts.mathEntries.filter((e) => !typed || e.from.includes(typed));

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={key('title')}
      width={520}
      testId="math-autocorrect-dialog"
      footer={
        <>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="math-autocorrect-ok"
            onClick={() => void ok()}
          >
            {t('autoCorrect.ok')}
          </button>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('autoCorrect.cancel')}
          </button>
        </>
      }
    >
      <div className={ac.rules}>
        <label>
          <input
            type="checkbox"
            data-testid="math-autocorrect-outside"
            checked={opts.mathOutside}
            disabled={!opts.mathReplace}
            onChange={(e) => patch({ mathOutside: e.target.checked })}
          />
          <span>{key('outside')}</span>
        </label>
        <label>
          <input
            type="checkbox"
            data-testid="math-autocorrect-replace"
            checked={opts.mathReplace}
            onChange={(e) => patch({ mathReplace: e.target.checked })}
          />
          <span>{key('replace')}</span>
        </label>
      </div>
      <div className={ac.addRow}>
        <input
          aria-label={t('autoCorrect.from')}
          placeholder={t('autoCorrect.from')}
          data-testid="math-autocorrect-from"
          value={from}
          onChange={(e) => {
            setFrom(e.target.value);
            const hit = opts.mathEntries.find((x) => x.from === e.target.value.trim());
            if (hit) setTo(hit.to);
          }}
        />
        <input
          aria-label={t('autoCorrect.to')}
          placeholder={t('autoCorrect.to')}
          data-testid="math-autocorrect-to"
          value={to}
          onChange={(e) => setTo(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && add()}
        />
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="math-autocorrect-add"
          disabled={!typed || !to || listed?.to === to}
          onClick={add}
        >
          {listed ? key('change') : t('autoCorrect.add')}
        </button>
      </div>
      <ul className={ac.entries} data-testid="math-autocorrect-entries">
        {entries.map((e) => (
          <li key={e.from}>
            <span>{e.from}</span>
            <span>{e.to}</span>
            <button
              type="button"
              aria-label={`${t('autoCorrect.remove')} ${e.from}`}
              onClick={() =>
                patch({ mathEntries: opts.mathEntries.filter((x) => x.from !== e.from) })
              }
            >
              {t('autoCorrect.remove')}
            </button>
          </li>
        ))}
      </ul>
      <div className={ac.section}>{key('functions')}</div>
      <div className={ac.addRow}>
        <input
          aria-label={key('function')}
          placeholder={key('function')}
          data-testid="math-function-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && addName()}
        />
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="math-function-add"
          disabled={!/^[A-Za-z]+$/.test(fn) || known}
          onClick={addName}
        >
          {t('autoCorrect.add')}
        </button>
      </div>
      <ul className={ac.entries} data-testid="math-functions">
        {opts.mathFunctions.map((f) => (
          <li key={f}>
            <span>{f}</span>
            <span />
            <button
              type="button"
              aria-label={`${t('autoCorrect.remove')} ${f}`}
              onClick={() => patch({ mathFunctions: opts.mathFunctions.filter((x) => x !== f) })}
            >
              {t('autoCorrect.remove')}
            </button>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
