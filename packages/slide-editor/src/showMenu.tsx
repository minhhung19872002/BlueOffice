/**
 * The menu of the running show (right click, Shift+F10) and the list of its keys (F1). Both
 * stay inside the show's own element: in full screen nothing else is seen.
 */
import { useTranslation } from '@blueoffice/i18n';
import { ContextMenu, type MenuEntry, type MenuLine } from '@blueoffice/ui';
import { useEffect, useRef } from 'react';
import type { PresenterTool } from './ink';
import styles from './showTools.module.css';

type T = (key: string) => string;

/** The show as its menu sees and moves it. */
export interface ShowMenuHost {
  first: boolean;
  onMove: (to: 'next' | 'prev') => void;
  /** Back to the slide seen before this one; null: there is none. */
  onLastViewed: (() => void) | null;
  onGrid: () => void;
  zoomed: boolean;
  onZoom: () => void;
  customShows: { name: string; onStart: () => void }[];
  /** Opens the presenter view; null: the show is in it. */
  onPresenter: (() => void) | null;
  cover: 'none' | 'black' | 'white';
  onCover: (c: 'black' | 'white') => void;
  inkShown: boolean;
  onInkShown: () => void;
  hasInk: boolean;
  onClearInk: () => void;
  tool: PresenterTool;
  onTool: (t: PresenterTool) => void;
  /** Automatic advance stopped; null: the slides do not advance by themselves. */
  paused: boolean | null;
  onPause: () => void;
  onKeys: () => void;
  onEnd: () => void;
}

const TOOLS = ['pointer', 'laser', 'pen', 'highlighter', 'eraser'] as const;

/** The lines of the menu. At a kiosk only leaving is offered (`kiosk`). */
export function showMenuLines(t: T, h: ShowMenuHost, kiosk = false): MenuLine[] {
  const entry = (id: string, onSelect: () => void, more: Partial<MenuEntry> = {}): MenuEntry => ({
    id: `show.menu.${id}`,
    label: t(`showMenu.${id}`),
    onSelect,
    ...more,
  });
  const sub = (id: string, submenu: MenuLine[]): MenuEntry =>
    entry(id, () => undefined, { submenu, submenuTestId: `show-menu-${id}` });
  const end = entry('end', h.onEnd, { shortcut: 'Esc' });
  if (kiosk) return [end];
  return [
    entry('next', () => h.onMove('next')),
    entry('previous', () => h.onMove('prev'), { enabled: !h.first }),
    entry('lastViewed', h.onLastViewed ?? (() => undefined), { enabled: h.onLastViewed !== null }),
    { separator: true },
    entry('allSlides', h.onGrid, { shortcut: 'Ctrl+S' }),
    entry(h.zoomed ? 'zoomOut' : 'zoomIn', h.onZoom, { shortcut: 'Z' }),
    ...(h.customShows.length
      ? [
          { separator: true } as const,
          sub(
            'customShow',
            h.customShows.map((s, i) => ({
              id: `show.menu.custom.${i}`,
              label: s.name,
              onSelect: s.onStart,
            })),
          ),
        ]
      : []),
    { separator: true },
    ...(h.onPresenter ? [entry('presenter', h.onPresenter)] : []),
    sub('screen', [
      entry('black', () => h.onCover('black'), { shortcut: 'B', checked: h.cover === 'black' }),
      entry('white', () => h.onCover('white'), { shortcut: 'W', checked: h.cover === 'white' }),
      entry('ink', h.onInkShown, { shortcut: 'Ctrl+M', checked: h.inkShown }),
    ]),
    sub('pointerOptions', [
      ...TOOLS.map((k) => ({
        id: `show.menu.tool.${k}`,
        label: t(`showTools.${k}`),
        checked: h.tool === k,
        onSelect: () => h.onTool(k),
      })),
      { separator: true },
      entry('clearInk', h.onClearInk, { shortcut: 'E', enabled: h.hasInk }),
    ]),
    { separator: true },
    entry('keys', h.onKeys, { shortcut: 'F1' }),
    { separator: true },
    ...(h.paused === null
      ? []
      : [entry(h.paused ? 'resume' : 'pause', h.onPause, { shortcut: 'S' })]),
    end,
  ];
}

export function ShowMenu({
  at,
  host,
  kiosk,
  onClose,
}: {
  at: { x: number; y: number } | null;
  /** The show as it is when the menu is drawn. */
  host: () => ShowMenuHost;
  kiosk?: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  if (!at) return null;
  return (
    // A click in the menu is not one on the slide.
    <div
      className={styles.showMenu}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      <ContextMenu
        key={`${at.x},${at.y}`}
        x={at.x}
        y={at.y}
        items={showMenuLines(t, host(), kiosk)}
        label={t('showMenu.label')}
        testId="show-menu"
        onClose={onClose}
      />
    </div>
  );
}

/** What each key does: the text's key and the keys. */
const KEYS: readonly (readonly [string, string])[] = [
  ['next', 'N, →, ↓, Page Down, Enter, Space'],
  ['previous', 'P, ←, ↑, Page Up, Backspace'],
  ['goTo', '1–9 + Enter'],
  ['firstLast', 'Home, End'],
  ['nextHidden', 'H'],
  ['allSlides', 'Ctrl+S, G, -'],
  ['black', 'B, .'],
  ['white', 'W, ,'],
  ['pause', 'S, +'],
  ['pen', 'Ctrl+P'],
  ['highlighter', 'Ctrl+I'],
  ['laser', 'Ctrl+L'],
  ['eraser', 'Ctrl+E'],
  ['pointer', 'Ctrl+A'],
  ['clearInk', 'E'],
  ['ink', 'Ctrl+M'],
  ['pointerShown', 'A, ='],
  ['zoomIn', 'Z'],
  ['captions', 'J'],
  ['media', 'Alt+P, Ctrl+Space'],
  ['mediaStop', 'Alt+Q'],
  ['mediaMark', 'Alt+Home, Alt+End'],
  ['mediaVolume', 'Alt+↑, Alt+↓'],
  ['mediaMute', 'Alt+U'],
  ['mediaSkip', 'Alt+Shift+Page Up, Alt+Shift+Page Down'],
  ['mediaStep', 'Alt+Shift+←, Alt+Shift+→'],
  ['menu', 'Shift+F10'],
  ['end', 'Esc'],
];

/** The keys of the show, over it. */
export function ShowKeysPanel({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => close.current?.focus(), []);
  return (
    <div
      className={styles.grid}
      role="dialog"
      aria-modal="true"
      aria-label={t('showMenu.keys')}
      data-testid="show-keys"
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    >
      <div className={styles.gridHead}>
        <strong>{t('showMenu.keys')}</strong>
        <button ref={close} type="button" data-testid="show-keys-close" onClick={onClose}>
          {t('showTools.close')}
        </button>
      </div>
      <dl className={styles.keys}>
        {KEYS.map(([id, keys]) => (
          <div key={id}>
            <dt>{t(`showMenu.key.${id}`)}</dt>
            <dd>{keys}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
