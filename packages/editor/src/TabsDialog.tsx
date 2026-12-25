import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, TabKind, TabSpec } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type Leader = NonNullable<TabSpec['leader']>;
const ALIGNS: TabKind[] = ['left', 'center', 'right', 'decimal', 'bar'];
const LEADERS: Leader[] = ['none', 'dot', 'hyphen', 'underscore'];

/** Twips per display unit: inches for en-US, centimetres otherwise (as the ruler). */
const lengthPer = (language: string) => (language === 'en-US' ? 1440 : 567);
const round2 = (n: number) => Math.round(n * 100) / 100;

/** `tabs` with a stop set at `spec.pos` (a stop within 1 twip is replaced), in order. */
export function setTab(tabs: TabSpec[], spec: TabSpec): TabSpec[] {
  return [...tabs.filter((t) => Math.abs(t.pos - spec.pos) > 1), spec].sort(
    (a, b) => a.pos - b.pos,
  );
}

/** Parses a position typed in the display unit ("1,5" or "1.5"); null when not a length ≥ 0. */
export function parseTabPos(text: string, per: number): number | null {
  const n = Number(
    text
      .trim()
      .replace(',', '.')
      .replace(/["″]|cm$/i, ''),
  );
  return text.trim() !== '' && Number.isFinite(n) && n >= 0 ? Math.round(n * per) : null;
}

/** Paragraph › Tabs… (§17.3.1.37 tabs, §17.15.1.25 defaultTabStop). */
export function TabsDialog({
  tabs: initial,
  language,
  run,
  onClose,
}: {
  tabs: TabSpec[];
  language: string;
  run: Run;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const per = lengthPer(language);
  const unit = language === 'en-US' ? '"' : ' cm';
  const show = (tw: number) => `${round2(tw / per)}${unit}`;
  const [tabs, setTabs] = useState<TabSpec[]>(initial);
  const [pos, setPos] = useState(initial[0] ? String(round2(initial[0].pos / per)) : '');
  const [align, setAlign] = useState<TabKind>(initial[0]?.align ?? 'left');
  const [leader, setLeader] = useState<Leader>(initial[0]?.leader ?? 'none');
  const [defaultStop, setDefaultStop] = useState(String(round2(720 / per)));
  const [defaultTouched, setDefaultTouched] = useState(false);
  const pick = (s: TabSpec) => {
    setPos(String(round2(s.pos / per)));
    setAlign(s.align ?? 'left');
    setLeader(s.leader ?? 'none');
  };
  const set = () => {
    const tw = parseTabPos(pos, per);
    if (tw === null) return tabs;
    const next = setTab(tabs, { pos: tw, align, leader });
    setTabs(next);
    return next;
  };
  const clear = () => {
    const tw = parseTabPos(pos, per);
    if (tw !== null) setTabs((all) => all.filter((x) => Math.abs(x.pos - tw) > 1));
  };
  const ok = async () => {
    // A position typed but not set yet is set by OK, as word processors do.
    const final = parseTabPos(pos, per) !== null ? set() : tabs;
    const changed = JSON.stringify(final) !== JSON.stringify(initial);
    if (changed) await run({ cmd: 'formatParagraph', format: { kind: 'tabs', tabs: final } });
    const d = parseTabPos(defaultStop, per);
    if (defaultTouched && d !== null && d > 0) await run({ cmd: 'setDefaultTabStop', twips: d });
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('tabsDialog.title')}
      testId="tabs-dialog"
      width={440}
      dense
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="tabs-ok"
            onClick={() => void ok()}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('tabsDialog.position')}</span>
          <input
            data-testid="tabs-position"
            value={pos}
            onChange={(e) => setPos(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                set();
              }
            }}
          />
        </label>
        <label className={styles.field}>
          <span>{t('tabsDialog.default')}</span>
          <input
            data-testid="tabs-default"
            value={defaultStop}
            onChange={(e) => {
              setDefaultStop(e.target.value);
              setDefaultTouched(true);
            }}
          />
          <span className={styles.unit}>{unit.trim()}</span>
        </label>
      </div>
      <ul className={styles.tabStops} data-testid="tabs-list" aria-label={t('tabsDialog.stops')}>
        {tabs.map((s) => (
          <li key={s.pos}>
            <button type="button" data-tab-pos={s.pos} onClick={() => pick(s)}>
              {show(s.pos)} · {t(`tabsDialog.aligns.${s.align ?? 'left'}`)}
            </button>
          </li>
        ))}
      </ul>
      <div className={styles.formGrid}>
        <label className={styles.field}>
          <span>{t('tabsDialog.alignment')}</span>
          <select
            data-testid="tabs-align"
            value={align}
            onChange={(e) => setAlign(e.target.value as TabKind)}
          >
            {ALIGNS.map((a) => (
              <option key={a} value={a}>
                {t(`tabsDialog.aligns.${a}`)}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>{t('tabsDialog.leader')}</span>
          <select
            data-testid="tabs-leader"
            value={leader}
            onChange={(e) => setLeader(e.target.value as Leader)}
          >
            {LEADERS.map((l) => (
              <option key={l} value={l}>
                {t(`tabsDialog.leaders.${l}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <div className={styles.buttonRow}>
        <button type="button" className={styles.dialogButton} data-testid="tabs-set" onClick={set}>
          {t('tabsDialog.set')}
        </button>
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="tabs-clear"
          onClick={clear}
        >
          {t('tabsDialog.clear')}
        </button>
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="tabs-clear-all"
          onClick={() => setTabs([])}
        >
          {t('tabsDialog.clearAll')}
        </button>
      </div>
    </Dialog>
  );
}
