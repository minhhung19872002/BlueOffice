/**
 * Menus of the Design tab: the theme's twelve background styles, and the colour sets with
 * their two grounds and six accents.
 */
import type { SlideBackgroundStyle, SlideDesignChoice } from '@blueoffice/platform';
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

/** The colour sets: a strip of eight colours and the name; the current one is marked. */
export function ColorSets({
  sets,
  items,
  close,
}: {
  sets: SlideDesignChoice[];
  items: RibbonItem[];
  close: () => void;
}) {
  return (
    <div className={styles.sets} data-testid="theme-color-sets" onKeyDown={(e) => gridKeys(e, 1)}>
      {items.map((i, n) => (
        <button
          key={i.id}
          type="button"
          className={styles.row}
          data-command={i.id}
          aria-pressed={!!i.checked}
          disabled={i.enabled === false}
          onClick={() => {
            close();
            i.onSelect();
          }}
        >
          <span className={styles.strip} aria-hidden="true">
            {sets[n]?.colors.map((x, k) => (
              <span key={k} style={{ background: `#${x}` }} />
            ))}
          </span>
          {i.label}
        </button>
      ))}
    </div>
  );
}
