import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import styles from './ContextMenu.module.css';

/** A command of a context menu (resolved from the command registry / ribbon). */
export interface MenuEntry {
  /** Command id (`edit.copy`) or a local action id (`spell.pick`). */
  id: string;
  label: string;
  shortcut?: string;
  enabled?: boolean;
  /** Checkable command: shown with a check mark when true. */
  checked?: boolean;
  /** Spelling suggestion and similar: shown in bold at the top. */
  emphasis?: boolean;
  icon?: ReactNode;
  /** Its name in the icon set, for menus that show icons. */
  iconName?: string;
  /** A picture button: those that follow each other stand in one row. */
  tile?: boolean;
  /** The pointer or the keys come to the command, or leave it. */
  onHover?: (over: boolean) => void;
  /** Opens a submenu of these lines (`onSelect` is then not called). */
  submenu?: MenuLine[];
  /** Test id of the submenu. */
  submenuTestId?: string;
  onSelect: () => void;
}

/** A line of a context menu: a command, a separator or a non-interactive heading. */
export type MenuLine = MenuEntry | { separator: true } | { heading: string; testId?: string };

export const isEntry = (l: MenuLine): l is MenuEntry => 'onSelect' in l;

export interface ContextMenuProps {
  /** Viewport point the menu opens at (kept inside the window). */
  x: number;
  y: number;
  items: MenuLine[];
  /** Accessible name of the menu. */
  label: string;
  onClose: () => void;
  testId?: string;
  /** Submenu: ArrowLeft / Escape go back to the parent menu. */
  onBack?: () => void;
  /** Submenu: left edge used instead of `x` when the menu does not fit on the right. */
  flipX?: number;
}

/**
 * Context menu (CORE-UI-003): `role="menu"`, arrows / Home / End move between enabled
 * commands, Enter or Space runs one, Escape / Tab / a click elsewhere closes. Disabled
 * commands are shown greyed (`aria-disabled`) and skipped by the arrows.
 */
export function ContextMenu({
  x,
  y,
  items,
  label,
  onClose,
  testId,
  onBack,
  flipX,
}: ContextMenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  /** The menu and its open submenu (a click in either is not a click elsewhere). */
  const wrap = useRef<HTMLDivElement>(null);
  const nested = !!onBack;
  /** Entry whose submenu is open, with the point it opens at. */
  const [sub, setSub] = useState<{ i: number; x: number; y: number; flipX: number } | null>(null);
  const [pos, setPos] = useState({ left: x, top: y });
  const entries = items.filter(isEntry);
  const enabled = entries.map((e, i) => (e.enabled === false ? -1 : i)).filter((i) => i >= 0);
  // The item chosen with the arrows / pointer; until then (or once it is disabled) the first
  // enabled one, as the commands' state may still change after the menu opens.
  const [chosen, setActive] = useState<number | null>(null);
  const active = chosen !== null && enabled.includes(chosen) ? chosen : (enabled[0] ?? -1);
  const closeRef = useRef(onClose);
  useEffect(() => {
    closeRef.current = onClose;
  }, [onClose]);

  const hovered = entries[active]?.onHover;
  const hoverId = hovered ? active : -1;
  const hover = useRef(hovered);
  useEffect(() => {
    hover.current = hovered;
  });
  useEffect(() => {
    // Only what was chosen, not the first command of a menu that just opened.
    if (hoverId < 0 || chosen === null) return undefined;
    const f = hover.current;
    f?.(true);
    return () => f?.(false);
  }, [hoverId, chosen]);

  // Keep the menu inside the window (flip left / up near the edges).
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    const vw = window.innerWidth || 1024;
    const vh = window.innerHeight || 768;
    setPos({
      left: Math.max(4, x + w > vw - 4 ? Math.max(4, (flipX ?? x) - w) : x),
      top: Math.max(4, y + h > vh - 4 ? Math.max(4, vh - h - 4) : y),
    });
  }, [x, y, items.length, flipX]);

  useEffect(() => {
    if (sub) return;
    ref.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.focus();
  }, [active, sub]);

  useEffect(() => {
    // A submenu lives inside its parent's wrapper: the parent watches clicks and the window.
    if (nested) return;
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) closeRef.current();
    };
    const onBlur = () => closeRef.current();
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('blur', onBlur);
    window.addEventListener('resize', onBlur);
    return () => {
      window.removeEventListener('mousedown', onDown, true);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('resize', onBlur);
    };
  }, [nested]);

  const openSub = (i: number) => {
    const r = ref.current
      ?.querySelector<HTMLElement>(`[data-index="${i}"]`)
      ?.getBoundingClientRect();
    setSub({
      i,
      x: Math.round(r?.right ?? x) - 2,
      y: Math.round(r?.top ?? y) - 4,
      flipX: Math.round(r?.left ?? x) + 2,
    });
  };
  const run = (i: number) => {
    const e = entries[i];
    if (!e || e.enabled === false) return;
    if (e.submenu) {
      setActive(i);
      openSub(i);
      return;
    }
    closeRef.current();
    e.onSelect();
  };
  const step = (dir: 1 | -1) => {
    if (!enabled.length) return;
    const at = enabled.indexOf(active);
    const next = at < 0 ? 0 : (at + dir + enabled.length) % enabled.length;
    setActive(enabled[next] ?? -1);
  };
  /** Up and down leave a row of picture buttons as a whole. */
  const stepLine = (dir: 1 | -1) => {
    const from = enabled.indexOf(active);
    let at = from;
    if (entries[active]?.tile)
      while (entries[enabled[at + dir] ?? -1]?.tile && at !== from + dir * enabled.length)
        at += dir;
    if (at === from) return step(dir);
    setActive(enabled[(at + dir + enabled.length) % enabled.length] ?? -1);
  };
  const stepTo = (letter: string) => {
    const from = enabled.indexOf(active);
    const next = [...enabled.slice(from + 1), ...enabled.slice(0, from + 1)].find((i) =>
      entries[i]?.label.toLocaleLowerCase().startsWith(letter.toLocaleLowerCase()),
    );
    if (next !== undefined) setActive(next);
  };
  // Keys work wherever the focus is (an editor may keep it in its text input).
  const onKey = (e: KeyboardEvent) => {
    // The open submenu has the keys.
    if (sub) return;
    let handled = true;
    if (e.key === 'ArrowDown') stepLine(1);
    else if (e.key === 'ArrowUp') stepLine(-1);
    else if (entries[active]?.tile && e.key === 'ArrowRight') step(1);
    else if (entries[active]?.tile && e.key === 'ArrowLeft') step(-1);
    else if (e.key === 'Home') setActive(enabled[0] ?? -1);
    else if (e.key === 'End') setActive(enabled[enabled.length - 1] ?? -1);
    else if (e.key === 'Enter' || e.key === ' ') run(active);
    else if (e.key === 'ArrowRight' && entries[active]?.submenu) run(active);
    else if (onBack && (e.key === 'ArrowLeft' || e.key === 'Escape')) onBack();
    else if (e.key === 'Escape' || e.key === 'Tab' || (e.key === 'F10' && e.shiftKey))
      closeRef.current();
    else if (e.ctrlKey || e.altKey || e.metaKey) handled = false;
    // A letter goes to the next command that starts with it.
    else if (e.key.length === 1) stepTo(e.key);
    // Other keys are not for the object behind the menu.
    else handled = /^(Arrow|Delete$|Backspace$|Page)/.test(e.key);
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  };
  const keyRef = useRef(onKey);
  useEffect(() => {
    keyRef.current = onKey;
  });
  useEffect(() => {
    const f = (e: KeyboardEvent) => keyRef.current(e);
    window.addEventListener('keydown', f, true);
    return () => window.removeEventListener('keydown', f, true);
  }, []);

  const button = (line: MenuEntry, key: number) => {
    const i = entries.indexOf(line);
    const checkable = line.checked !== undefined;
    return (
      <button
        key={key}
        type="button"
        role={checkable ? 'menuitemcheckbox' : 'menuitem'}
        aria-checked={checkable ? line.checked : undefined}
        aria-disabled={line.enabled === false || undefined}
        aria-keyshortcuts={line.shortcut}
        tabIndex={i === active ? 0 : -1}
        data-index={i}
        data-active={i === active || undefined}
        data-menu-command={line.id}
        className={
          line.tile ? styles.tile : `${styles.item} ${line.emphasis ? styles.emphasis : ''}`
        }
        title={line.tile ? line.label : undefined}
        aria-label={line.tile ? line.label : undefined}
        aria-haspopup={line.submenu ? 'menu' : undefined}
        aria-expanded={line.submenu ? sub?.i === i : undefined}
        onMouseEnter={() => {
          if (line.enabled === false) return;
          setActive(i);
          if (line.submenu) {
            if (sub?.i !== i) openSub(i);
          } else if (sub) setSub(null);
        }}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => run(i)}
      >
        {line.tile ? (
          line.icon
        ) : (
          <>
            <span className={styles.check} aria-hidden="true">
              {line.checked ? '✓' : (line.icon ?? '')}
            </span>
            <span className={styles.label}>{line.label}</span>
            {line.shortcut && <kbd className={styles.kbd}>{line.shortcut}</kbd>}
            {line.submenu && (
              <span className={styles.more} aria-hidden="true">
                ›
              </span>
            )}
          </>
        )}
      </button>
    );
  };

  const subEntry = sub ? entries[sub.i] : undefined;
  return (
    <div ref={wrap} style={{ display: 'contents' }}>
      <div
        ref={ref}
        role="menu"
        aria-label={label}
        aria-orientation="vertical"
        className={styles.menu}
        data-testid={testId ?? 'context-menu'}
        data-bo-popover=""
        style={{ left: pos.left, top: pos.top }}
        onContextMenu={(e) => e.preventDefault()}
      >
        {items.map((line, key) => {
          if (isEntry(line) && line.tile) {
            const before = items[key - 1];
            if (before && isEntry(before) && before.tile) return null;
            const run: MenuEntry[] = [];
            for (const l of items.slice(key)) {
              if (!isEntry(l) || !l.tile) break;
              run.push(l);
            }
            return (
              <div key={key} className={styles.tiles} role="presentation">
                {run.map((l, n) => button(l, n))}
              </div>
            );
          }
          if ('separator' in line) return <div key={key} role="separator" className={styles.sep} />;
          if ('heading' in line)
            return (
              <div
                key={key}
                className={styles.heading}
                role="presentation"
                data-testid={line.testId}
              >
                {line.heading}
              </div>
            );
          return button(line, key);
        })}
      </div>
      {sub && subEntry?.submenu && (
        <ContextMenu
          key={sub.i}
          x={sub.x}
          y={sub.y}
          flipX={sub.flipX}
          items={subEntry.submenu}
          label={subEntry.label}
          testId={subEntry.submenuTestId ?? 'context-submenu'}
          onClose={() => closeRef.current()}
          onBack={() => setSub(null)}
        />
      )}
    </div>
  );
}

/** Shift+F10 or the context-menu key: open the menu at the caret / selection. */
export function isContextMenuKey(
  e: Pick<KeyboardEvent, 'key' | 'shiftKey' | 'ctrlKey' | 'altKey' | 'metaKey'>,
): boolean {
  if (e.key === 'ContextMenu') return true;
  return e.key === 'F10' && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey;
}

/** Client point under an element (bottom-left of its box), for keyboard-opened menus. */
export function menuPointOf(el: Element | null | undefined): { x: number; y: number } | null {
  if (!el) return null;
  const r = el.getBoundingClientRect();
  if (r.width === 0 && r.height === 0 && r.left === 0 && r.top === 0) return null;
  return { x: Math.round(r.left), y: Math.round(r.bottom + 2) };
}
