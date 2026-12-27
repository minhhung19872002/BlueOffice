/**
 * Galleries of ready-made looks (`bo_engine::slide_edit::style_cmds`): Quick Styles of shapes,
 * WordArt, theme effects and text to a smart diagram. The tiles are drawn from what the engine
 * says each entry looks like in the slide's theme; every entry is a registry command.
 */
import {
  SMARTART_LIBRARY,
  smartArtPreviews,
  type CommandRegistry,
  type SmartArtPreviewLoader,
} from '@blueoffice/editor';
import type { SlideCommand, SlideLook, SlideStyleGallery } from '@blueoffice/platform';
import { Icon, Popover, type RibbonGroup, type RibbonItem } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useEffect, useId, useState, type CSSProperties, type ReactNode } from 'react';
import styles from './styleTools.module.css';

type T = (key: string, o?: Record<string, unknown>) => string;
export type GalleryLoader = () => Promise<SlideStyleGallery | null>;

/** Entries of the galleries (`QUICK_ROWS` × `QUICK_COLUMNS`; `WORD_ART` in rows of five). */
export const QUICK_COLUMNS = 7;
export const QUICK_ROWS = 9;
export const WORD_ART = 20;
/** The effect sets a theme can take (`bo_engine::design::EFFECT_SETS`). */
export const EFFECT_SETS = [
  'flat',
  'soft',
  'lifted',
  'glow',
  'inset',
  'gloss',
  'outline',
  'deep',
] as const;

/** Name of quick style `i`: what its row does and its colour. */
export const quickStyleName = (t: T, i: number) =>
  t('slideStyles.quickName', {
    look: t(`slideStyles.row.${Math.floor(i / QUICK_COLUMNS)}`),
    color:
      i % QUICK_COLUMNS === 0
        ? t('slideStyles.dark')
        : t('slideStyles.accent', { n: i % QUICK_COLUMNS }),
  });

export interface StyleState {
  hasDeck: boolean;
  hasText: boolean;
  hasSelection: boolean;
  multi?: boolean;
  /** The selection holds a shape, a line or a group. */
  styleable?: boolean;
  isShape?: boolean;
  /** Only pictures are selected. */
  isPicture?: boolean;
  mergeable?: boolean;
  masterView?: unknown;
  pageMaster?: unknown;
}

/** Layouts text can become: every category that needs no pictures. */
const DIAGRAMS = SMARTART_LIBRARY.filter((g) => g.category !== 'picture');

/** Register the commands of the galleries; returns the unregister function. */
export function registerStyleTools<S extends StyleState>(
  reg: CommandRegistry<S>,
  {
    run,
    slides,
    wordArtText,
  }: {
    run: (cmd: SlideCommand) => void;
    /** Slides selected in the slide pane. */
    slides: () => number[];
    /** Text of a new WordArt. */
    wordArtText: () => string;
  },
): () => void {
  const off: (() => void)[] = [];
  const add = (id: string, isEnabled: (s: S) => boolean, cmd: () => SlideCommand) =>
    off.push(reg.register({ id, isEnabled, run: () => run(cmd()) }));
  for (let i = 0; i < QUICK_ROWS * QUICK_COLUMNS; i++)
    add(
      `format.quickStyle.${i}`,
      (s) => !!s.styleable,
      () => ({ cmd: 'quickStyle', style: i }),
    );
  for (let i = 0; i < WORD_ART; i++) {
    add(
      `insert.wordArt.${i}`,
      (s) => s.hasDeck,
      () => ({ cmd: 'insertWordArt', style: i, text: wordArtText() }),
    );
    add(
      `format.wordArt.${i}`,
      (s) => s.hasSelection && s.hasText,
      () => ({ cmd: 'wordArtStyle', style: i }),
    );
  }
  add(
    'format.wordArt.clear',
    (s) => s.hasSelection && s.hasText,
    () => ({ cmd: 'wordArtStyle' }),
  );
  for (const id of EFFECT_SETS)
    add(
      `design.effects.${id}`,
      (s) => s.hasDeck && !s.pageMaster,
      () => ({ cmd: 'themeEffects', id }),
    );
  for (const layout of DIAGRAMS.flatMap((g) => g.layouts))
    add(`format.toSmartArt.${layout}`, canConvert, () => ({ cmd: 'textToSmartArt', layout }));
  for (const layout of PICTURE_DIAGRAMS)
    add(
      `picture.toSmartArt.${layout}`,
      (s) => !!s.isPicture && !s.masterView && !s.pageMaster,
      () => ({ cmd: 'picturesToSmartArt', layout }),
    );
  add(
    'slide.reset',
    (s) => s.hasDeck && !s.masterView && !s.pageMaster,
    () => ({ cmd: 'resetSlide', slides: slides() }),
  );
  return () => off.forEach((f) => f());
}

/** Diagrams that show the pictures of their entries. */
export const PICTURE_DIAGRAMS = DIAGRAMS.flatMap((g) =>
  g.category === 'picture' ? g.layouts : [],
);

/** One shape with text becomes a diagram, on a slide only. */
export const canConvert = (s: StyleState) =>
  s.hasSelection && s.hasText && !s.multi && !!s.isShape && !s.masterView && !s.pageMaster;

const px = (pt: number) => `${Math.round(pt * 100) / 100}px`;

const paint = (l: SlideLook) =>
  l.fill.length > 1
    ? `linear-gradient(${l.across ? 'to right' : 'to bottom'}, ${l.fill.join(', ')})`
    : (l.fill[0] ?? 'transparent');

/** A shape with look `l`, in CSS. */
export function lookStyle(l: SlideLook): CSSProperties {
  const shadows: string[] = [];
  if (l.shadow) {
    const [x, y, blur, color] = l.shadow;
    shadows.push(`${l.inset ? 'inset ' : ''}${px(x)} ${px(y)} ${px(blur)} ${color}`);
  }
  if (l.glow) shadows.push(`0 0 ${px(l.glow[0])} ${px(l.glow[0] / 3)} ${l.glow[1]}`);
  return {
    background: paint(l),
    border: `${px(l.line ? Math.min(3, Math.max(1, l.lineWidth)) : 1)} solid ${l.line ?? 'transparent'}`,
    color: l.text,
    boxShadow: shadows.join(', ') || undefined,
  };
}

/** The letter A in WordArt look `l`. */
export function WordArtTile({ look: l, size = 32 }: { look: SlideLook; size?: number }) {
  const gradient = useId();
  const fill = l.fill.length > 1 ? `url(#${gradient})` : (l.fill[0] ?? 'none');
  const shadow = l.shadow
    ? `drop-shadow(${px(l.shadow[0])} ${px(l.shadow[1])} ${px(l.shadow[2] / 2)} ${l.shadow[3]})`
    : undefined;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      aria-hidden="true"
      style={{ filter: shadow }}
    >
      {l.fill.length > 1 && (
        <defs>
          <linearGradient id={gradient} x1="0" y1="0" x2={l.across ? 1 : 0} y2={l.across ? 0 : 1}>
            {l.fill.map((c, i) => (
              <stop key={i} offset={i / (l.fill.length - 1)} stopColor={c} />
            ))}
          </linearGradient>
        </defs>
      )}
      <text
        x="16"
        y="26"
        textAnchor="middle"
        fontSize="29"
        fontWeight="700"
        fill={fill}
        stroke={l.line ?? 'none'}
        strokeWidth={l.line ? Math.max(0.8, l.lineWidth) : 0}
      >
        A
      </text>
    </svg>
  );
}

/** What the engine says the galleries look like; asked again when `load` changes. */
export function useGallery(load: GalleryLoader): SlideStyleGallery | null {
  const [gallery, setGallery] = useState<SlideStyleGallery | null>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (g) => live && setGallery(g),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load]);
  return gallery;
}

const keepFocus = (e: { preventDefault: () => void }) => e.preventDefault();

/** A tile that runs command `item`. */
function Tile({
  item,
  className,
  children,
  onDone,
}: {
  item: RibbonItem;
  className?: string;
  children: ReactNode;
  onDone?: () => void;
}) {
  return (
    <button
      type="button"
      className={className ?? styles.tile}
      data-command={item.id}
      aria-label={item.label}
      aria-pressed={item.checked || undefined}
      aria-disabled={item.enabled === false}
      title={item.label}
      onMouseDown={keepFocus}
      onClick={() => {
        if (item.enabled === false) return;
        onDone?.();
        item.onSelect();
      }}
    >
      {children}
    </button>
  );
}

const sample = (l: SlideLook | undefined, text: string) => (
  <span className={styles.shape} style={l && lookStyle(l)} aria-hidden="true">
    {text}
  </span>
);

/** The whole Quick Styles gallery: theme styles, then presets. */
export function QuickStylesPanel({
  t,
  items,
  load,
  close,
}: {
  t: T;
  items: RibbonItem[];
  load: GalleryLoader;
  close: () => void;
}) {
  const g = useGallery(load);
  const split = (g?.themeRows ?? 6) * QUICK_COLUMNS;
  const part = (from: number, to: number, heading: string) => (
    <div role="group" aria-label={heading}>
      <div className={styles.heading} aria-hidden="true">
        {heading}
      </div>
      <div className={styles.quick}>
        {items.slice(from, to).map((i, k) => (
          <Tile key={i.id} item={i} onDone={close}>
            {sample(g?.quick[from + k], t('slideStyles.sample'))}
          </Tile>
        ))}
      </div>
    </div>
  );
  return (
    <div data-testid="quick-styles">
      {part(0, split, t('slideStyles.themeStyles'))}
      {part(split, items.length, t('slideStyles.presets'))}
    </div>
  );
}

/** The WordArt gallery; `clear` is offered for text that has a style to lose. */
export function WordArtPanel({
  items,
  clear,
  load,
  close,
}: {
  items: RibbonItem[];
  clear?: RibbonItem;
  load: GalleryLoader;
  close: () => void;
}) {
  const g = useGallery(load);
  return (
    <div data-testid="word-art">
      <div className={styles.wordArt}>
        {items.map((i, k) => {
          const look = g?.wordArt[k];
          return (
            <Tile key={i.id} item={i} onDone={close}>
              {look && <WordArtTile look={look} />}
            </Tile>
          );
        })}
      </div>
      {clear && (
        <Tile item={clear} className={styles.wide} onDone={close}>
          {clear.label}
        </Tile>
      )}
    </div>
  );
}

/** Theme effects: the moderate and the intense effect of each set on two shapes. */
export function EffectsPanel({
  items,
  load,
  close,
}: {
  items: RibbonItem[];
  load: GalleryLoader;
  close: () => void;
}) {
  const g = useGallery(load);
  return (
    <div className={styles.effects} data-testid="theme-effects">
      {items.map((i) => {
        const id = i.id.split('.').pop();
        const looks = g?.effects.find((e) => e.id === id)?.looks;
        return (
          <Tile
            key={i.id}
            item={{ ...i, checked: g?.effect === id }}
            className={styles.effect}
            onDone={close}
          >
            <span className={styles.effectShapes} aria-hidden="true">
              <span className={styles.round} style={looks && lookStyle(looks[0])} />
              <span className={styles.square} style={looks && lookStyle(looks[1])} />
            </span>
            <span className={styles.effectName}>{i.label}</span>
          </Tile>
        );
      })}
    </div>
  );
}

/** Layouts of the smart diagram the selected text can become. */
export function ToDiagramPanel({
  t,
  items,
  load,
  close,
}: {
  t: T;
  /** By layout. */
  items: Map<string, RibbonItem>;
  load: SmartArtPreviewLoader;
  close: () => void;
}) {
  const [thumbs, setThumbs] = useState<Map<string, string>>(new Map());
  useEffect(() => {
    let live = true;
    smartArtPreviews(load, 'colorful', 'fill').then(
      (list) => live && setThumbs(new Map(list.map((p) => [p.layout, p.svg]))),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load]);
  return (
    <div className={styles.diagrams} data-testid="to-diagram">
      {DIAGRAMS.filter((g) => g.layouts.some((l) => items.has(l))).map((g) => {
        const name = t(`slideEditor.smartart.categories.${g.category}`);
        return (
          <div key={g.category} role="group" aria-label={name}>
            <div className={styles.heading} aria-hidden="true">
              {name}
            </div>
            <div className={styles.diagramRow}>
              {g.layouts.map((l) => {
                const i = items.get(l);
                const svg = thumbs.get(l);
                return (
                  i && (
                    <Tile key={l} item={i} className={styles.diagram} onDone={close}>
                      {svg ? (
                        <img
                          src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`}
                          alt=""
                          draggable={false}
                        />
                      ) : (
                        i.label
                      )}
                    </Tile>
                  )
                );
              })}
            </div>
          </div>
        );
      })}
    </div>
  );
}

/** Items of the galleries, from the editor's `item`. */
export function styleItems(t: T, item: (id: string, label: string, icon: ReactNode) => RibbonItem) {
  return {
    quick: () =>
      Array.from({ length: QUICK_ROWS * QUICK_COLUMNS }, (_, i) =>
        item(`format.quickStyle.${i}`, quickStyleName(t, i), null),
      ),
    wordArt: (prefix: 'insert' | 'format') =>
      Array.from({ length: WORD_ART }, (_, i) =>
        item(`${prefix}.wordArt.${i}`, t('slideStyles.wordArtN', { n: i + 1 }), null),
      ),
    effects: () =>
      EFFECT_SETS.map((id) => item(`design.effects.${id}`, t(`design.effects.${id}`), null)),
    pictureDiagrams: () =>
      PICTURE_DIAGRAMS.map((l) =>
        item(`picture.toSmartArt.${l}`, t(`slideEditor.smartart.layouts.${l}`), null),
      ),
    diagrams: () =>
      DIAGRAMS.flatMap((g) =>
        g.layouts.map((l) =>
          item(`format.toSmartArt.${l}`, t(`slideEditor.smartart.layouts.${l}`), null),
        ),
      ),
  };
}

/** Quick styles on the ribbon before the gallery's arrow: the filled ones. */
const SHOWN = Array.from({ length: QUICK_COLUMNS }, (_, i) => QUICK_COLUMNS + i);

/** Shape styles on the ribbon with the whole gallery under the arrow. */
function QuickStylesStrip({ t, items, load }: { t: T; items: RibbonItem[]; load: GalleryLoader }) {
  const g = useGallery(load);
  const label = t('slideStyles.shapeStyles');
  return (
    <div className={styles.strip} role="group" aria-label={label}>
      {SHOWN.map((k) => {
        const i = items[k];
        return (
          i && (
            <Tile key={i.id} item={i}>
              {sample(g?.quick[k], t('slideStyles.sample'))}
            </Tile>
          )
        );
      })}
      <Popover
        label={t('slideStyles.quickStyles')}
        testId="shape-styles-gallery"
        menuId="format.shapeStyles"
        className={styles.more}
        trigger={<ChevronDown size={14} aria-hidden />}
      >
        {(close) => <QuickStylesPanel t={t} items={items} load={load} close={close} />}
      </Popover>
    </div>
  );
}

/** Shape Styles and WordArt Styles of the Shape tab. */
export function shapeStyleGroups(
  t: T,
  item: (id: string, label: string, icon: ReactNode) => RibbonItem,
  load: GalleryLoader,
  canText: boolean,
): RibbonGroup[] {
  const make = styleItems(t, item);
  const quick = make.quick();
  const art = make.wordArt('format');
  const clear = item('format.wordArt.clear', t('slideStyles.clearWordArt'), null);
  return [
    {
      id: 'shapeStyles',
      label: t('slideStyles.shapeStyles'),
      items: [
        {
          id: 'format.shapeStyles',
          label: t('slideStyles.shapeStyles'),
          size: 'large',
          onSelect: () => undefined,
          menu: quick,
          render: <QuickStylesStrip t={t} items={quick} load={load} />,
        },
      ],
    },
    {
      id: 'wordArtStyles',
      label: t('slideStyles.wordArtStyles'),
      items: [
        {
          id: 'format.wordArtMenu',
          label: t('slideStyles.quickStyles'),
          icon: <Icon name="slide.wordArt" size={32} />,
          iconName: 'slide.wordArt',
          size: 'large',
          menuOnly: true,
          enabled: canText,
          onSelect: () => undefined,
          menu: [...art, clear],
          menuContent: (close) => (
            <WordArtPanel items={art} clear={clear} load={load} close={close} />
          ),
        },
      ],
    },
  ];
}
