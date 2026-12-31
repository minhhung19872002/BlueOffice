/** Help on one function: how it is written, what it does and what each argument is. */
import { useTranslation } from '@blueoffice/i18n';
import { Dialog } from '@blueoffice/ui';
import css from './functionDialogs.module.css';
import { argumentWord, describe, functionInfo, helpKey } from './functionInfo';
import styles from './SheetEditor.module.css';

export function FunctionHelp({ name, onClose }: { name: string; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const info = functionInfo(name);
  const own = info?.group === 'user';
  const params = [...(info?.fixed ?? []), ...(info?.tail ?? [])];
  return (
    <Dialog
      open
      width={520}
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetDlg.fn.helpTitle', { name })}
      testId="function-help-dialog"
      footer={
        <button type="button" className={styles.btnPrimary} onClick={onClose}>
          {t('sheetEditor.dlg.close')}
        </button>
      }
    >
      <p>{describe(t, name)}</p>
      <p>
        <code>{`=${name}(${(info?.words ?? ['…'])
          .map((w) => (own ? w : argumentWord(t, w)))
          .join(', ')})`}</code>
      </p>
      {params.length > 0 && (
        <dl className={css.params}>
          {params.map((p) => {
            const key = `sheetFnHelp.arg.${helpKey(p.name)}`;
            return (
              <div key={p.name}>
                <dt>
                  <strong>{own ? p.name : argumentWord(t, p.name)}</strong>{' '}
                  <span className={css.need}>
                    ({t(p.optional ? 'sheetDlg.fn.optional' : 'sheetDlg.fn.required')})
                  </span>
                </dt>
                {!own && i18n.exists(key) && <dd>{t(key)}</dd>}
              </div>
            );
          })}
        </dl>
      )}
      {!!info?.repeat.length && <p>{t('sheetDlg.fn.repeats')}</p>}
    </Dialog>
  );
}
