import { Dialog } from './Dialog';
import { Accel } from './DialogParts';
import styles from './DialogParts.module.css';

export type UnsavedAnswer = 'save' | 'discard' | 'cancel';

export interface UnsavedDialogLabels {
  title: string;
  /** The question; names the document. */
  prompt: string;
  /** What happens without saving. */
  detail: string;
  save: string;
  dontSave: string;
  cancel: string;
}

/**
 * The question before unsaved changes are lost: Save (Enter), Don't Save, Cancel. Esc and the
 * close button of the dialog are Cancel, so nothing is lost by pressing a key too many.
 */
export function UnsavedDialog({
  labels,
  onAnswer,
}: {
  labels: UnsavedDialogLabels;
  onAnswer: (answer: UnsavedAnswer) => void;
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onAnswer('cancel');
      }}
      title={labels.title}
      testId="unsaved-dialog"
      footer={
        <div className={styles.buttons}>
          <button
            type="button"
            className={styles.button}
            data-default
            data-autofocus
            data-testid="unsaved-save"
            onClick={() => onAnswer('save')}
          >
            <Accel text={labels.save} />
          </button>
          <button
            type="button"
            className={styles.button}
            data-testid="unsaved-discard"
            onClick={() => onAnswer('discard')}
          >
            <Accel text={labels.dontSave} />
          </button>
          <button
            type="button"
            className={styles.button}
            data-testid="unsaved-cancel"
            onClick={() => onAnswer('cancel')}
          >
            <Accel text={labels.cancel} />
          </button>
        </div>
      }
    >
      <p style={{ margin: 0, overflowWrap: 'anywhere' }}>{labels.prompt}</p>
      <p style={{ margin: 0 }}>{labels.detail}</p>
    </Dialog>
  );
}
