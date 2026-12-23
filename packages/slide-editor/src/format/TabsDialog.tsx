/** Paragraph › Tabs…: the tab stops of the paragraphs and the distance of the default ones. */
import { useTranslation } from '@blueoffice/i18n';
import type { SlideTabAlign, SlideTabStop, SlideTabs } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import dialog from '../officeFeel.module.css';
import { NumberField, lengthUnit, roundTo } from './fields';
import styles from './format.module.css';

const ALIGNS: readonly SlideTabAlign[] = ['left', 'center', 'right', 'decimal'];
/** A list holds at most 32 stops (ECMA-376 Part 1, §21.1.2.2.14). */
const MOST = 32;
const same = (a: number, b: number) => Math.abs(a - b) < 0.5;

/** `stops` with one at `pos` (an existing one there changes its alignment), by position. */
export function withStop(stops: readonly SlideTabStop[], stop: SlideTabStop): SlideTabStop[] {
  const others = stops.filter((s) => !same(s.pos, stop.pos));
  if (others.length >= MOST) return [...stops];
  return [...others, stop].sort((a, b) => a.pos - b.pos);
}

export function TabsDialog({
  tabs,
  onApply,
  onClose,
}: {
  tabs: SlideTabs;
  onApply: (tabs: SlideTabs) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const unit = lengthUnit(i18n.language);
  const [stops, setStops] = useState<SlideTabStop[]>(tabs.stops);
  const [every, setEvery] = useState(tabs.every);
  // Points; what is typed or chosen in the list.
  const [pos, setPos] = useState<number | null>(tabs.stops[0]?.pos ?? null);
  const [align, setAlign] = useState<SlideTabAlign>(tabs.stops[0]?.align ?? 'left');
  const current = pos === null ? undefined : stops.find((s) => same(s.pos, pos));
  const text = (s: SlideTabStop) =>
    `${roundTo(s.pos / unit.per)}${unit.label === '"' ? '"' : ` ${unit.label}`} · ${t(`tabsDialog.aligns.${s.align}`)}`;
  const choose = (s: SlideTabStop | undefined) => {
    setPos(s?.pos ?? null);
    if (s) setAlign(s.align);
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('tabsDialog.title')}
      testId="slide-tabs"
      width={400}
      footer={
        <>
          <button
            type="button"
            className={dialog.dialogButton}
            data-testid="slide-tabs-ok"
            onClick={() => onApply({ stops, every })}
          >
            {t('slideFeel.ok')}
          </button>
          <button type="button" className={dialog.dialogButton} onClick={onClose}>
            {t('slideFeel.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.tabs}>
        <NumberField
          id="slide-tabs-pos"
          label={t('tabsDialog.position')}
          value={pos === null ? null : roundTo(pos / unit.per)}
          unit={unit.label}
          min={0}
          max={roundTo(4032 / unit.per)}
          step={unit.step}
          onChange={(v) => setPos(v * unit.per)}
        />
        <NumberField
          id="slide-tabs-every"
          label={t('tabsDialog.default')}
          value={roundTo(every / unit.per)}
          unit={unit.label}
          min={0.02}
          max={roundTo(4032 / unit.per)}
          step={unit.step}
          onChange={(v) => setEvery(v * unit.per)}
        />
        <select
          size={6}
          aria-label={t('tabsDialog.stops')}
          data-testid="slide-tabs-list"
          value={current ? String(stops.indexOf(current)) : ''}
          onChange={(e) => choose(stops[Number(e.target.value)])}
        >
          {stops.map((s, i) => (
            <option key={s.pos} value={i}>
              {text(s)}
            </option>
          ))}
        </select>
        <fieldset>
          <legend>{t('tabsDialog.alignment')}</legend>
          {ALIGNS.map((a) => (
            <label key={a}>
              <input
                type="radio"
                name="slide-tab-align"
                data-testid={`slide-tabs-${a}`}
                checked={align === a}
                onChange={() => setAlign(a)}
              />
              {t(`tabsDialog.aligns.${a}`)}
            </label>
          ))}
        </fieldset>
        <div className={styles.tabButtons}>
          <button
            type="button"
            className={dialog.dialogButton}
            data-testid="slide-tabs-set"
            disabled={pos === null}
            onClick={() => pos !== null && setStops(withStop(stops, { pos, align }))}
          >
            {t('tabsDialog.set')}
          </button>
          <button
            type="button"
            className={dialog.dialogButton}
            data-testid="slide-tabs-clear"
            disabled={!current}
            onClick={() => {
              const left = stops.filter((s) => s !== current);
              setStops(left);
              choose(left[0]);
            }}
          >
            {t('tabsDialog.clear')}
          </button>
          <button
            type="button"
            className={dialog.dialogButton}
            data-testid="slide-tabs-clear-all"
            disabled={!stops.length}
            onClick={() => {
              setStops([]);
              choose(undefined);
            }}
          >
            {t('tabsDialog.clearAll')}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
