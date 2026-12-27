/**
 * The unsaved-changes question of an editor: registers the open document with the window's
 * {@link LeaveGuard} and shows the dialog. Closing the window and replacing the document go
 * through the same guard.
 */
import { LeaveGuard, type LeaveAnswer, type Platform } from '@blueoffice/platform';
import { UnsavedDialog } from '@blueoffice/ui';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

type T = (key: string, options?: Record<string, unknown>) => string;

/** The open document; the values of the latest render are used. */
export interface LeaveDocument {
  /** The name shown in the question. */
  name: string;
  /** It differs from its file. */
  changed: () => boolean;
  /** Something typed is not in the document yet. */
  typing?: () => boolean;
  /** Puts typed text into the document and lets commands on their way finish. */
  idle?: () => Promise<unknown>;
  /** Save as Ctrl+S does. */
  save: () => Promise<unknown>;
  /** The changes are given up. */
  discard?: () => Promise<unknown> | void;
  /** Writes a recovery copy of what is unsaved. */
  keep?: () => Promise<unknown>;
}

export interface LeaveTools {
  /** Whether the open document may be replaced; asks when it has unsaved changes. */
  mayLeave: () => Promise<boolean>;
  /** File › Close: asks, then the shell ends the document. */
  close: () => Promise<void>;
  /** The question is open: the document is not saved, whatever its flag says. */
  asking: boolean;
  /** The question (render it once). */
  dialog: ReactNode;
}

export function useLeave(
  platform: Pick<Platform, 'window' | 'edits'>,
  t: T,
  doc: LeaveDocument,
): LeaveTools {
  const [own] = useState(() => new LeaveGuard());
  const guard = platform.window.leave ?? own;
  const { edits } = platform;
  const latest = useRef(doc);
  useEffect(() => {
    latest.current = doc;
  });
  const [question, setQuestion] = useState<{
    name: string;
    answer: (a: LeaveAnswer) => void;
  } | null>(null);
  useEffect(() => {
    let open: ((a: LeaveAnswer) => void) | null = null;
    const detach = guard.attach(
      {
        name: () => latest.current.name,
        changed: () => latest.current.changed(),
        typing: () => latest.current.typing?.() ?? false,
        idle: () => latest.current.idle?.() ?? Promise.resolve(),
        save: () => latest.current.save(),
        discard: () => latest.current.discard?.(),
        keep: () => latest.current.keep?.() ?? Promise.resolve(),
        ask: (name) =>
          new Promise<LeaveAnswer>((resolve) => {
            open = (a) => {
              open = null;
              setQuestion(null);
              resolve(a);
            };
            setQuestion({ name, answer: open });
          }),
      },
      edits,
    );
    return () => {
      detach();
      open?.('cancel');
    };
  }, [guard, edits]);
  const { window: win } = platform;
  return {
    mayLeave: useCallback(() => guard.mayLeave(), [guard]),
    close: useCallback(async () => {
      if (await guard.mayLeave()) await win.closeDocument?.();
    }, [guard, win]),
    asking: !!question,
    dialog: question && (
      <UnsavedDialog
        labels={{
          title: t('unsaved.title'),
          prompt: t('unsaved.prompt', { name: question.name }),
          detail: t('unsaved.detail'),
          save: t('unsaved.save'),
          dontSave: t('unsaved.dontSave'),
          cancel: t('unsaved.cancel'),
        }}
        onAnswer={question.answer}
      />
    ),
  };
}
