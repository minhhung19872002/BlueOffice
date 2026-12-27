/**
 * Apply Names (Formulas ▸ Define Name ▾): the references of the selected formulas, or of the
 * whole sheet when one cell is selected, become the names that stand for the same cells.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { DefinedNameInfo, SheetHost, SheetRange } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import css from './audit.module.css';
import styles from './SheetEditor.module.css';

const keyOf = (n: DefinedNameInfo) => `${n.scope ?? ''}|${n.name}`;

export function ApplyNamesDialog({
  host,
  sheet,
  range,
  onClose,
  onDone,
  onApplied,
  fail,
}: {
  host: SheetHost;
  sheet: number;
  range: SheetRange;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  /** Told how many formulas changed. */
  onApplied: (changed: number) => void;
  fail: (e: unknown) => void;
}) {
  const { t } = useTranslation();
  const [names, setNames] = useState<DefinedNameInfo[]>([]);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const [ignoreAbsolute, setIgnoreAbsolute] = useState(true);
  const [useRowColumn, setUseRowColumn] = useState(true);
  const [omitColumn, setOmitColumn] = useState(true);
  const [omitRow, setOmitRow] = useState(true);
  const [columnFirst, setColumnFirst] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    let live = true;
    void host.exec<DefinedNameInfo[]>({ cmd: 'nameList' }).then((list) => {
      if (!live) return;
      // Names of other sheets stand for nothing here.
      const here = list.filter((n) => n.scope === null || n.scope === sheet);
      setNames(here);
      setPicked(new Set(here.map(keyOf)));
    }, fail);
    return () => {
      live = false;
    };
  }, [host, sheet, fail]);

  const ok = async () => {
    try {
      const { changed } = await host.exec<{ changed: number }>({
        cmd: 'applyNames',
        sheet,
        range,
        names: names
          .filter((n) => picked.has(keyOf(n)))
          .map((n) => ({ name: n.name, scope: n.scope })),
        ignoreAbsolute,
        useRowColumn,
        omitColumn,
        omitRow,
        columnFirst,
      });
      await onDone();
      onApplied(changed);
      onClose();
    } catch (e) {
      if (String(e).includes('applyNames: none')) setError(t('sheetNames.apply.none'));
      else fail(e);
    }
  };
  const check = (id: string, on: boolean, set: (on: boolean) => void, off = false) => (
    <label className={styles.check}>
      <input
        type="checkbox"
        data-testid={`apply-names-${id}`}
        checked={on}
        disabled={off}
        onChange={(e) => set(e.target.checked)}
      />
      {t(`sheetNames.apply.${id}`)}
    </label>
  );
  const order = (first: boolean) => (
    <label className={styles.check}>
      <input
        type="radio"
        name="apply-names-order"
        data-testid={`apply-names-${first ? 'columnRow' : 'rowColumn'}`}
        checked={columnFirst === first}
        disabled={!useRowColumn}
        onChange={() => setColumnFirst(first)}
      />
      {t(`sheetNames.apply.${first ? 'columnRow' : 'rowColumn'}`)}
    </label>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('sheetNames.apply.title')}
      testId="apply-names"
      footer={
        <>
          <button type="button" className={styles.btn} onClick={onClose}>
            {t('sheetEditor.dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.btnPrimary}
            data-testid="apply-names-ok"
            disabled={picked.size === 0}
            onClick={() => void ok()}
          >
            {t('sheetEditor.dlg.ok')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        <label className={styles.stacked}>
          <span>{t('sheetNames.apply.names')}</span>
          <select
            multiple
            size={8}
            data-testid="apply-names-list"
            value={[...picked]}
            onChange={(e) => {
              setPicked(new Set([...e.target.selectedOptions].map((o) => o.value)));
              setError('');
            }}
          >
            {names.map((n) => (
              <option key={keyOf(n)} value={keyOf(n)}>
                {n.name}
              </option>
            ))}
          </select>
        </label>
        {check('ignoreAbsolute', ignoreAbsolute, setIgnoreAbsolute)}
        {check('useRowColumn', useRowColumn, setUseRowColumn)}
        {check('omitColumn', omitColumn, setOmitColumn, !useRowColumn)}
        {check('omitRow', omitRow, setOmitRow, !useRowColumn)}
        <fieldset className={css.group}>
          <legend>{t('sheetNames.apply.order')}</legend>
          {order(false)}
          {order(true)}
        </fieldset>
        {error && (
          <p role="alert" className={styles.error} data-testid="apply-names-error">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}
