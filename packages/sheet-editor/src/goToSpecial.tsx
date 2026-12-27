/** Go To Special: selects the cells of a kind (Home › Find & Select, or Special in Go To). */
import { useTranslation } from '@blueoffice/i18n';
import type { SpecialKind, ValueKind } from '@blueoffice/platform';
import { Dialog, DialogButtons, DialogCheck, DialogField, DialogGroup } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './sheetDialogs.module.css';

export interface SpecialChoice {
  kind: SpecialKind | 'currentRegion' | 'objects';
  values?: Partial<Record<ValueKind, boolean>>;
  same?: boolean;
}

/** The choices in the two columns of the dialog. */
const COLUMNS: readonly (readonly SpecialChoice['kind'][])[] = [
  ['comments', 'constants', 'formulas', 'blanks', 'currentRegion', 'currentArray', 'objects'],
  [
    'rowDifferences',
    'columnDifferences',
    'precedents',
    'dependents',
    'lastCell',
    'visible',
    'conditionalFormats',
    'validation',
  ],
];
const VALUES: readonly ValueKind[] = ['numbers', 'text', 'logicals', 'errors'];

export function GoToSpecialDialog({
  onClose,
  onOk,
}: {
  onClose: () => void;
  onOk: (choice: SpecialChoice) => void;
}) {
  const { t } = useTranslation();
  const [kind, setKind] = useState<SpecialChoice['kind']>('comments');
  const [values, setValues] = useState<Record<ValueKind, boolean>>({
    numbers: true,
    text: true,
    logicals: true,
    errors: true,
  });
  const [same, setSame] = useState(false);
  const typed = kind === 'constants' || kind === 'formulas';
  const ruled = kind === 'conditionalFormats' || kind === 'validation';
  const linked = kind === 'precedents' || kind === 'dependents';
  const title = t('sheetDlg.special.title');
  const ok = () =>
    onOk({ kind, ...(typed ? { values } : {}), ...(ruled || linked ? { same } : {}) });
  return (
    <Dialog
      open
      dense
      width={460}
      title={title}
      testId="goto-special"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="goto-special-ok"
          onOk={ok}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        />
      }
    >
      <DialogGroup title={t('sheetDlg.special.select')}>
        <div className={styles.row} role="radiogroup" aria-label={title}>
          {COLUMNS.map((kinds, c) => (
            <div key={c} className={styles.column}>
              {kinds.map((k) => (
                <DialogField key={k} reverse text={t(`sheetDlg.special.kinds.${k}`)}>
                  <input
                    type="radio"
                    name="goto-special"
                    data-testid={`goto-special-${k}`}
                    data-autofocus={k === 'comments' || undefined}
                    checked={kind === k}
                    onChange={() => setKind(k)}
                  />
                </DialogField>
              ))}
            </div>
          ))}
        </div>
      </DialogGroup>
      {typed && (
        <DialogGroup title={t('sheetDlg.special.values')}>
          <div className={styles.row}>
            {VALUES.map((v) => (
              <DialogCheck
                key={v}
                text={t(`sheetDlg.special.valueKinds.${v}`)}
                testId={`goto-special-value-${v}`}
                checked={values[v]}
                onChange={(on) => setValues((x) => ({ ...x, [v]: on }))}
              />
            ))}
          </div>
        </DialogGroup>
      )}
      {(ruled || linked) && (
        <DialogGroup title={t('sheetDlg.special.which')}>
          <div className={styles.row} role="radiogroup" aria-label={t('sheetDlg.special.which')}>
            {[false, true].map((s) => (
              <DialogField
                key={String(s)}
                reverse
                text={t(
                  linked
                    ? `sheetDlg.special.${s ? 'direct' : 'levels'}`
                    : `sheetDlg.special.${s ? 'same' : 'all'}`,
                )}
              >
                <input
                  type="radio"
                  name="goto-special-same"
                  data-testid={`goto-special-${s ? 'same' : 'all'}`}
                  checked={same === s}
                  onChange={() => setSame(s)}
                />
              </DialogField>
            ))}
          </div>
        </DialogGroup>
      )}
    </Dialog>
  );
}
