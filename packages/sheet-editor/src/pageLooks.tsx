/**
 * Galleries of the Page Layout tab: Themes, Colors, Fonts and Effects (DrawingML clrScheme /
 * fontScheme / fmtScheme, ECMA-376 Part 1, §20.1.6). A pick is one `applyTheme` command.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, ThemePart, WorkbookThemes } from '@blueoffice/platform';
import type { RibbonItem } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './pageLooks.module.css';

interface Entry {
  id: string;
  label: string;
  /** Accent colours, `RRGGBB`. */
  colors?: string[];
  major?: string;
  minor?: string;
  current: boolean;
}

/** The choices of one gallery: a palette / font pair shared by two themes shows once. */
function entries(part: ThemePart, w: WorkbookThemes, t: (key: string) => string): Entry[] {
  if (part === 'effects')
    return w.effects.map((id) => ({
      id,
      label: t(`design.effects.${id}`),
      current: w.current.effects === id,
    }));
  const seen = new Set<string>();
  return w.themes
    .filter((th) => {
      const key =
        part === 'all' ? th.id : part === 'colors' ? th.colors.join() : `${th.major}|${th.minor}`;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .map((th) => ({
      id: th.id,
      label: t(`design.themes.${th.id}`),
      ...(part === 'fonts' ? {} : { colors: th.colors.slice(4, 10) }),
      ...(part === 'colors' ? {} : { major: th.major, minor: th.minor }),
      current:
        part === 'all'
          ? w.current.colors === th.id && w.current.fonts === th.id
          : w.current[part] === th.id,
    }));
}

export function ThemeGallery({
  part,
  label,
  host,
  exec,
  close,
  more = [],
}: {
  part: ThemePart;
  /** Accessible name. */
  label: string;
  host: SheetHost;
  exec: (cmd: SheetCommand) => Promise<unknown>;
  close: () => void;
  /** Commands under the gallery. */
  more?: RibbonItem[];
}) {
  const { t } = useTranslation();
  const [themes, setThemes] = useState<WorkbookThemes | null>(null);
  useEffect(() => {
    let live = true;
    host
      .exec<WorkbookThemes>({ cmd: 'workbookThemes' })
      .then((w) => {
        if (live) setThemes(w);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host]);
  return (
    <div
      className={styles.gallery}
      role="menu"
      aria-label={label}
      data-testid={`theme-${part}`}
      // The grid keeps the keyboard.
      onMouseDown={(e) => e.preventDefault()}
    >
      {themes &&
        entries(part, themes, t).map((e) => (
          <button
            key={e.id}
            type="button"
            role="menuitemradio"
            aria-checked={e.current}
            data-theme-id={e.id}
            className={styles.item}
            onClick={() => {
              close();
              void exec({ cmd: 'applyTheme', id: e.id, part });
            }}
          >
            <span className={styles.name}>{e.label}</span>
            {e.colors && (
              <span className={styles.swatches} aria-hidden="true">
                {e.colors.map((c, i) => (
                  <span key={i} style={{ background: `#${c}` }} />
                ))}
              </span>
            )}
            {e.major !== undefined && (
              <span className={styles.fonts}>
                {t('design.themeFonts', { major: e.major, minor: e.minor })}
              </span>
            )}
          </button>
        ))}
      {more.map((i) => (
        <button
          key={i.id}
          type="button"
          role="menuitem"
          data-command={i.id}
          disabled={i.enabled === false}
          className={styles.item}
          onClick={() => {
            close();
            i.onSelect();
          }}
        >
          <span className={styles.name}>{i.label}</span>
        </button>
      ))}
    </div>
  );
}
