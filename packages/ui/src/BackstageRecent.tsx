/**
 * The files of the Home and Open pages: a search box, lists to switch between (recent, pinned,
 * folders) and rows with the name, the folder and the time, each with a pin.
 */
import { ArrowUp, Folder, Pin, PinOff, Search } from 'lucide-react';
import { useId, useState, type KeyboardEvent, type ReactNode } from 'react';
import type { BackstageFile } from './Backstage';
import { BlankPicture } from './BackstageTiles';
import styles from './BackstageRecent.module.css';

/** A file of the lists. */
export interface RecentRow extends BackstageFile {
  /** The time shown at the end of the row. */
  time?: string;
  /** Heading the row belongs under, when the list is grouped. */
  group?: string;
}

/** What a folder holds. */
export interface FolderList {
  /** Shown over the list; `up`: the folder it lies in. */
  path: string;
  up: string | null;
  folders: { name: string; path: string }[];
  files: RecentRow[];
}

export interface RecentLabels {
  recent: string;
  pinned: string;
  folders: string;
  search: string;
  name: string;
  time: string;
  empty: string;
  noPinned: string;
  noMatch: string;
  pin: string;
  unpin: string;
  up: string;
}

type View = 'recent' | 'pinned' | 'folders';

/** Letters without their marks, small: `Kế hoạch` is found by `ke hoach`. */
const plain = (s: string) =>
  s
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/\u0111/gi, 'd')
    .toLowerCase();

export function BackstageRecent({
  app,
  files,
  folders,
  folder,
  onFolder,
  onOpen,
  onTogglePin,
  canOpen = true,
  grouped,
  labels,
}: {
  app: 'doc' | 'sheet' | 'slide';
  /** Pinned and recent files, the newest first. */
  files: readonly RecentRow[];
  /** Folders of those files (absent: no such list). */
  folders?: readonly { name: string; path: string }[];
  /** The folder looked into. */
  folder?: FolderList | null;
  /** Looks into a folder; null: back to the list of folders. */
  onFolder?: (path: string | null) => void;
  onOpen: (f: BackstageFile) => void;
  onTogglePin: (f: BackstageFile) => void;
  /** Files can be opened from their path (desktop). */
  canOpen?: boolean;
  /** Headings by time. */
  grouped?: boolean;
  labels: RecentLabels;
}) {
  const id = useId();
  const [chosen, setView] = useState<View>('recent');
  const [query, setQuery] = useState('');
  const view: View = folder ? 'folders' : chosen;
  const views: View[] = folders ? ['recent', 'pinned', 'folders'] : ['recent', 'pinned'];
  const asked = plain(query.trim());
  const matches = (name: string, detail = '') =>
    asked === '' || plain(name).includes(asked) || plain(detail).includes(asked);
  const rows = (
    view === 'folders' ? (folder?.files ?? []) : files.filter((f) => view === 'recent' || f.pinned)
  ).filter((f) => matches(f.name, f.detail));
  const places = (view === 'folders' ? (folder ? folder.folders : (folders ?? [])) : []).filter(
    (f) => matches(f.name, f.path),
  );
  const show = (v: View) => {
    setView(v);
    onFolder?.(null);
  };
  const keys = (e: KeyboardEvent) => {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) return;
    e.preventDefault();
    const next = views[(views.indexOf(view) + step + views.length) % views.length]!;
    show(next);
    e.currentTarget.querySelector<HTMLElement>(`[data-view="${next}"]`)?.focus();
  };
  const row = (f: RecentRow): ReactNode => (
    <li key={f.id} className={styles.file} data-pinned={f.pinned ? 'true' : undefined}>
      <button
        type="button"
        className={styles.open}
        disabled={!canOpen}
        onClick={() => onOpen(f)}
        title={f.id}
      >
        <span className={styles.picture}>
          <BlankPicture app={app} />
        </span>
        <span className={styles.what}>
          <span className={styles.name}>{f.name}</span>
          {f.detail && <span className={styles.where}>{f.detail}</span>}
        </span>
        <span className={styles.time}>{f.time}</span>
      </button>
      <button
        type="button"
        className={styles.pin}
        aria-pressed={f.pinned}
        aria-label={`${f.pinned ? labels.unpin : labels.pin}: ${f.name}`}
        title={f.pinned ? labels.unpin : labels.pin}
        onClick={() => onTogglePin(f)}
      >
        {f.pinned ? <PinOff size={16} /> : <Pin size={16} />}
      </button>
    </li>
  );
  const groups: [string | undefined, RecentRow[]][] = [];
  for (const f of rows) {
    const group = grouped && view === 'recent' ? f.group : undefined;
    const last = groups[groups.length - 1];
    if (last && last[0] === group) last[1].push(f);
    else groups.push([group, [f]]);
  }
  const nothing = asked
    ? labels.noMatch
    : view === 'pinned'
      ? labels.noPinned
      : view === 'recent'
        ? labels.empty
        : labels.noMatch;
  return (
    <div className={styles.recent}>
      <label className={styles.search}>
        <Search size={16} aria-hidden />
        <input
          type="search"
          data-testid="backstage-search"
          aria-label={labels.search}
          placeholder={labels.search}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </label>
      <div role="tablist" className={styles.views} onKeyDown={keys}>
        {views.map((v) => (
          <button
            key={v}
            type="button"
            role="tab"
            id={`${id}-${v}`}
            data-view={v}
            aria-selected={v === view}
            aria-controls={`${id}-list`}
            tabIndex={v === view ? 0 : -1}
            onClick={() => show(v)}
          >
            {labels[v]}
          </button>
        ))}
      </div>
      <div role="tabpanel" id={`${id}-list`} aria-labelledby={`${id}-${view}`}>
        {folder && (
          <div className={styles.path}>
            <button
              type="button"
              className={styles.pin}
              aria-label={labels.up}
              title={labels.up}
              onClick={() => onFolder?.(folder.up)}
            >
              <ArrowUp size={16} />
            </button>
            <span>{folder.path}</span>
          </div>
        )}
        {rows.length + places.length === 0 ? (
          <p className={styles.empty}>{nothing}</p>
        ) : (
          <>
            <div className={styles.columns} aria-hidden="true">
              <span>{labels.name}</span>
              {view !== 'folders' || folder ? <span>{labels.time}</span> : null}
            </div>
            {places.length > 0 && (
              <ul className={styles.list} aria-label={labels.folders}>
                {places.map((f) => (
                  <li key={f.path} className={styles.file}>
                    <button
                      type="button"
                      className={styles.open}
                      title={f.path}
                      onClick={() => onFolder?.(f.path)}
                    >
                      <span className={styles.picture}>
                        <Folder size={24} strokeWidth={1.4} aria-hidden />
                      </span>
                      <span className={styles.what}>
                        <span className={styles.name}>{f.name}</span>
                        {!folder && <span className={styles.where}>{f.path}</span>}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
            {groups.map(([group, list], i) => (
              <section key={group ?? i}>
                {group && <h3 className={styles.group}>{group}</h3>}
                <ul className={styles.list} aria-label={group ?? labels[view]}>
                  {list.map(row)}
                </ul>
              </section>
            ))}
          </>
        )}
      </div>
    </div>
  );
}
