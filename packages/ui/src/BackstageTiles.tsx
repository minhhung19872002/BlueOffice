import { ChevronDown } from 'lucide-react';
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { navTarget, type BackstageCommand } from './Backstage';
import styles from './BackstageTiles.module.css';

/** The drawing of a blank file: a grid, a page or a slide (own drawings). */
export function BlankPicture({ app }: { app: 'doc' | 'sheet' | 'slide' }) {
  const line = 'var(--bo-border-strong, #8f99a8)';
  const accent = 'var(--bo-app-accent, #4f46e5)';
  return (
    <svg viewBox="0 0 176 124" width="176" height="124" aria-hidden="true" focusable="false">
      <rect width="176" height="124" fill="#fff" />
      {app === 'sheet' && (
        <g stroke={line} strokeWidth="1" fill="none">
          <rect x="0" y="0" width="176" height="16" fill="#eceff3" stroke="none" />
          <rect x="0" y="0" width="22" height="124" fill="#eceff3" stroke="none" />
          {[16, 34, 52, 70, 88, 106].map((y) => (
            <path key={y} d={`M0 ${y}.5H176`} />
          ))}
          {[22, 74, 126].map((x) => (
            <path key={x} d={`M${x}.5 0V124`} />
          ))}
          <rect x="23" y="17" width="51" height="17" stroke={accent} strokeWidth="2" />
        </g>
      )}
      {app === 'doc' && (
        <g stroke={line} fill="none">
          <rect x="49.5" y="8.5" width="77" height="107" />
          <path d="M60 24V36" stroke={accent} strokeWidth="2" />
        </g>
      )}
      {app === 'slide' && (
        <g stroke={line} fill="none">
          <rect x="18.5" y="22.5" width="139" height="79" />
          <path d="M44 54H132M60 70H116" stroke={accent} strokeWidth="3" />
        </g>
      )}
    </svg>
  );
}

/** The New page: a blank file as a picture, further ways to start below. */
export function BackstageBlank({
  app,
  label,
  command,
}: {
  app: 'doc' | 'sheet' | 'slide';
  label: string;
  command: BackstageCommand;
}) {
  return (
    <button
      type="button"
      className={styles.blank}
      data-command={command.id}
      disabled={command.enabled === false}
      onClick={command.onSelect}
    >
      <span className={styles.picture}>
        <BlankPicture app={app} />
      </span>
      {label}
    </button>
  );
}

/** A large button of the Info page with what it is about beside it. */
export interface BackstageTile {
  id: string;
  /** Text of the button. */
  label: string;
  icon?: ReactNode;
  heading: string;
  /** What it is for, or what was found. */
  text?: ReactNode;
  /** One: the button runs it; more: they are its menu. */
  commands: readonly BackstageCommand[];
}

/** Large buttons, each with a heading and a text beside it (Info). */
export function BackstageTiles({
  title,
  tiles,
}: {
  title: string;
  tiles: readonly BackstageTile[];
}) {
  return (
    <ul className={styles.tiles} aria-label={title}>
      {tiles
        .filter((x) => x.commands.length > 0)
        .map((x) => (
          <Tile key={x.id} tile={x} />
        ))}
    </ul>
  );
}

function Tile({ tile }: { tile: BackstageTile }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const [only, ...others] = tile.commands;
  const single = others.length === 0 ? only : undefined;
  const items = () =>
    Array.from(
      box.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [],
    );
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  useEffect(() => {
    if (!open) return undefined;
    items()[0]?.focus();
    const away = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('mousedown', away, true);
    return () => window.removeEventListener('mousedown', away, true);
  }, [open]);
  const onMenuKey = (e: KeyboardEvent) => {
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'Escape') close();
    else if (e.key === 'Tab') {
      setOpen(false);
      return;
    } else {
      const next = navTarget(e.key, at, list.length);
      if (next === null) return;
      list[next]?.focus();
    }
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <li className={styles.row} data-tile={tile.id}>
      <div className={styles.tileBox} ref={box}>
        <button
          ref={button}
          type="button"
          className={styles.tile}
          data-command={single?.id}
          data-testid={`info-${tile.id}`}
          disabled={single?.enabled === false}
          aria-haspopup={single ? undefined : 'menu'}
          aria-expanded={single ? undefined : open}
          aria-describedby={`${id}-text`}
          onClick={() => (single ? single.onSelect() : setOpen(!open))}
          onKeyDown={(e) => {
            if (single || open || e.key !== 'ArrowDown') return;
            e.preventDefault();
            setOpen(true);
          }}
        >
          {tile.icon && (
            <span className={styles.drawing} aria-hidden="true">
              {tile.icon}
            </span>
          )}
          <span>
            {tile.label}
            {!single && <ChevronDown size={12} className={styles.more} aria-hidden="true" />}
          </span>
        </button>
        {open && (
          <div
            role="menu"
            tabIndex={-1}
            className={styles.menu}
            aria-label={tile.label}
            onKeyDown={onMenuKey}
          >
            {tile.commands.map((c) => (
              <button
                key={c.id}
                type="button"
                role="menuitem"
                className={styles.entry}
                data-command={c.id}
                disabled={c.enabled === false}
                onClick={() => {
                  setOpen(false);
                  c.onSelect();
                }}
              >
                <span className={styles.entryIcon} aria-hidden="true">
                  {c.icon}
                </span>
                <span>
                  <span className={styles.entryLabel}>{c.label}</span>
                  {c.description && <span className={styles.entryText}>{c.description}</span>}
                </span>
              </button>
            ))}
          </div>
        )}
      </div>
      <div className={styles.about}>
        <h2>{tile.heading}</h2>
        <div id={`${id}-text`}>{tile.text}</div>
      </div>
    </li>
  );
}

/** Two columns beside each other, one below the other on a narrow window. */
export function BackstageColumns({
  main,
  side,
  sideFirst,
}: {
  main: ReactNode;
  side: ReactNode;
  /** The narrow column comes first (Open). */
  sideFirst?: boolean;
}) {
  return (
    <div className={sideFirst ? styles.sideFirst : styles.sideLast}>
      {sideFirst ? (
        <>
          <div>{side}</div>
          <div>{main}</div>
        </>
      ) : (
        <>
          <div>{main}</div>
          <div>{side}</div>
        </>
      )}
    </div>
  );
}
