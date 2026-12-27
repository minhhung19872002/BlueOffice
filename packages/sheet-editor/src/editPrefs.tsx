/**
 * File › Options › Advanced, editing options: where Enter leads, percent signs added while
 * typing, entries completed from the column. Remembered per browser, like the theme.
 */
import { useTranslation } from '@blueoffice/i18n';
import { useSyncExternalStore } from 'react';

export const ENTER_WAYS = ['down', 'right', 'up', 'left'] as const;
export type EnterWay = (typeof ENTER_WAYS)[number];

export interface EditPrefs {
  /** Enter moves the selection. */
  enterMoves: boolean;
  enterWay: EnterWay;
  /** A digit typed over a percentage brings the percent sign. */
  autoPercent: boolean;
  /** Typed text is completed from the entries of the column. */
  autoComplete: boolean;
}

const DEFAULTS: EditPrefs = {
  enterMoves: true,
  enterWay: 'down',
  autoPercent: true,
  autoComplete: true,
};
const KEY = 'bo.sheet.edit';
const listeners = new Set<() => void>();

function load(): EditPrefs {
  try {
    const v = JSON.parse(globalThis.localStorage?.getItem(KEY) ?? '{}') as Partial<EditPrefs>;
    return {
      enterMoves: v.enterMoves !== false,
      enterWay: ENTER_WAYS.find((w) => w === v.enterWay) ?? 'down',
      autoPercent: v.autoPercent !== false,
      autoComplete: v.autoComplete !== false,
    };
  } catch {
    // Storage blocked or not ours.
    return DEFAULTS;
  }
}

let current = load();

export const getEditPrefs = () => current;

export function setEditPrefs(change: Partial<EditPrefs>) {
  current = { ...current, ...change };
  try {
    globalThis.localStorage?.setItem(KEY, JSON.stringify(current));
  } catch {
    // Not persisted; applied for this session.
  }
  for (const f of listeners) f();
}

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => listeners.delete(f);
};

const OPPOSITE: Record<EnterWay, EnterWay> = {
  down: 'up',
  up: 'down',
  left: 'right',
  right: 'left',
};

/** The way Enter goes, Shift+Enter the other one; `null`: it stays. */
export function enterWay(shift: boolean): EnterWay | null {
  if (!current.enterMoves) return null;
  return shift ? OPPOSITE[current.enterWay] : current.enterWay;
}

/** The editing options of the Options page. */
export function EditOptions() {
  const { t } = useTranslation();
  const p = useSyncExternalStore(subscribe, getEditPrefs, getEditPrefs);
  const box = (key: 'enterMoves' | 'autoPercent' | 'autoComplete') => (
    <label>
      <input
        type="checkbox"
        data-testid={`edit-option-${key}`}
        checked={p[key]}
        onChange={(e) => setEditPrefs({ [key]: e.target.checked })}
      />
      {t(`sheetEditor.editOptions.${key}`)}
    </label>
  );
  return (
    <>
      {box('enterMoves')}
      <label style={{ paddingInlineStart: 24 }}>
        {t('sheetEditor.editOptions.enterWay')}
        <select
          data-testid="edit-option-enterWay"
          disabled={!p.enterMoves}
          value={p.enterWay}
          onChange={(e) =>
            setEditPrefs({ enterWay: ENTER_WAYS.find((w) => w === e.target.value) ?? 'down' })
          }
        >
          {ENTER_WAYS.map((w) => (
            <option key={w} value={w}>
              {t(`sheetEditor.editOptions.ways.${w}`)}
            </option>
          ))}
        </select>
      </label>
      {box('autoPercent')}
      {box('autoComplete')}
    </>
  );
}
