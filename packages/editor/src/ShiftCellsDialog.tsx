import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, TableEdit } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

type Choice = 'side' | 'column' | 'row' | 'wholeColumn';
const CHOICES: Choice[] = ['side', 'column', 'row', 'wholeColumn'];

const EDITS: Record<'insert' | 'delete', Record<Choice, TableEdit>> = {
  insert: {
    side: { kind: 'insertCell', right: false },
    column: { kind: 'insertCellDown' },
    row: { kind: 'insertRow', below: false },
    wholeColumn: { kind: 'insertColumn', right: false },
  },
  delete: {
    side: { kind: 'deleteCell' },
    column: { kind: 'deleteCellUp' },
    row: { kind: 'deleteRow' },
    wholeColumn: { kind: 'deleteColumn' },
  },
};

/** Insert Cells / Delete Cells: where the other cells of the table go. */
export function ShiftCellsDialog({
  insert,
  run,
  onClose,
}: {
  insert: boolean;
  run: (cmd: EditCommand) => Promise<EditResult | null>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const what = insert ? 'insert' : 'delete';
  const [choice, setChoice] = useState<Choice>(insert ? 'column' : 'side');
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t(`shiftCells.${what}.title`)}
      width={300}
      testId="shift-cells"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="shift-cells-ok"
            onClick={() => {
              onClose();
              void run({ cmd: 'tableEdit', edit: EDITS[what][choice] });
            }}
          >
            {t('dlg.ok')}
          </button>
        </>
      }
    >
      <div role="radiogroup" aria-label={t(`shiftCells.${what}.title`)}>
        {CHOICES.map((c) => (
          <label key={c} style={{ display: 'flex', gap: 8, alignItems: 'center', minHeight: 28 }}>
            <input
              type="radio"
              name="shift-cells"
              data-testid={`shift-cells-${c}`}
              data-autofocus={choice === c || undefined}
              checked={choice === c}
              onChange={() => setChoice(c)}
            />
            {t(`shiftCells.${what}.${c}`)}
          </label>
        ))}
      </div>
    </Dialog>
  );
}
