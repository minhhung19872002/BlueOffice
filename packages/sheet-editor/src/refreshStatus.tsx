/**
 * Refresh Status and Cancel Refresh: what each query of the last refresh is doing. The sources
 * are read first and can be stopped; then all results are put in as one step.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { QueryListEntry, QueryRefreshResult } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import q from './queries.module.css';
import styles from './SheetEditor.module.css';

type Phase = 'waiting' | 'reading' | 'calculating' | 'done' | 'failed' | 'stopped';

export interface RefreshRow {
  name: string;
  key: string | null;
  phase: Phase;
  rows?: number;
}

const ENDED: readonly Phase[] = ['done', 'failed', 'stopped'];

/** The rows after the refresh; `null`: it was stopped or went wrong before a table changed. */
export function endedRows(
  rows: readonly RefreshRow[],
  result: QueryRefreshResult | null,
): RefreshRow[] {
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  return rows.map((r) => {
    if (ENDED.includes(r.phase)) return r;
    if (result?.errors.some((e) => same(e.name, r.name))) return { ...r, phase: 'failed' };
    const done = result?.refreshed.find((x) => same(x.name, r.name));
    return done ? { ...r, phase: 'done', rows: done.rows } : { ...r, phase: 'stopped' };
  });
}

class Stopped extends Error {}

export function useRefreshStatus() {
  const { t } = useTranslation();
  const [rows, setRows] = useState<readonly RefreshRow[]>([]);
  const [open, setOpen] = useState(false);
  const [times, setTimes] = useState<{ from: number; now: number } | null>(null);
  const run = useRef<{ stopped: boolean; stop: () => void; signal: Promise<never> } | null>(null);
  const running = rows.some((r) => !ENDED.includes(r.phase));
  // Once the results are being put in there is nothing left to stop.
  const canStop = running && !rows.some((r) => r.phase === 'calculating');

  const begin = useCallback((entries: readonly QueryListEntry[]) => {
    let give: (e: Error) => void = () => undefined;
    const signal = new Promise<never>((_, no) => {
      give = no;
    });
    signal.catch(() => undefined);
    const mine = {
      stopped: false,
      signal,
      stop: () => {
        mine.stopped = true;
        give(new Stopped());
      },
    };
    run.current = mine;
    setTimes({ from: Date.now(), now: Date.now() });
    setRows(entries.map((e) => ({ name: e.name, key: e.key ?? null, phase: 'waiting' })));
  }, []);
  /** The queries of a source (all without one) are in another phase. */
  const mark = useCallback(
    (key: string | null, phase: Phase) =>
      setRows((l) =>
        l.map((r) =>
          !ENDED.includes(r.phase) && (key === null || r.key === key) ? { ...r, phase } : r,
        ),
      ),
    [],
  );
  const end = useCallback((result: QueryRefreshResult | null) => {
    setTimes((x) => x && { ...x, now: Date.now() });
    setRows((l) => endedRows(l, result));
  }, []);
  const stopped = useCallback(() => !!run.current?.stopped, []);
  const stoppable = useCallback(
    <V,>(work: Promise<V>): Promise<V> =>
      run.current ? Promise.race([work, run.current.signal]) : work,
    [],
  );
  const stop = useCallback(() => run.current?.stop(), []);
  const show = useCallback(() => setOpen(true), []);

  // The time counts on while the dialog is open.
  useEffect(() => {
    if (!open || !running) return;
    const id = setInterval(() => setTimes((x) => x && { ...x, now: Date.now() }), 500);
    return () => clearInterval(id);
  }, [open, running]);

  const element = useMemo(
    () =>
      open ? (
        <Dialog
          open
          onOpenChange={(v) => !v && setOpen(false)}
          title={t('sheetQuery.status.title')}
          testId="refresh-status"
          footer={
            <>
              <button
                type="button"
                className={styles.btn}
                disabled={!canStop}
                data-testid="refresh-status-stop"
                onClick={stop}
              >
                {t('sheetQuery.status.stop')}
              </button>
              <button type="button" className={styles.btnPrimary} onClick={() => setOpen(false)}>
                {t('sheetEditor.dlg.close')}
              </button>
            </>
          }
        >
          <table className={q.status}>
            <thead>
              <tr>
                <th scope="col">{t('sheetQuery.status.query')}</th>
                <th scope="col">{t('sheetQuery.status.state')}</th>
              </tr>
            </thead>
            <tbody aria-live="polite">
              {rows.map((r) => (
                <tr key={r.name} data-phase={r.phase}>
                  <td>{r.name}</td>
                  <td>{t(`sheetQuery.status.${r.phase}`, { count: r.rows ?? 0 })}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {times && (
            <p className={q.message}>
              {t('sheetQuery.status.time', {
                seconds: Math.round((times.now - times.from) / 1000),
              })}
            </p>
          )}
        </Dialog>
      ) : null,
    [open, rows, times, canStop, stop, t],
  );

  return useMemo(
    () => ({
      begin,
      mark,
      end,
      stop,
      show,
      stopped,
      stoppable,
      running: canStop,
      refreshed: rows.length > 0,
      element,
    }),
    [begin, mark, end, stop, show, stopped, stoppable, canStop, rows.length, element],
  );
}
