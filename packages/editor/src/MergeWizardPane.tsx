import { useTranslation } from '@blueoffice/i18n';
import type { MergeState } from '@blueoffice/platform';
import { useState } from 'react';
import styles from './Editor.module.css';
import type { BackstageCommandAccess } from './FileBackstage';

/** What the merge makes (step 1); envelopes and labels open their own dialogs. */
const DOC_TYPES = ['letters', 'email', 'envelopes', 'labels', 'directory'] as const;
type DocType = (typeof DOC_TYPES)[number];

/** Steps of the wizard, in order. */
export const WIZARD_STEPS = ['type', 'recipients', 'write', 'preview', 'complete'] as const;

/** Commands each step offers (run as from the Mailings tab). */
const STEP_COMMANDS: Record<(typeof WIZARD_STEPS)[number], string[]> = {
  type: [],
  recipients: ['mailings.selectRecipients', 'mailings.editRecipients', 'mailings.fromServer'],
  write: [
    'mailings.addressBlock',
    'mailings.greetingLine',
    'mailings.insertField',
    'mailings.matchFields',
  ],
  preview: [
    'mailings.previousRecord',
    'mailings.nextRecord',
    'mailings.findRecipient',
    'mailings.editRecipients',
  ],
  complete: [
    'mailings.finishDocument',
    'mailings.finishPdfs',
    'mailings.finishEmail',
    'mailings.mergePdf',
  ],
};

/**
 * Mailings › Start Mail Merge › Step-by-Step Mail Merge Wizard: a task pane that walks
 * through the merge (type, recipients, writing, preview, completion) with the same
 * commands as the Mailings tab, while the document stays editable.
 */
export function MergeWizardPane({
  merge,
  commands,
}: {
  merge: MergeState | null;
  commands: BackstageCommandAccess;
}) {
  const { t } = useTranslation();
  const [step, setStep] = useState(0);
  const [docType, setDocType] = useState<DocType>('letters');
  const id = WIZARD_STEPS[step] ?? 'type';
  const last = WIZARD_STEPS.length - 1;
  const button = (cmd: string) =>
    commands.has(cmd) && (
      <button
        key={cmd}
        type="button"
        className={styles.dialogButton}
        data-wizard-command={cmd}
        disabled={!commands.enabled(cmd)}
        onClick={() => commands.run(cmd)}
      >
        {t(`commands.${cmd}`)}
      </button>
    );
  return (
    <div className={styles.mergeWizard} data-testid="merge-wizard" data-step={id}>
      <h3>{t(`mergeWizard.steps.${id}`)}</h3>
      {id === 'type' ? (
        <fieldset>
          <legend>{t('mergeWizard.typeLegend')}</legend>
          {DOC_TYPES.map((d) => (
            <label key={d}>
              <input
                type="radio"
                name="merge-wizard-type"
                value={d}
                checked={docType === d}
                onChange={() => setDocType(d)}
              />
              {t(`mergeWizard.types.${d}`)}
            </label>
          ))}
        </fieldset>
      ) : (
        <p className={styles.hint} data-testid="merge-wizard-status">
          {merge
            ? merge.preview !== null && id === 'preview'
              ? t('mergeWizard.previewing', {
                  index: String(merge.preview + 1),
                  count: String(merge.active ?? merge.count),
                })
              : t('mergeWizard.recipients', {
                  count: String(merge.active ?? merge.count),
                  name: merge.name,
                })
            : t('merge.noData')}
        </p>
      )}
      <p className={styles.hint}>{t(`mergeWizard.help.${id}`)}</p>
      {id === 'type' && (docType === 'envelopes' || docType === 'labels') && (
        <div className={styles.mergeWizardCommands}>{button(`mailings.${docType}`)}</div>
      )}
      {id === 'preview' && merge && merge.preview === null && (
        <div className={styles.mergeWizardCommands}>{button('mailings.preview')}</div>
      )}
      <div className={styles.mergeWizardCommands}>{STEP_COMMANDS[id].map(button)}</div>
      <div className={styles.mergeWizardNav}>
        <span>{t('mergeWizard.stepOf', { step: String(step + 1), count: String(last + 1) })}</span>
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="merge-wizard-back"
          disabled={step === 0}
          onClick={() => setStep(step - 1)}
        >
          {t('mergeWizard.back')}
        </button>
        <button
          type="button"
          className={styles.dialogPrimary}
          data-testid="merge-wizard-next"
          disabled={step === last || (id === 'recipients' && !merge)}
          onClick={() => {
            // Step 4 shows a record, as the wizard previews the letters.
            if (WIZARD_STEPS[step + 1] === 'preview' && merge?.preview === null) {
              commands.run('mailings.preview');
            }
            setStep(step + 1);
          }}
        >
          {t('mergeWizard.next')}
        </button>
      </div>
    </div>
  );
}
