/**
 * AutoRecover of BlueSheet and BlueSlide: a copy of the changed document now and then and when
 * Windows is about to end the session, and the bar that offers the copies an earlier session
 * left behind. (BlueDoc has its own pane over the same {@link AutosaveSlots}.)
 */
import type { Platform } from '@blueoffice/platform';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { autosaveInterval, loadAutosavePref, onAutosavePref } from './autosavePref';
import { AutosaveSlots, type CopyKind, type RecoveryCopy } from './autosaveSlots';
import styles from './Editor.module.css';

/** The open document; the values of the latest render are used. */
export interface RecoverySource {
  /** Its name with the extension of its type. */
  name: string;
  /** It differs from its file (where the platform has no guard to say so). */
  changed: () => boolean;
  /** The file it would be saved as. */
  bytes: () => Promise<Uint8Array>;
  /** Asks about the open document before a copy takes its place. */
  mayLeave: () => Promise<boolean>;
  /** Shows a copy; whether it is the open document now. */
  open: (file: { name: string; bytes: Uint8Array }) => Promise<boolean>;
  fail: (e: unknown) => void;
}

export interface RecoveryTools {
  /** The open document is a copy that is in no file yet. */
  recovered: boolean;
  /** Writes the copy now. */
  keep: () => Promise<void>;
  /** The changes are given up. */
  drop: () => Promise<void>;
  /** Saved: the copy goes, unless something was changed meanwhile. */
  saved: () => Promise<void>;
  /** The copies left behind, for the Info page. */
  copies: { list: () => Promise<RecoveryCopy[]>; open: (copy: RecoveryCopy) => void };
  /** The copies left behind (render it once). */
  bar: ReactNode;
}

/** As office suites do unless the user chose otherwise. */
const EVERY_MS = 10 * 60_000;

export function useRecovery(
  platform: Pick<Platform, 'offline' | 'window'>,
  t: (key: string, options?: Record<string, unknown>) => string,
  kind: CopyKind,
  source: RecoverySource,
  everyMs = EVERY_MS,
): RecoveryTools {
  const [slots] = useState(() => new AutosaveSlots(platform.offline, kind));
  const [copies, setCopies] = useState<RecoveryCopy[]>([]);
  const [recovered, setRecovered] = useState(false);
  const { leave } = platform.window;
  const latest = useRef(source);
  useEffect(() => {
    latest.current = source;
  });
  /** Counts the documents and saves: bytes read before one are not its copy. */
  const turn = useRef(0);
  /** There is a copy of the open document. */
  const written = useRef(false);
  const atRisk = useCallback(() => (leave ? leave.atRisk : latest.current.changed()), [leave]);

  const keep = useCallback(async () => {
    const at = turn.current;
    const { name, bytes } = latest.current;
    const file = await bytes();
    if (turn.current !== at) return;
    written.current = true;
    await slots.write(name, file);
  }, [slots]);
  const drop = useCallback(async () => {
    turn.current++;
    setRecovered(false);
    if (!written.current) return;
    written.current = false;
    await slots.drop();
  }, [slots]);
  const saved = useCallback(async () => {
    setRecovered(false);
    if (!atRisk()) await drop();
  }, [atRisk, drop]);
  const offer = useCallback(async () => setCopies(await slots.leftovers()), [slots]);

  useEffect(() => {
    const release = slots.hold();
    void slots.leftovers().then(setCopies, () => {});
    return release;
  }, [slots]);

  const [pref, setPref] = useState(loadAutosavePref);
  useEffect(() => onAutosavePref(() => setPref(loadAutosavePref())), []);
  const every = autosaveInterval(pref, everyMs);
  useEffect(() => {
    if (!every) return;
    let busy = false;
    const timer = setInterval(() => {
      if (busy || !atRisk()) return;
      busy = true;
      void keep()
        .catch(() => {})
        .finally(() => {
          busy = false;
        });
    }, every);
    return () => clearInterval(timer);
  }, [every, atRisk, keep]);

  const restore = async (copy: RecoveryCopy) => {
    const kept = await slots.read(copy.id);
    if (kept && (await latest.current.mayLeave())) {
      if (!(await latest.current.open(kept))) return;
      turn.current++;
      // In no file until it is saved: kept as the copy of this window.
      leave?.carry();
      setRecovered(true);
      written.current = true;
      await slots.write(kept.name, kept.bytes);
      await slots.remove(copy.id);
    }
    await offer();
  };
  const discard = async (copy: RecoveryCopy) => {
    await slots.remove(copy.id);
    await offer();
  };
  const run = (work: Promise<void>) => void work.catch((e: unknown) => latest.current.fail(e));

  return {
    recovered,
    keep,
    drop,
    saved,
    copies: { list: () => slots.leftovers(), open: (copy) => run(restore(copy)) },
    bar: copies.length > 0 && (
      <section className={styles.recoveryBar} aria-label={t('recovery.pane')}>
        {copies.map((copy) => (
          <div key={copy.id} data-testid="recovery">
            <span>{t('recovery.title', { name: copy.name })}</span>
            <button type="button" onClick={() => run(restore(copy))}>
              {t('recovery.restore')}
            </button>
            <button type="button" onClick={() => run(discard(copy))}>
              {t('recovery.discard')}
            </button>
          </div>
        ))}
      </section>
    ),
  };
}
