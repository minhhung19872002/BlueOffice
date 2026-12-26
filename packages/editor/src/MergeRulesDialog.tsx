/**
 * The merge rules of the document (DOC-MERGE-001): rules such as SKIPIF, NEXT, SET and ASK show
 * nothing in the text; here they are listed in document order, found and removed.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MergeRuleItem } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './Editor.module.css';

export function MergeRulesDialog({
  run,
  onClose,
}: {
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [rules, setRules] = useState<MergeRuleItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void run({ cmd: 'mergeRules' }).then((r) => {
      if (live) setRules(r?.mergeOut?.rules ?? []);
    });
    return () => {
      live = false;
    };
  }, [run]);
  const goTo = async (r: MergeRuleItem) => {
    const at = { p: r.para, o: r.at };
    await run({ cmd: 'setSelection', selection: { anchor: at, focus: at } });
    onClose();
  };
  const remove = async (r: MergeRuleItem) => {
    const out = await run({ cmd: 'mergeRemoveRule', para: r.para, nth: r.nth });
    setError(out?.error ?? null);
    if (out?.mergeOut?.rules) setRules(out.mergeOut.rules);
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('mailMerge.rulesList.title')}
      testId="merge-rules"
      footer={
        <button type="button" className={styles.dialogButton} onClick={onClose}>
          {t('common.close')}
        </button>
      }
    >
      {rules?.length === 0 && <p>{t('mailMerge.rulesList.none')}</p>}
      {!!rules?.length && (
        <ol className={styles.reviewList}>
          {rules.map((r) => (
            <li
              key={`${r.para}:${r.nth}`}
              className={styles.menuRow}
              data-testid="merge-rules-item"
            >
              <code>{r.code}</code>
              {r.hidden && <small>{t('mailMerge.rulesList.hidden')}</small>}
              <button
                type="button"
                className={styles.dialogButton}
                aria-label={t('mailMerge.rulesList.goToNamed', { code: r.code })}
                data-testid="merge-rules-goto"
                onClick={() => void goTo(r)}
              >
                {t('mailMerge.rulesList.goTo')}
              </button>
              <button
                type="button"
                className={styles.dialogButton}
                aria-label={t('mailMerge.rulesList.removeNamed', { code: r.code })}
                data-testid="merge-rules-remove"
                onClick={() => void remove(r)}
              >
                {t('mailMerge.rulesList.remove')}
              </button>
            </li>
          ))}
        </ol>
      )}
      {error && (
        <div role="alert" data-testid="merge-rules-error">
          {error}
        </div>
      )}
    </Dialog>
  );
}
