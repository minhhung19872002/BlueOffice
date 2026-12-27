/**
 * Paste Special and the Paste menu: one side of the copied cells, an operation with the cells
 * already there, blanks skipped, rows and columns swapped, or links to the copied cells.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { PasteAspect, SheetCommand } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
} from '@blueoffice/ui';
import { useState } from 'react';
import { sheetPasteCommand, type SheetPasteBase } from './pasteOptions';
import styles from './sheetDialogs.module.css';

/** What is pasted, in the two columns of the dialog. */
export const PASTE_KINDS = [
  'all',
  'formulas',
  'values',
  'formats',
  'comments',
  'validation',
  'sourceTheme',
  'noBorders',
  'widths',
  'formulasNumbers',
  'valuesNumbers',
  'mergeRules',
] as const;
export type PasteKind = (typeof PASTE_KINDS)[number];

export const PASTE_OPERATIONS = ['none', 'add', 'subtract', 'multiply', 'divide'] as const;
export type PasteOperation = (typeof PASTE_OPERATIONS)[number];

export interface PasteChoice {
  /** The Paste menu has more: links, values with all formats, pictures of the cells. */
  kind: PasteKind | 'link' | 'valuesFormats' | 'picture' | 'linkedPicture';
  operation?: PasteOperation;
  skipBlanks?: boolean;
  transpose?: boolean;
  /** Chosen in the dialog: no pictures, charts and shapes come along (the menu brings them). */
  cellsOnly?: boolean;
}

const ASPECTS: Partial<Record<PasteChoice['kind'], PasteAspect>> = {
  comments: 'comments',
  validation: 'validation',
  widths: 'widths',
  link: 'link',
};

/** The commands of a choice, to run as one undo step. */
export function pasteCommands(choice: PasteChoice, base: SheetPasteBase): SheetCommand[] {
  const { kind, transpose = false, skipBlanks = false, operation = 'none' } = choice;
  const aspect = (a: PasteAspect): SheetCommand => ({
    cmd: 'pasteAspect',
    ...base,
    aspect: a,
    transpose,
  });
  const own = ASPECTS[kind];
  if (own) return [aspect(own)];
  const cells = (mode: 'all' | 'values' | 'formulas' | 'formats'): SheetCommand => ({
    ...(sheetPasteCommand(mode, base) as Extract<SheetCommand, { cmd: 'paste' }>),
    transpose,
    skipBlanks,
    noBorders: kind === 'noBorders',
    mergeRules: kind === 'mergeRules',
    ...(choice.cellsOnly ? { cellsOnly: true } : {}),
    ...(operation === 'none' || mode === 'formats' ? {} : { operation }),
  });
  switch (kind) {
    case 'values':
    case 'formulas':
    case 'formats':
      return [cells(kind)];
    case 'formulasNumbers':
      return [cells('formulas'), aspect('numberFormats')];
    case 'valuesNumbers':
      return [cells('values'), aspect('numberFormats')];
    case 'valuesFormats':
      return [cells('values'), cells('formats')];
    default:
      return [cells('all')];
  }
}

export function PasteSpecialDialog({
  onClose,
  onPaste,
}: {
  onClose: () => void;
  onPaste: (choice: PasteChoice) => void;
}) {
  const { t } = useTranslation();
  const [kind, setKind] = useState<PasteKind>('all');
  const [operation, setOperation] = useState<PasteOperation>('none');
  const [skipBlanks, setSkip] = useState(false);
  const [transpose, setTranspose] = useState(false);
  const done = (choice: PasteChoice) => {
    onClose();
    onPaste(choice);
  };
  const half = Math.ceil(PASTE_KINDS.length / 2);
  // Nothing is calculated with notes, rules, widths or formats alone.
  const plain = kind === 'formats' || !!ASPECTS[kind];
  return (
    <Dialog
      open
      dense
      width={440}
      title={t('sheetEditor.pasteSpecial.title')}
      testId="paste-special"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="paste-special-ok"
          onOk={() =>
            done({
              kind,
              operation: plain ? 'none' : operation,
              skipBlanks,
              transpose,
              cellsOnly: true,
            })
          }
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        >
          <DialogButton
            text={t('sheetDlg.paste.link')}
            testId="paste-special-link"
            onClick={() => done({ kind: 'link', transpose })}
          />
        </DialogButtons>
      }
    >
      <DialogGroup title={t('sheetDlg.paste.what')}>
        <div className={styles.row} role="radiogroup" aria-label={t('sheetDlg.paste.what')}>
          {[PASTE_KINDS.slice(0, half), PASTE_KINDS.slice(half)].map((kinds, c) => (
            <div key={c} className={styles.column}>
              {kinds.map((k) => (
                <DialogField key={k} reverse text={t(`sheetDlg.paste.kinds.${k}`)}>
                  <input
                    type="radio"
                    name="paste-mode"
                    data-testid={`paste-special-${k}`}
                    data-autofocus={k === 'all' || undefined}
                    checked={kind === k}
                    onChange={() => setKind(k)}
                  />
                </DialogField>
              ))}
            </div>
          ))}
        </div>
      </DialogGroup>
      <DialogGroup title={t('sheetDlg.paste.operation')}>
        <div className={styles.row} role="radiogroup" aria-label={t('sheetDlg.paste.operation')}>
          {[PASTE_OPERATIONS.slice(0, 3), PASTE_OPERATIONS.slice(3)].map((ops, c) => (
            <div key={c} className={styles.column}>
              {ops.map((o) => (
                <DialogField key={o} reverse text={t(`sheetDlg.paste.operations.${o}`)}>
                  <input
                    type="radio"
                    name="paste-operation"
                    data-testid={`paste-special-${o}`}
                    disabled={plain}
                    checked={(plain ? 'none' : operation) === o}
                    onChange={() => setOperation(o)}
                  />
                </DialogField>
              ))}
            </div>
          ))}
        </div>
      </DialogGroup>
      <div className={styles.row}>
        <DialogCheck
          text={t('sheetDlg.paste.skipBlanks')}
          testId="paste-special-skip"
          checked={skipBlanks}
          onChange={setSkip}
        />
        <DialogCheck
          text={t('sheetDlg.paste.transpose')}
          testId="paste-special-transpose"
          checked={transpose}
          onChange={setTranspose}
        />
      </div>
    </Dialog>
  );
}
