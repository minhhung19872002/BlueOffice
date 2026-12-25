import type { DocStyleEntry } from '@blueoffice/platform';
import { useTranslation } from '@blueoffice/i18n';
import { useRibbonGrowth } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useEffect, useState } from 'react';
import { visibleStyles } from './StylesPane';
import styles from './StylesGallery.module.css';

/** Tiles shown in the ribbon at least; more while the tab has room (the rest are in the pane). */
const TILES = 3;
/** Width of a tile, CSS px (StylesGallery.module.css). */
export const STYLE_TILE_WIDTH = 86;

/** Points to CSS px, within what a tile can show. */
const samplePx = (points: number) => Math.min(22, Math.max(11, Math.round((points * 4) / 3)));

/** Built-in styles: their command (`style.heading1`, on the tile as `data-style-command`) and
 * their name in the UI language. */
const BUILTIN: Record<string, [string, string]> = {
  Normal: ['style.normal', 'commands.format.styleNormal'],
  Title: ['style.title', 'commands.format.styleTitle'],
  Heading1: ['style.heading1', 'commands.format.styleHeading1'],
  Heading2: ['style.heading2', 'commands.format.styleHeading2'],
  Heading3: ['style.heading3', 'commands.format.styleHeading3'],
};

/** Without a document: the built-in styles, greyed. */
const NO_DOCUMENT = Object.keys(BUILTIN).map((id) => ({
  id,
  name: id,
  linked: undefined,
  preview: {
    font: 'Calibri',
    size: 11,
    bold: false,
    italic: false,
    underline: false,
    color: '1b2430',
  },
}));

export interface StylesGalleryProps {
  /** Paragraph and character styles of the document (`styleList`). */
  load: () => Promise<DocStyleEntry[] | null>;
  /** Style of the paragraph at the caret (`null`: Normal). */
  current: string | null;
  /** Changes when the list may have changed (document opened, style applied). */
  refreshKey: string;
  disabled?: boolean;
  apply: (id: string) => void;
  /** The ▾ button: every style (the styles pane). */
  onMore: () => void;
}

/**
 * Home › Styles: the quick styles of the document (§17.7.4.14 qFormat, ordered by
 * §17.7.4.19 uiPriority) as a row of tiles drawn in their own formatting, the style at the
 * caret pressed — the gallery word processors show — and a button for all the styles.
 */
export function StylesGallery({
  load,
  current,
  refreshKey,
  disabled,
  apply,
  onMore,
}: StylesGalleryProps) {
  const { t } = useTranslation();
  const [list, setList] = useState<DocStyleEntry[]>([]);
  useEffect(() => {
    if (disabled) return;
    let live = true;
    void load().then((l) => {
      if (live && l) setList(l);
    });
    return () => {
      live = false;
    };
  }, [load, refreshKey, disabled]);
  const more = useRibbonGrowth();
  const all = disabled
    ? NO_DOCUMENT
    : visibleStyles(
        list.filter((s) => s.quick && s.kind === 'paragraph'),
        'recommended',
        '',
      );
  const at = current ?? 'Normal';
  // The row of tiles with the style at the caret, as a gallery scrolls to its current entry.
  const row = TILES + more;
  const index = Math.max(
    0,
    all.findIndex((s) => s.id === at),
  );
  const first = Math.max(0, Math.min(index - (index % row), all.length - row));
  const quick = all.slice(first, first + row);
  return (
    <div
      className={styles.gallery}
      role="group"
      aria-label={t('ribbon.groups.styles')}
      data-testid="styles-gallery"
      data-ribbon-grown={Math.max(0, quick.length - TILES) * STYLE_TILE_WIDTH}
    >
      {quick.map((s) => {
        const p = s.preview;
        const builtin = BUILTIN[s.id];
        const name = builtin ? t(builtin[1]) : s.name;
        return (
          <button
            key={s.id}
            type="button"
            className={styles.tile}
            data-style-id={s.id}
            data-style-command={builtin?.[0]}
            aria-pressed={s.id === at}
            title={name}
            disabled={disabled}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => apply(s.id)}
          >
            <span
              className={styles.sample}
              style={{
                fontFamily: `"${p.font}", serif`,
                fontSize: `${samplePx(p.size)}px`,
                fontWeight: p.bold ? 700 : 400,
                fontStyle: p.italic ? 'italic' : 'normal',
                textDecoration: p.underline ? 'underline' : 'none',
                color: `#${p.color}`,
              }}
            >
              AaBbCcDdEe
            </span>
            <span className={styles.name}>
              {!s.linked && <span aria-hidden="true">¶ </span>}
              {name}
            </span>
          </button>
        );
      })}
      <button
        type="button"
        className={styles.more}
        data-testid="styles-gallery-more"
        aria-label={t('commands.view.stylesPane')}
        title={t('commands.view.stylesPane')}
        disabled={disabled}
        onClick={onMore}
      >
        <ChevronDown size={14} />
      </button>
    </div>
  );
}

/**
 * The one-row ribbon's style box: the quick styles in a list, the style at the caret shown
 * (the online word processor's Styles box). Same list and command as the gallery.
 */
export function StylesBox({
  load,
  current,
  refreshKey,
  disabled,
  apply,
}: Omit<StylesGalleryProps, 'onMore'>) {
  const { t } = useTranslation();
  const [list, setList] = useState<DocStyleEntry[]>([]);
  useEffect(() => {
    if (disabled) return;
    let live = true;
    void load().then((l) => {
      if (live && l) setList(l);
    });
    return () => {
      live = false;
    };
  }, [load, refreshKey, disabled]);
  const at = current ?? 'Normal';
  const quick = visibleStyles(
    list.filter((s) => s.quick && s.kind === 'paragraph'),
    'recommended',
    '',
  );
  const name = (s: DocStyleEntry) => {
    const builtin = BUILTIN[s.id];
    return builtin ? t(builtin[1]) : s.name;
  };
  // The style at the caret stays listed even when it is not a quick style.
  const atEntry = list.find((s) => s.id === at);
  const options = quick.some((s) => s.id === at) || !atEntry ? quick : [atEntry, ...quick];
  return (
    <select
      className={styles.box}
      aria-label={t('ribbon.groups.styles')}
      data-testid="styles-box"
      value={options.some((s) => s.id === at) ? at : ''}
      disabled={disabled}
      onChange={(e) => apply(e.target.value)}
    >
      {!options.some((s) => s.id === at) && <option value="">{at}</option>}
      {options.map((s) => (
        <option key={s.id} value={s.id}>
          {name(s)}
        </option>
      ))}
    </select>
  );
}
