/**
 * Slide Show › Monitors: the monitor a show plays on and whether the presenter view is used.
 * Both are kept on this device (they describe its screens, not the presentation).
 */
import type { DisplayScreen, DisplayTarget, Platform } from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './ribbonTabs.module.css';

type T = (key: string, o?: Record<string, unknown>) => string;

export interface MonitorChoice {
  /** `window`: chosen by the app (another monitor when there is one). */
  target: DisplayTarget;
  /** The presenter view on this screen while another one shows the slides. */
  presenter: boolean;
}

const KEY = 'bo.slide.monitor';

export const targetKey = (t: DisplayTarget) =>
  t.kind === 'screen' ? `screen:${t.id}` : t.kind === 'window' ? 'auto' : t.kind;

export function targetOf(key: string): DisplayTarget {
  if (key.startsWith('screen:')) return { kind: 'screen', id: key.slice(7) };
  return key === 'presentation' ? { kind: 'presentation' } : { kind: 'window' };
}

export function loadMonitor(): MonitorChoice {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Record<string, unknown>;
    return {
      target: targetOf(typeof v.monitor === 'string' ? v.monitor : ''),
      presenter: v.presenter !== false,
    };
  } catch {
    return { target: { kind: 'window' }, presenter: true };
  }
}

export function saveMonitor(c: MonitorChoice): void {
  try {
    localStorage.setItem(
      KEY,
      JSON.stringify({ monitor: targetKey(c.target), presenter: c.presenter }),
    );
  } catch {
    // Storage unavailable: the choice lasts for this session.
  }
}

/** The screens can be listed without asking the person for permission. */
const free = (p: Platform) => p.kind === 'desktop';

/** A show may play on another monitor (else it starts at once in this window). */
export function wantsMonitor(p: Platform, c: MonitorChoice): boolean {
  const can = p.displays?.capabilities();
  if (!can || !p.channel) return false;
  if (c.target.kind === 'presentation') return can.presentation;
  if (!can.screens) return false;
  return c.target.kind === 'screen' || (c.presenter && free(p));
}

/**
 * Where the audience sees the show: a monitor other than this one, or `null` for a plain show in
 * this window (one monitor only, or the chosen one is gone).
 */
export async function audienceTarget(p: Platform, c: MonitorChoice): Promise<DisplayTarget | null> {
  if (!wantsMonitor(p, c) || !p.displays) return null;
  if (c.target.kind === 'presentation') return c.target;
  const screens = await p.displays.screens();
  if (screens.length < 2) return null;
  const id = c.target.kind === 'screen' ? c.target.id : screens.find((s) => !s.primary)?.id;
  return id !== undefined && screens.some((s) => s.id === id) ? { kind: 'screen', id } : null;
}

/** The Monitor list of the ribbon. */
export function MonitorField({
  t,
  platform,
  value,
  onChange,
}: {
  t: T;
  platform: Platform;
  value: DisplayTarget;
  onChange: (target: DisplayTarget) => void;
}) {
  const displays = platform.displays;
  const can = displays?.capabilities();
  const [screens, setScreens] = useState<DisplayScreen[]>([]);
  const ask = () => {
    if (!can?.screens || screens.length) return;
    void displays?.screens().then(setScreens, () => undefined);
  };
  useEffect(() => {
    if (!can?.screens || !free(platform)) return;
    let live = true;
    void displays?.screens().then(
      (s) => live && setScreens(s),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [platform, displays, can?.screens]);
  const key = targetKey(value);
  return (
    <label className={styles.field}>
      <Icon name="slide.monitor" size={16} />
      <span>{t('slideMonitor.monitor')}</span>
      <select
        data-testid="ribbon-monitor"
        value={key}
        disabled={!can?.screens && !can?.presentation}
        // A browser asks for permission to list the screens: only once the list is wanted.
        onPointerDown={ask}
        onFocus={ask}
        onChange={(e) => onChange(targetOf(e.target.value))}
      >
        <option value="auto">{t('slideMonitor.automatic')}</option>
        {screens.map((s, i) => (
          <option key={s.id} value={`screen:${s.id}`}>
            {t(s.primary ? 'slideMonitor.primary' : 'slideMonitor.screen', { n: i + 1 })}
          </option>
        ))}
        {key.startsWith('screen:') && !screens.some((s) => `screen:${s.id}` === key) && (
          <option value={key}>{t('slideMonitor.screen', { n: Number(key.slice(7)) + 1 })}</option>
        )}
        {can?.presentation && (
          <option value="presentation">{t('showTools.displayPresentation')}</option>
        )}
      </select>
    </label>
  );
}
