import { useCallback, useMemo, useRef, useState } from 'react';
import styles from './Editor.module.css';

/** The recovery copies cannot be written at the moment. */
export interface CopyTrouble {
  /** There is no room left. */
  full: boolean;
  /** When the copy was stored that is still there; `null`: there is none of these changes. */
  last: Date | null;
}

/** The desktop shell's word for it (`cache_put`, `copy_store`), and that of a browser. */
function isFull(e: unknown): boolean {
  return String(e).includes('disk:full') || (e instanceof Error && e.name === 'QuotaExceededError');
}

/** What became of the copies, for {@link CopyNotice}. */
export function useCopyTrouble() {
  const [trouble, setTrouble] = useState<CopyTrouble | null>(null);
  const stored = useRef<Date | null>(null);
  /** A copy was stored. */
  const kept = useCallback(() => {
    stored.current = new Date();
    setTrouble(null);
  }, []);
  const failed = useCallback((e: unknown) => {
    const full = isFull(e);
    const last = stored.current;
    // The same again: nothing is drawn or read out anew.
    setTrouble((now) => (now?.full === full ? now : { full, last }));
  }, []);
  /** The changes are saved or given up, their copy is gone. */
  const none = useCallback(() => {
    stored.current = null;
    setTrouble(null);
  }, []);
  return useMemo(() => ({ trouble, kept, failed, none }), [trouble, kept, failed, none]);
}

/** Says that changes are in no recovery copy, until one is stored again. */
export function CopyNotice({
  trouble,
  language,
  t,
}: {
  trouble: CopyTrouble | null;
  language?: string;
  t: (key: string, options?: Record<string, unknown>) => string;
}) {
  if (!trouble) return null;
  const { full, last } = trouble;
  const time = last?.toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' });
  return (
    <section className={styles.recoveryBar} role="alert" data-testid="copy-failed">
      <div>
        <span>
          {t(full ? 'recovery.full' : 'recovery.failed')}{' '}
          {time ? t('recovery.last', { time }) : t('recovery.noLast')}
        </span>
      </div>
    </section>
  );
}
