/**
 * "Ứng dụng" (app launcher) chip of the web and desktop shells: the organization's custom app
 * tiles that administrators set in BlueAdmin (contract 2.5, P-OFFICE-14). Shown only when the
 * organization has tiles; a failure to load them hides the chip and never blocks the page.
 */
import type { LauncherTile } from '@blueoffice/platform';
import { useEffect, useId, useRef, useState, type CSSProperties } from 'react';

/** Where the chip reads the tiles (`fetchLauncherTiles` of the shell). */
export interface AppTilesSource {
  load(): Promise<LauncherTile[]>;
}

const panel: CSSProperties = {
  position: 'absolute',
  bottom: 32,
  right: 0,
  width: 300,
  maxHeight: 360,
  overflowY: 'auto',
  margin: 0,
  padding: 6,
  listStyle: 'none',
  border: '1px solid var(--bo-border, #d7dde7)',
  borderRadius: 8,
  background: 'var(--bo-surface, #fff)',
  color: 'var(--bo-text, #1b2430)',
  boxShadow: '0 4px 16px rgba(0,0,0,.18)',
  font: '400 13px/18px system-ui, sans-serif',
};

const link: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: 10,
  minHeight: 32,
  padding: '4px 8px',
  borderRadius: 6,
  color: 'inherit',
  textDecoration: 'none',
};

const icon: CSSProperties = { width: 20, height: 20, flex: 'none', objectFit: 'contain' };

export function AppTiles({
  source,
  label,
  title,
  userId,
  chipStyle,
}: {
  source: AppTilesSource;
  /** Chip text ("Ứng dụng"). */
  label: string;
  /** Name of the list ("Ứng dụng của tổ chức"). */
  title: string;
  /** The signed-in person: tiles are read again when it changes. */
  userId: string;
  chipStyle: CSSProperties;
}) {
  const [tiles, setTiles] = useState<LauncherTile[]>([]);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const id = useId();

  useEffect(() => {
    let live = true;
    source
      .load()
      .then((t) => {
        if (live) setTiles(t);
      })
      .catch(() => {
        if (live) setTiles([]);
      });
    return () => {
      live = false;
    };
  }, [source, userId]);

  useEffect(() => {
    if (!open) return undefined;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
        button.current?.focus();
      }
    };
    const onDown = (e: PointerEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('keydown', onKey);
    document.addEventListener('pointerdown', onDown);
    return () => {
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('pointerdown', onDown);
    };
  }, [open]);

  if (tiles.length === 0) return null;
  return (
    <div ref={box} style={{ position: 'relative', display: 'inline-flex' }}>
      <button
        ref={button}
        type="button"
        data-testid="apps-open"
        style={chipStyle}
        aria-expanded={open}
        aria-controls={id}
        title={title}
        onClick={() => setOpen((o) => !o)}
      >
        {label}
      </button>
      {open ? (
        <nav id={id} aria-label={title}>
          <ul style={panel} data-testid="apps-list">
            {tiles.map((t) => (
              <li key={t.id}>
                <a
                  href={t.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  style={link}
                  title={t.description ?? undefined}
                  data-testid="apps-tile"
                  onClick={() => setOpen(false)}
                >
                  {t.iconUrl ? <img src={t.iconUrl} alt="" style={icon} /> : <span style={icon} />}
                  <span>{t.name}</span>
                </a>
              </li>
            ))}
          </ul>
        </nav>
      ) : null}
    </div>
  );
}
