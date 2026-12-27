import { useId, type ReactNode } from 'react';
import type { BackstageCommand } from './Backstage';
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

/** Commands as large buttons with what they do beside them (Info). */
export function BackstageTiles({
  title,
  commands,
}: {
  title: string;
  commands: BackstageCommand[];
}) {
  const id = useId();
  return (
    <ul className={styles.tiles} aria-label={title}>
      {commands.map((c) => (
        <li key={c.id} className={styles.row}>
          <button
            type="button"
            className={styles.tile}
            data-command={c.id}
            disabled={c.enabled === false}
            aria-describedby={c.description ? `${id}-${c.id}` : undefined}
            onClick={c.onSelect}
          >
            {c.icon && <span aria-hidden="true">{c.icon}</span>}
            {c.label}
          </button>
          {c.description && (
            <p id={`${id}-${c.id}`} className={styles.what}>
              {c.description}
            </p>
          )}
        </li>
      ))}
    </ul>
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
