import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import styles from './Popover.module.css';

/**
 * Closes the folded ribbon group a menu is in: a choice in the menu ends both, as a choice in
 * the group itself does. Menus of other panels (a colour picker in a pane) leave theirs open.
 */
export const FoldedGroupContext = createContext<(() => void) | null>(null);

/** Closes the menu a colour palette is in when it goes on to a dialog. */
export const MenuCloseContext = createContext<(() => void) | null>(null);

export interface PopoverProps {
  /** Content of the trigger button. */
  trigger: ReactNode;
  /** Accessible name of the trigger. */
  label: string;
  children: ReactNode | ((close: () => void) => ReactNode);
  disabled?: boolean;
  /** `data-testid` of the trigger (the panel gets `<testId>-panel`). */
  testId?: string;
  /** Pressed look of the trigger. */
  active?: boolean;
  className?: string;
  /** Class of the panel. */
  panelClassName?: string;
  /**
   * The menu of ribbon command `menuId`: KeyTips reach its trigger, and opened from the keyboard
   * the focus goes to its first command (arrows move, Escape returns to the trigger).
   */
  menuId?: string;
}

/** The enabled buttons of a menu panel. */
function commandsOf(panel: HTMLElement | null): HTMLElement[] {
  return Array.from(
    panel?.querySelectorAll<HTMLElement>('button:not(:disabled):not([aria-disabled="true"])') ?? [],
  );
}

/** Arrow keys, Home and End walk the commands of a ribbon menu. */
function moveInMenu(e: ReactKeyboardEvent, panel: HTMLElement | null) {
  // Plain keys belong to the menu: the document must not move its selection as well.
  if (!e.ctrlKey && !e.altKey && !e.metaKey) e.stopPropagation();
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
  const list = commandsOf(panel);
  const at = list.indexOf(document.activeElement as HTMLElement);
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: list.length - 1 }[e.key];
  if (to === undefined || !list.length) return;
  e.preventDefault();
  list[(to + list.length) % list.length]?.focus();
}

/**
 * Dropdown panel anchored to a button (menus, colour palettes). Rendered in the
 * nearest `.bo-root` with fixed positioning so scrolling ribbons do not clip it;
 * closes on outside click and Escape. Keyboard focus stays in the document
 * unless the panel contains inputs.
 */
export function Popover({
  trigger,
  label,
  children,
  disabled,
  testId,
  active,
  className,
  panelClassName,
  menuId,
}: PopoverProps) {
  const [open, setOpen] = useState(false);
  const [host, setHost] = useState<HTMLElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const button = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const closeGroup = useContext(FoldedGroupContext);
  const close = () => {
    setOpen(false);
    closeGroup?.();
  };
  const byKeyboard = useRef(false);
  const cameFrom = useRef<Element | null>(null);

  useLayoutEffect(() => {
    if (!open || !button.current) return;
    const place = () => {
      const r = button.current?.getBoundingClientRect();
      if (!r) return;
      const width = panel.current?.offsetWidth ?? 0;
      const left = Math.max(4, Math.min(r.left, window.innerWidth - width - 4));
      // Below the button; above it when only there is room, else as low as the window allows.
      const height = panel.current?.offsetHeight ?? 0;
      let top = r.bottom + 2;
      if (top + height > window.innerHeight - 4) {
        const above = r.top - 2 - height;
        top = above >= 4 ? above : Math.max(4, window.innerHeight - height - 4);
      }
      setPos((old) => (old && old.left === left && old.top === top ? old : { left, top }));
    };
    place();
    // A gallery whose content comes from the engine grows after it has opened.
    if (!panel.current || typeof ResizeObserver === 'undefined') return;
    const grown = new ResizeObserver(place);
    grown.observe(panel.current);
    return () => grown.disconnect();
  }, [open]);

  // A ribbon menu opened from the keyboard takes the focus.
  useEffect(() => {
    if (open && host && menuId && byKeyboard.current) commandsOf(panel.current)[0]?.focus();
  }, [open, host, menuId]);

  // Closing removes the focused menu or gallery: the focus goes back to where it was (the
  // document, or the ribbon tab), so that keys still work, unless a command moved it itself.
  useEffect(() => {
    if (open) return;
    byKeyboard.current = false;
    const from = cameFrom.current;
    cameFrom.current = null;
    if (document.activeElement === document.body && from instanceof HTMLElement)
      from.focus({ preventScroll: true });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node;
      // A popover opened from inside this one (e.g. a colour picker in a collapsed
      // ribbon group) is portaled elsewhere: clicks in it must not close this one.
      const inOtherPanel = t instanceof Element && t.closest('[data-bo-popover]') !== null;
      if (!panel.current?.contains(t) && !button.current?.contains(t) && !inOtherPanel) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        if (menuId && panel.current?.contains(document.activeElement)) button.current?.focus();
        setOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('mousedown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [open, menuId]);

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`${styles.trigger} ${className ?? ''}`}
        aria-label={label}
        title={label}
        aria-haspopup="true"
        aria-expanded={open}
        aria-disabled={disabled}
        aria-pressed={active ?? undefined}
        data-testid={testId}
        data-menu={menuId}
        onMouseDown={(e) => e.preventDefault()}
        onClick={(e) => {
          if (disabled) return;
          byKeyboard.current = e.detail === 0;
          if (!open) cameFrom.current = document.activeElement;
          setHost((e.currentTarget.closest('.bo-root') as HTMLElement | null) ?? document.body);
          setOpen(!open);
        }}
      >
        {trigger}
      </button>
      {open &&
        host &&
        createPortal(
          <div
            ref={panel}
            className={`${styles.panel} ${panelClassName ?? ''}`}
            role="dialog"
            aria-label={label}
            data-bo-popover=""
            data-testid={testId ? `${testId}-panel` : undefined}
            style={{ left: pos.left, top: pos.top }}
            onKeyDown={menuId ? (e) => moveInMenu(e, panel.current) : undefined}
          >
            <FoldedGroupContext.Provider value={null}>
              <MenuCloseContext.Provider value={close}>
                {typeof children === 'function' ? children(close) : children}
              </MenuCloseContext.Provider>
            </FoldedGroupContext.Provider>
          </div>,
          host,
        )}
    </>
  );
}
