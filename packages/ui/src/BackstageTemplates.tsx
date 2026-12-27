/** The ways to start a file as pictures: the blank one first, then the templates. */
import { ArrowRight, Search } from 'lucide-react';
import { useState } from 'react';
import type { BackstageCommand } from './Backstage';
import { BlankPicture } from './BackstageTiles';
import styles from './BackstageTemplates.module.css';

export interface TemplateCard {
  id: string;
  name: string;
  /** What it is for (tooltip). */
  detail?: string;
  /** Address of its picture. */
  picture: string;
  onSelect: () => void;
}

/** A link at the end of a short list to the page with all of it. */
export function BackstageMore({ label, onSelect }: { label: string; onSelect: () => void }) {
  return (
    <button type="button" className={styles.more} onClick={onSelect}>
      {label} <ArrowRight size={14} aria-hidden />
    </button>
  );
}

export function BackstageTemplates({
  app,
  blank,
  templates,
  title,
  search,
  noMatch,
  more,
}: {
  app: 'doc' | 'sheet' | 'slide';
  /** The command of a new blank file and its name. */
  blank?: { label: string; command: BackstageCommand };
  templates: readonly TemplateCard[];
  title?: string;
  /** Label of the search box (absent: none). */
  search?: string;
  noMatch?: string;
  /** Leads to all of them, where only some are shown. */
  more?: { label: string; onSelect: () => void };
}) {
  const [query, setQuery] = useState('');
  const asked = query.trim().toLowerCase();
  const shown = templates.filter((x) =>
    `${x.name} ${x.detail ?? ''}`.toLowerCase().includes(asked),
  );
  return (
    <section className={styles.block}>
      {title && <h2 className={styles.title}>{title}</h2>}
      {search && templates.length > 0 && (
        <label className={styles.search}>
          <Search size={16} aria-hidden />
          <input
            type="search"
            data-testid="template-search"
            aria-label={search}
            placeholder={search}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
      )}
      <ul className={styles.cards}>
        {blank && !asked && (
          <li>
            <button
              type="button"
              className={styles.card}
              data-command={blank.command.id}
              disabled={blank.command.enabled === false}
              onClick={blank.command.onSelect}
            >
              <span className={styles.picture}>
                <BlankPicture app={app} />
              </span>
              <span className={styles.name}>{blank.label}</span>
            </button>
          </li>
        )}
        {shown.map((x) => (
          <li key={x.id}>
            <button
              type="button"
              className={styles.card}
              data-template={x.id}
              title={x.detail}
              onClick={x.onSelect}
            >
              <span className={styles.picture}>
                <img src={x.picture} alt="" />
              </span>
              <span className={styles.name}>{x.name}</span>
            </button>
          </li>
        ))}
      </ul>
      {asked && shown.length === 0 && <p>{noMatch}</p>}
      {more && templates.length > 0 && <BackstageMore {...more} />}
    </section>
  );
}
