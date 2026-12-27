/**
 * Menus of the Design tab: the theme's twelve background styles, and the colour sets with
 * their two grounds and six accents, and the font sets.
 */
import type { SlideBackgroundStyle } from '@blueoffice/platform';
import { ContextMenu, Icon, menuPointOf, type RibbonItem } from '@blueoffice/ui';
import { useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { gradientCss } from './format/FormatShapePane';
import styles from './designMenus.module.css';
import type { RibbonContext } from './ribbonTabs';

/** What a tile is painted with; a picture shows as the paper it would cover. */
export function groundCss({ fill }: SlideBackgroundStyle): string {
  if (fill.kind === 'solid') return `#${fill.color.rgb}`;
  if (fill.kind === 'gradient') return gradientCss(fill.stops, fill.path, fill.angle ?? 0, null);
  if (fill.kind === 'pattern') return `#${fill.bg.rgb}`;
  return '#fff';
}

const COLUMNS = 4;

/** Arrow keys inside a grid of buttons with `columns` columns. */
function gridKeys(e: KeyboardEvent<HTMLElement>, columns: number) {
  const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[e.key];
  if (!step) return;
  const all = [...e.currentTarget.querySelectorAll<HTMLButtonElement>('button')];
  const at = all.indexOf(document.activeElement as HTMLButtonElement);
  const to = all[at + step];
  if (at < 0 || !to) return;
  e.preventDefault();
  e.stopPropagation();
  to.focus();
}

/**
 * Background Styles: a click puts the style on every slide of the master, on the selected slides
 * when there are several; the context menu of a tile names both.
 */
export function BackgroundStyles({
  c,
  close,
  commands,
  children,
}: {
  c: RibbonContext;
  close: () => void;
  /** Format Background, Reset. */
  commands: RibbonItem[];
  children?: ReactNode;
}) {
  const { t } = c;
  const [menu, setMenu] = useState<{ style: number; x: number; y: number } | null>(null);
  const from = useRef<HTMLElement | null>(null);
  const design = c.edit?.design;
  const inMaster = !!c.state.masterView;
  const put = (style: number, only: boolean) => {
    close();
    c.run({ cmd: 'setBackgroundStyle', style, ...(only ? { slides: c.slides } : {}) });
  };
  return (
    <div className={styles.panel} data-testid="background-styles">
      <div
        className={styles.grid}
        role="group"
        aria-label={t('slideRibbon.background')}
        onKeyDown={(e) => gridKeys(e, COLUMNS)}
      >
        {(design?.backgroundStyles ?? []).map((s) => (
          <button
            key={s.id}
            type="button"
            className={styles.ground}
            data-style={s.id}
            aria-label={t('designMenus.style', { n: s.id })}
            title={t('designMenus.style', { n: s.id })}
            aria-pressed={design?.backgroundStyle === s.id}
            onClick={() => put(s.id, !inMaster && c.slides.length > 1)}
            onContextMenu={(e) => {
              e.preventDefault();
              // The ribbon has a context menu of its own.
              e.stopPropagation();
              if (inMaster) return;
              from.current = e.currentTarget;
              const at = e.clientX || e.clientY ? null : menuPointOf(e.currentTarget);
              setMenu({ style: s.id, x: at?.x ?? e.clientX, y: at?.y ?? e.clientY });
            }}
          >
            <span style={{ background: groundCss(s), color: `#${s.text}` }} aria-hidden="true">
              Aa
            </span>
          </button>
        ))}
      </div>
      {commands.map((i) => (
        <button
          key={i.id}
          type="button"
          className={styles.row}
          data-command={i.id}
          disabled={i.enabled === false}
          onClick={() => {
            close();
            i.onSelect();
          }}
        >
          {i.iconName ? <Icon name={i.iconName} size={16} /> : <span className={styles.gap} />}
          {i.label}
        </button>
      ))}
      {children}
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          label={t('designMenus.style', { n: menu.style })}
          testId="background-style-menu"
          items={[
            {
              id: 'all',
              label: t('designMenus.applyAll'),
              onSelect: () => put(menu.style, false),
            },
            {
              id: 'selected',
              label: t('designMenus.applySelected'),
              onSelect: () => put(menu.style, true),
            },
          ]}
          onClose={() => {
            setMenu(null);
            from.current?.focus();
          }}
        />
      )}
    </div>
  );
}

/** One line of a menu of colour or font sets. */
export interface SetRow {
  item: RibbonItem;
  /** The colours of a strip. */
  colors?: string[];
  /** Heading and body typeface. */
  fonts?: [string, string] | null;
  /** One's own set: edit and delete are in its context menu. */
  onEdit?: () => void;
  onDelete?: () => void;
}

/**
 * Theme colours or fonts under their heads (the deck's, one's own, ours), the current one marked;
 * below them the command that makes a new set.
 */
export function ThemeSets({
  t,
  label,
  testId,
  groups,
  commands,
  close,
}: {
  t: RibbonContext['t'];
  label: string;
  testId: string;
  groups: { heading: string; rows: SetRow[] }[];
  commands: RibbonItem[];
  close: () => void;
}) {
  const [menu, setMenu] = useState<{ row: SetRow; x: number; y: number } | null>(null);
  const from = useRef<HTMLElement | null>(null);
  const line = (i: RibbonItem, face: ReactNode, row?: SetRow) => (
    <button
      key={i.id}
      type="button"
      className={styles.row}
      data-command={i.id}
      aria-label={i.label}
      aria-pressed={row ? !!i.checked : undefined}
      aria-haspopup={row?.onDelete ? 'menu' : undefined}
      disabled={i.enabled === false}
      onClick={() => {
        close();
        i.onSelect();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        // The ribbon has a context menu of its own.
        e.stopPropagation();
        if (!row?.onDelete) return;
        from.current = e.currentTarget;
        const at = e.clientX || e.clientY ? null : menuPointOf(e.currentTarget);
        setMenu({ row, x: at?.x ?? e.clientX, y: at?.y ?? e.clientY });
      }}
    >
      {face}
    </button>
  );
  return (
    <div data-testid={testId} aria-label={label} role="group" onKeyDown={(e) => gridKeys(e, 1)}>
      <div className={styles.sets}>
        {groups
          .filter((g) => g.rows.length > 0)
          .map((g) => (
            <div key={g.heading} role="group" aria-label={g.heading}>
              <div className={styles.head} aria-hidden="true">
                {g.heading}
              </div>
              {g.rows.map((row) =>
                line(
                  row.item,
                  <>
                    {row.colors && (
                      <span className={styles.strip} aria-hidden="true">
                        {row.colors.map((x, k) => (
                          <span key={k} style={{ background: `#${x}` }} />
                        ))}
                      </span>
                    )}
                    {row.fonts ? (
                      <>
                        <span
                          className={styles.aa}
                          style={{ fontFamily: `"${row.fonts[0]}"` }}
                          aria-hidden="true"
                        >
                          Aa
                        </span>
                        <span className={styles.fonts}>
                          <span>{row.item.label}</span>
                          <span style={{ fontFamily: `"${row.fonts[0]}"` }}>{row.fonts[0]}</span>
                          <span style={{ fontFamily: `"${row.fonts[1]}"` }}>{row.fonts[1]}</span>
                        </span>
                      </>
                    ) : (
                      row.item.label
                    )}
                  </>,
                  row,
                ),
              )}
            </div>
          ))}
      </div>
      <div className={styles.foot}>
        {commands.map((i) =>
          line(
            i,
            <>
              <span className={styles.gap} />
              {i.label}
            </>,
          ),
        )}
      </div>
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          label={t('themeSets.options', { name: menu.row.item.label })}
          testId="theme-set-menu"
          items={[
            ...(menu.row.onEdit
              ? [
                  {
                    id: 'edit',
                    label: t('themeSets.edit'),
                    onSelect: () => {
                      close();
                      menu.row.onEdit?.();
                    },
                  },
                ]
              : []),
            {
              id: 'delete',
              label: t('themeSets.delete'),
              onSelect: () => menu.row.onDelete?.(),
            },
          ]}
          onClose={() => {
            setMenu(null);
            from.current?.focus();
          }}
        />
      )}
    </div>
  );
}
