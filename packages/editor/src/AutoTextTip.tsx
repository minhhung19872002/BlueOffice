import { useTranslation } from '@blueoffice/i18n';
import type { BlockInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { useCallback, useEffect, useRef, useState } from 'react';
import { blockLabel } from './builtinBlocks';
import type { ToClient } from './ControlInPlace';
import styles from './Editor.module.css';

const OFF_KEY = 'blueoffice.doc.autoTextTips';
/** Pause in typing after which the engine is asked (typing itself never waits for it). */
const PAUSE_MS = 120;

/** Suggestions of AutoText while typing are on unless the user turned them off. */
export function autoTextTipsOn(): boolean {
  try {
    return localStorage.getItem(OFF_KEY) !== 'off';
  } catch {
    return true;
  }
}

export function setAutoTextTips(on: boolean): void {
  try {
    if (on) localStorage.removeItem(OFF_KEY);
    else localStorage.setItem(OFF_KEY, 'off');
  } catch {
    // Storage is not available: the choice lasts as long as the page.
  }
}

interface Runner {
  run(cmd: EditCommand): Promise<EditResult | null>;
  query(cmd: EditCommand): Promise<EditResult | null>;
}

/** What the tip needs to know of an input event. */
interface TypedEvent {
  type: string;
  text?: string;
  key?: string;
  ctrl?: boolean;
  shift?: boolean;
  alt?: boolean;
}

export interface AutoTextTipState {
  tip: BlockInfo | null;
  /** Sees every input event first; `true`: the key was for the tip, the document gets nothing. */
  onInput: (e: TypedEvent) => boolean;
  /** Insert the suggested block; `false`: nothing is suggested. */
  accept: () => boolean;
  dismiss: () => void;
}

/**
 * AutoComplete of AutoText names: once four characters of a name are typed and typing pauses, the
 * entry is suggested; Enter or F3 inserts it, Esc or any other input drops the suggestion.
 */
export function useAutoTextTip(runner: () => Runner | null | undefined): AutoTextTipState {
  const [tip, setTip] = useState<BlockInfo | null>(null);
  const shown = useRef<BlockInfo | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  /** Input events so far: an answer to an older one is dropped. */
  const turn = useRef(0);
  const runnerRef = useRef(runner);
  useEffect(() => {
    runnerRef.current = runner;
  }, [runner]);
  const show = useCallback((b: BlockInfo | null) => {
    if (shown.current === b) return;
    shown.current = b;
    setTip(b);
  }, []);
  const dismiss = useCallback(() => {
    turn.current += 1;
    clearTimeout(timer.current);
    show(null);
  }, [show]);
  const accept = useCallback(() => {
    if (!shown.current) return false;
    dismiss();
    void runnerRef.current()?.run({ cmd: 'acceptAutoText' });
    return true;
  }, [dismiss]);
  const onInput = useCallback(
    (e: TypedEvent) => {
      if (shown.current && e.type === 'key' && !e.ctrl && !e.shift && !e.alt) {
        if (e.key === 'Enter') return accept();
        if (e.key === 'Escape') {
          dismiss();
          return true;
        }
      }
      dismiss();
      if (e.type === 'insert' && e.text?.trim() && autoTextTipsOn()) {
        const mine = turn.current;
        timer.current = setTimeout(() => {
          void runnerRef
            .current()
            ?.query({ cmd: 'buildingBlocks', tip: true })
            .then((r) => {
              if (turn.current === mine) show(r?.autoTextTip ?? null);
            });
        }, PAUSE_MS);
      }
      return false;
    },
    [accept, dismiss, show],
  );
  useEffect(() => () => clearTimeout(timer.current), []);
  return { tip, onInput, accept, dismiss };
}

/** The suggestion above the caret; a click inserts it too. */
export function AutoTextTip({
  tip,
  caret,
  toClient,
  onAccept,
}: {
  tip: BlockInfo;
  caret: EditResult['caret'];
  toClient: ToClient;
  onAccept: () => void;
}) {
  const { t } = useTranslation();
  const box = caret && toClient({ page: caret.page, x: caret.x, y: caret.y, w: 0, h: caret.h });
  if (!box) return null;
  const preview = (tip.text || blockLabel(tip, t)).slice(0, 60);
  return (
    <div
      role="status"
      className={styles.autoTextTip}
      data-testid="autotext-tip"
      style={{ left: box.left, top: box.top - 32 }}
      onMouseDown={(e) => {
        e.preventDefault();
        onAccept();
      }}
    >
      {t('blocks.tip', { text: preview })}
    </div>
  );
}
