/**
 * What happens to an entry that breaks the validation rule of its cell (§18.3.1.32 errorStyle):
 * stop – edit again or give up; warning – keep, edit again or give up; information – keep or
 * give up.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { Rejection } from '@blueoffice/platform';
import { useCallback, useState } from 'react';
import { MessageBox, type MessageChoice } from './messageBox';

export type EntryAnswer = 'keep' | 'edit' | 'drop';

interface Asked {
  refused: Rejection;
  answer: (a: EntryAnswer) => void;
}

export function useEntryQuestion() {
  const [asked, setAsked] = useState<Asked | null>(null);
  const ask = useCallback(
    (refused: Rejection) =>
      new Promise<EntryAnswer>((resolve) => {
        setAsked({
          refused,
          answer: (a) => {
            setAsked(null);
            resolve(a);
          },
        });
      }),
    [],
  );
  return { asked, ask };
}

export function EntryQuestion({ asked }: { asked: Asked | null }) {
  const { t } = useTranslation();
  if (!asked) return null;
  const { refused, answer } = asked;
  const choice = (id: EntryAnswer, label: string): MessageChoice => ({
    id,
    label: t(label),
    run: () => answer(id),
  });
  const cancel = choice('drop', 'sheetDlg.cancel');
  const message = refused.message || t('sheetEditor.dv.invalidMessage');
  const warning = refused.style === 'warning';
  return (
    <MessageBox
      title={refused.title || t('sheetEditor.dv.invalidTitle')}
      text={warning ? t('sheetDlg.dv.entry.warning', { message }) : message}
      testId="dv-entry"
      choices={
        warning
          ? [choice('keep', 'sheetDlg.yes'), choice('edit', 'sheetDlg.no'), cancel]
          : refused.style === 'information'
            ? [choice('keep', 'sheetDlg.ok'), cancel]
            : [choice('edit', 'sheetDlg.dv.entry.edit'), cancel]
      }
    />
  );
}
