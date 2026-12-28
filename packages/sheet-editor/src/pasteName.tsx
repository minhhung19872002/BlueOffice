/** Paste Name (F3): a name of the workbook into the formula, or the list of them into cells. */
import { useTranslation } from '@blueoffice/i18n';
import type { DefinedNameInfo, SheetHost } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './sheetDialogs.module.css';

export function PasteNameDialog({
  host,
  sheet,
  onPick,
  onList,
  onClose,
}: {
  host: SheetHost;
  sheet: number;
  onPick: (name: string) => void;
  /** Writes the names and what they stand for into the cells; left out while typing. */
  onList: ((names: readonly DefinedNameInfo[]) => void) | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [names, setNames] = useState<readonly DefinedNameInfo[]>([]);
  const [at, setAt] = useState(0);
  useEffect(() => {
    let live = true;
    host.exec<DefinedNameInfo[]>({ cmd: 'nameList' }).then(
      (all) => {
        // The name of this sheet goes before the same one of the workbook.
        const here = all.filter(
          (n) =>
            n.scope === sheet ||
            (n.scope === null && !all.some((o) => o.scope === sheet && o.name === n.name)),
        );
        if (live) setNames(here.sort((a, b) => a.name.localeCompare(b.name)));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [host, sheet]);
  const picked = names[at];
  const ok = () => picked && onPick(picked.name);
  return (
    <Dialog
      open
      dense
      width={320}
      title={t('sheetKeys.pasteName.title')}
      testId="paste-name"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <>
          {onList && (
            <DialogButton
              text={t('sheetKeys.pasteName.list')}
              testId="paste-name-list"
              disabled={!names.length}
              onClick={() => onList(names)}
            />
          )}
          <DialogButtons
            testId="paste-name-ok"
            okDisabled={!picked}
            onOk={ok}
            onCancel={onClose}
            ok={t('sheetDlg.ok')}
            cancel={t('sheetDlg.cancel')}
          />
        </>
      }
    >
      <label className={styles.column}>
        {t('sheetKeys.pasteName.names')}
        <select
          size={8}
          data-testid="paste-name-names"
          value={at}
          onChange={(e) => setAt(Number(e.target.value))}
          onDoubleClick={ok}
        >
          {names.map((n, i) => (
            <option key={`${n.scope}|${n.name}`} value={i} title={n.refersTo}>
              {n.name}
            </option>
          ))}
        </select>
      </label>
    </Dialog>
  );
}
