/** A question or a message over a dialog: a text and its buttons. */
import { useTranslation } from '@blueoffice/i18n';
import { Dialog, DialogButton } from '@blueoffice/ui';
import styles from './sheetDialogs.module.css';

export interface MessageChoice {
  id: string;
  label: string;
  run: () => void;
}

/** `choices`: the first is the default (Enter). Escape and × do the last. */
export function MessageBox({
  title,
  text,
  choices,
  testId,
}: {
  title: string;
  text: string;
  choices: readonly MessageChoice[];
  testId: string;
}) {
  const last = choices[choices.length - 1];
  return (
    <Dialog
      open
      dense
      width={400}
      title={title}
      testId={testId}
      onOpenChange={(o) => !o && last?.run()}
      footer={choices.map((c, i) => (
        <span key={c.id} data-first={i === 0 || undefined}>
          <DialogButton text={c.label} testId={`${testId}-${c.id}`} onClick={c.run} />
        </span>
      ))}
    >
      <p className={styles.text} role="alert">
        {text}
      </p>
    </Dialog>
  );
}

/** A message that is only read. */
export function Notice({
  title,
  text,
  onClose,
  testId,
}: {
  title: string;
  text: string;
  onClose: () => void;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <MessageBox
      title={title}
      text={text}
      testId={testId}
      choices={[{ id: 'ok', label: t('sheetDlg.ok'), run: onClose }]}
    />
  );
}
