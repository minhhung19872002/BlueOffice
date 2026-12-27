import type {
  SlideAnimEffect,
  PageDisplayList,
  SlideAnimInfo,
  SlideCommand,
  SlideDesignChoice,
  SlideEditResult,
} from '@blueoffice/platform';
import { SLIDE_SIZES } from '@blueoffice/platform';
import { allColors, forget, type CustomDesign } from './customDesign';
import { BackgroundStyles, ThemeSets, type SetRow } from './designMenus';
import type { ThemeSetEdit } from './themeDialogs';
import { PasteMenu, TextBoxMenu } from './homeMenus';
import { LayoutGallery } from './layoutGallery';
import { Icon, Popover, type RibbonGroup, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import type { ReactNode } from 'react';
import {
  EMPHASIS_EFFECTS,
  ENTRANCE_EFFECTS,
  TRANSITIONS,
  base64Of,
  transitionDirs,
} from './AnimationPane';
import type { SmartArtPreviewLoader } from '@blueoffice/editor';
import { COLOR_MODES, type ColorMode } from './colorMode';
import { CASE_MODES } from './editing';
import type { PasteSpecialChoice } from './officeFeel';
import { ShapeColorMenu, type PaletteLoader } from './format/ShapeColorMenu';
import { EffectsMenu } from './fxMenus';
import { ArrangeMenu, arrangeCommands } from './arrangeMenus';
import { PaintMenu } from './paintMenus';
import { BulletMenu } from './bullets';
import styles from './ribbonTabs.module.css';
import { type MasterState } from './masterView';
import {
  EffectsPanel,
  QuickStylesPanel,
  ToDiagramPanel,
  WordArtPanel,
  canConvert,
  styleItems,
  type GalleryLoader,
} from './styleTools';
import { TimeField } from './timeField';
import { TRANSITION_GROUPS } from './transitionFx';
import { ShapeLibrary, shapeOf } from './shapeLibrary';
import { WindowList } from './viewTools';

/**
 * The main ribbon tabs of BlueSlide (Home, Insert, Design, Transitions, Animations, Review, View;
 * Slide Show is in `showTab.tsx`). Groups, their order and what is large follow the measurements
 * of the reference app; commands are the editor's registry commands.
 */

type T = (key: string, o?: Record<string, unknown>) => string;

/** A command of the registry as a ribbon item. */
export type CommandItem = (
  id: string,
  label: string,
  icon: ReactNode,
  size?: 'large' | 'small',
  checked?: boolean,
) => RibbonItem;

export interface RibbonContext {
  t: T;
  item: CommandItem;
  state: MasterState & {
    hasDeck: boolean;
    hasText: boolean;
    hasSelection: boolean;
    isShape?: boolean;
    isPicture?: boolean;
    /** Every selected object is a line with two ends. */
    openLine?: boolean;
    /** Align and Distribute go by the slide for several objects too. */
    alignToSlide?: boolean;
    mergeable?: boolean;
    multi?: boolean;
    isGroup?: boolean;
    styleable?: boolean;
    pageMaster?: unknown;
    transition?: string;
  };
  edit: SlideEditResult | null;
  run: (cmd: SlideCommand) => void;
  exec: (id: string) => void;
  /** Slides selected in the slide pane. */
  slides: number[];
  /** Colour sets, font sets and themes of one's own. */
  own?: CustomDesign;
  editThemeSet?: (x: ThemeSetEdit) => void;
  /** What the style galleries show in this slide's theme. */
  gallery?: GalleryLoader;
  /** Colours of this slide's theme. */
  palette?: PaletteLoader;
  /** Thumbnails of the smart diagram layouts. */
  diagrams?: SmartArtPreviewLoader;
  /** An answer of the engine that changes nothing. */
  query?: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
  /** A page the engine described, `width` CSS pixels wide. */
  drawPage?: (page: PageDisplayList, width: number) => ReactNode;
  /** Forms the copied shapes can be pasted in. */
  paste?: {
    choices: () => readonly PasteSpecialChoice[];
    onPick: (c: PasteSpecialChoice) => void;
  };
  /** A picture file as base64; `null` when none is chosen. */
  pickPicture?: () => Promise<string | null>;
  /** A colour from the screen (`RRGGBB`), where the platform can pick one. */
  pickColor?: () => Promise<string | null>;
}

/** Drawings of commands whose icon in the set belongs to another app or has one colour. */
export const SLIDE_ICONS: Record<string, string> = {
  'format.grow': 'format.growStep',
  'format.shrink': 'format.shrinkStep',
  'format.clearChar': 'format.clear',
  'insert.picture': 'insert.image',
  'insert.screenshot': 'slide.screenshot',
  'insert.screenRecording': 'slide.screenRecording',
  'insert.video': 'slide.video',
  'insert.audio': 'slide.audio',
  'insert.recordAudio': 'slide.audio',
  'review.hideInk': 'ink.hide',
  'review.deleteInk': 'ink.hide',
  'review.deleteAllInk': 'ink.hide',
  'file.saveAsShow': 'slide.saveShow',
  'file.exportVideo': 'slide.exportVideo',
  'file.checkUpdates': 'slide.whatsNew',
  'help.search': 'slide.help',
  'help.training': 'slide.training',
  'options.shortcuts': 'slide.shortcuts',
  'insert.headerFooter': 'slide.headerFooter',
  'insert.dateTime': 'slide.date',
  'insert.slideNumber': 'slide.number',
  'object.insert': 'slide.object',
  'anim.painter': 'format.painter',
  'review.thesaurus': 'slide.thesaurus',
  'review.checkDocument': 'slide.check',
  'review.readAloud': 'slide.readAloud',
  'review.translate': 'slide.translate',
  'review.comments': 'slide.comments',
  'review.versions': 'slide.compare',
  'ai.pane': 'slide.ai',
  'view.normal': 'slide.viewNormal',
  'view.outline': 'slide.viewOutline',
  'view.sorter': 'slide.viewSorter',
  'view.notesPage': 'slide.viewNotesPage',
  'view.reading': 'slide.viewReading',
  'view.notes': 'slide.notes',
  'view.zoomDialog': 'doc.zoom',
  'review.previousComment': 'doc.commentPrevious',
  'review.nextComment': 'doc.commentNext',
  'window.cascade': 'slide.windowArrange',
  'window.moveSplit': 'doc.split',
  'window.new': 'slide.windowNew',
  'window.arrangeAll': 'slide.windowArrange',
  'window.sideBySide': 'slide.windowSide',
  'window.syncScroll': 'slide.windowSync',
};

/** Shapes of the Shapes gallery: command, name and our own drawing on a 24-grid. */
export const SHAPE_TILES: { id: string; preset?: string; name: string; path: string }[] = [
  { id: 'insert.textBox', name: 'slideEditor.textBox', path: 'M3 5h18v14H3zM8 9h8M12 9v7' },
  { id: 'insert.rect', name: 'shapes.rect', path: 'M3 5h18v14H3z' },
  {
    id: 'insert.shape.roundRect',
    preset: 'roundRect',
    name: 'shapes.roundRect',
    path: 'M7 5h10a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a4 4 0 0 1 4-4z',
  },
  { id: 'insert.ellipse', name: 'shapes.ellipse', path: 'M12 5a9 7 0 1 0 0.01 0z' },
  { id: 'insert.triangle', name: 'shapes.triangle', path: 'M12 4l9 16H3z' },
  {
    id: 'insert.shape.rtTriangle',
    preset: 'rtTriangle',
    name: 'shapes.rtTriangle',
    path: 'M4 4v16h16z',
  },
  {
    id: 'insert.shape.diamond',
    preset: 'diamond',
    name: 'shapes.diamond',
    path: 'M12 3l9 9-9 9-9-9z',
  },
  {
    id: 'insert.shape.homePlate',
    preset: 'homePlate',
    name: 'shapes.pentagon',
    path: 'M3 6h13l5 6-5 6H3z',
  },
  {
    id: 'insert.shape.hexagon',
    preset: 'hexagon',
    name: 'shapes.hexagon',
    path: 'M7 5h10l4 7-4 7H7l-4-7z',
  },
  { id: 'insert.arrow', name: 'shapes.rightArrow', path: 'M3 9h11V5l7 7-7 7v-4H3z' },
  {
    id: 'insert.shape.leftArrow',
    preset: 'leftArrow',
    name: 'shapes.leftArrow',
    path: 'M21 9H10V5l-7 7 7 7v-4h11z',
  },
  {
    id: 'insert.shape.upArrow',
    preset: 'upArrow',
    name: 'shapes.upArrow',
    path: 'M9 21V10H5l7-7 7 7h-4v11z',
  },
  {
    id: 'insert.shape.downArrow',
    preset: 'downArrow',
    name: 'shapes.downArrow',
    path: 'M9 3v11H5l7 7 7-7h-4V3z',
  },
  {
    id: 'insert.shape.star5',
    preset: 'star5',
    name: 'shapes.star5',
    path: 'M12 3l2.6 5.6 6.1.7-4.5 4.2 1.2 6L12 16.6 6.6 19.5l1.2-6-4.5-4.2 6.1-.7z',
  },
  {
    id: 'insert.shape.wedgeRectCallout',
    preset: 'wedgeRectCallout',
    name: 'shapes.wedgeRectCallout',
    path: 'M3 4h18v11H11l-5 5v-5H3z',
  },
  { id: 'insert.connector', name: 'slideEditor.connect', path: 'M4 20L20 4' },
  { id: 'insert.elbowConnector', name: 'slideEditor.connector', path: 'M4 19h8V5h8' },
];

/** Character spacing choices, points (§21.1.2.3.9 rPr@spc). */
export const CHAR_SPACINGS = [
  ['veryTight', -3],
  ['tight', -1.5],
  ['normal', 0],
  ['loose', 3],
  ['veryLoose', 6],
] as const;
/** Text box directions (§21.1.2.1.1 bodyPr@vert). */
export const TEXT_DIRECTIONS = ['horz', 'vert', 'vert270', 'wordArtVert'] as const;
/** Vertical alignment of the text in its box (§21.1.2.1.1 bodyPr@anchor). */
export const TEXT_ANCHORS = ['t', 'ctr', 'b'] as const;
export const TEXT_COLUMNS = [1, 2, 3] as const;

const HIGHLIGHTS = [
  ...['FFFF00', '00FF00', '00FFFF', 'FF00FF', '0000FF', 'FF0000', '000080', '008080', '008000'],
  ...['800080', '800000', '808000', '808080', 'C0C0C0', '000000'],
];

const keepFocus = (e: { preventDefault: () => void }) => e.preventDefault();

/** The commands of a gallery as tiles (`tile` draws one). */
function Tiles({
  items,
  tile,
  onDone,
}: {
  items: RibbonItem[];
  tile: (i: RibbonItem) => ReactNode;
  onDone?: () => void;
}) {
  return (
    <>
      {items.map((i) => (
        <button
          key={i.id}
          type="button"
          className={styles.tile}
          data-command={i.id}
          aria-label={i.label}
          aria-pressed={i.checked}
          aria-disabled={i.enabled === false}
          title={i.label}
          onMouseDown={keepFocus}
          onClick={() => {
            if (i.enabled === false) return;
            onDone?.();
            i.onSelect();
          }}
        >
          {tile(i)}
        </button>
      ))}
    </>
  );
}

/** A ribbon gallery: the first tiles on the ribbon and every tile, in groups, under its arrow. */
export function Gallery({
  id,
  label,
  shown,
  groups,
  kind,
  nameOf = (i) => i.label,
}: {
  id: string;
  label: string;
  shown: RibbonItem[];
  groups: { heading: string; items: RibbonItem[] }[];
  /** What a tile looks like: a theme's colours, or an icon over its name. */
  kind: 'theme' | 'icon';
  /** Text under a tile's icon, when shorter than the command's name. */
  nameOf?: (i: RibbonItem) => string;
}) {
  const tile = (i: RibbonItem) =>
    kind === 'theme' ? (
      i.icon
    ) : (
      <>
        <Icon name={i.iconName ?? i.id} size={32} />
        <span className={styles.tileName}>{nameOf(i)}</span>
      </>
    );
  return (
    <div className={styles.gallery} role="group" aria-label={label}>
      <Tiles items={shown} tile={tile} />
      <Popover
        label={label}
        testId={`${id}-gallery`}
        menuId={id}
        className={styles.galleryMore}
        trigger={<ChevronDown size={14} aria-hidden />}
      >
        {(close) => (
          <div className={styles.galleryAll}>
            {groups.map((g) => (
              <div key={g.heading} role="group" aria-label={g.heading}>
                <div className={styles.heading} aria-hidden="true">
                  {g.heading}
                </div>
                <div className={styles.tiles}>
                  <Tiles items={g.items} tile={tile} onDone={close} />
                </div>
              </div>
            ))}
          </div>
        )}
      </Popover>
    </div>
  );
}

/** Outlines of the shapes on our themes that are neither a rectangle nor an ellipse. */
const CLIPS: Record<string, string> = {
  wave: 'polygon(0 15%, 12% 3%, 25% 0, 38% 5%, 62% 25%, 75% 30%, 88% 27%, 100% 15%, 100% 85%, 88% 97%, 75% 100%, 62% 95%, 38% 75%, 25% 70%, 12% 73%, 0 85%)',
  rtTriangle: 'polygon(0 0, 100% 100%, 0 100%)',
};

/** "Aa" in the theme's fonts over a strip of its colours. */
function ThemeTile({ choice, name }: { choice: Omit<SlideDesignChoice, 'id'>; name: string }) {
  return (
    <span
      className={styles.theme}
      style={
        choice.background && {
          background: `linear-gradient(#${choice.background[0]}, #${choice.background[1]})`,
        }
      }
    >
      <span className={styles.themeDecor} aria-hidden="true">
        {choice.decor?.map(({ rect: [x, y, w, h], ...d }, i) => (
          <span
            key={i}
            style={{
              left: `${x}%`,
              top: `${y}%`,
              width: `${w}%`,
              height: `${h}%`,
              borderRadius: d.round ? '50%' : undefined,
              clipPath: d.shape ? CLIPS[d.shape] : undefined,
              background: d.to ? `linear-gradient(90deg, #${d.color}, #${d.to})` : `#${d.color}`,
              opacity: d.opacity / 100,
            }}
          />
        ))}
      </span>
      <span
        className={styles.themeAa}
        style={choice.fonts ? { fontFamily: choice.fonts[0] } : undefined}
      >
        Aa
      </span>
      <span className={styles.themeName}>{name}</span>
      <span className={styles.themeColors}>
        {choice.colors.map((c, i) => (
          <span key={i} style={{ background: `#${c}` }} />
        ))}
      </span>
    </span>
  );
}

/** A variant: its background with the text colour and the accents on it. */
function VariantTile({ choice }: { choice: SlideDesignChoice }) {
  const [ground, text, ...accents] = choice.colors;
  return (
    <span className={styles.variant} style={{ background: `#${ground}`, color: `#${text}` }}>
      <span>Aa</span>
      <span className={styles.themeColors}>
        {accents.map((c, i) => (
          <span key={i} style={{ background: `#${c}` }} />
        ))}
      </span>
    </span>
  );
}

/** A named list. */
function SelectField({
  id,
  label,
  icon,
  value,
  options,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  icon?: string;
  value: string;
  options: [value: string, name: string][];
  disabled: boolean;
  onChange: (v: string) => void;
}) {
  return (
    <label className={styles.field}>
      {icon && <Icon name={icon} size={16} />}
      <span>{label}</span>
      <select
        data-testid={id}
        disabled={disabled}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      >
        {options.map(([v, name]) => (
          <option key={v} value={v}>
            {name}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Small helpers over the editor's `item`. */
export function kit({ item, state }: Pick<RibbonContext, 'item' | 'state'>) {
  const none = () => undefined;
  return {
    /** A small button showing its name. */
    named: (id: string, label: string, extra: Partial<RibbonItem> = {}): RibbonItem => ({
      ...item(id, label, null, 'small'),
      labelled: true,
      ...extra,
    }),
    /** A small icon button on `row`. */
    tiny: (id: string, label: string, extra: Partial<RibbonItem> = {}): RibbonItem => ({
      ...item(id, label, null, 'small'),
      ...extra,
    }),
    /** A large split button: the command and, under its arrow, `menu`. */
    split: (id: string, label: string, menu: RibbonItem[]): RibbonItem => ({
      ...item(id, label, null),
      menu,
    }),
    /** A button that only opens a menu; enabled with a deck open unless told otherwise. */
    drop: (
      id: string,
      label: string,
      iconName: string,
      menu: RibbonItem[],
      extra: Partial<RibbonItem> = {},
    ): RibbonItem => ({
      id,
      label,
      iconName,
      menu,
      menuOnly: true,
      size: 'large',
      enabled: state.hasDeck,
      onSelect: none,
      ...extra,
    }),
    /** A check box command. */
    check: (id: string, label: string, checked?: boolean): RibbonItem => ({
      ...item(id, label, null, 'small', checked),
      labelled: true,
      checkbox: true,
    }),
    /** A control of its own. */
    control: (
      id: string,
      label: string,
      render: ReactNode,
      extra: Partial<RibbonItem> = {},
    ): RibbonItem => ({ id, label, onSelect: none, render, ...extra }),
  };
}

/**
 * Small buttons between large ones stand in columns, three high, on every tab; menus stay
 * reachable when a group shrinks to icons.
 */
export function stacked(tab: RibbonTab): RibbonTab {
  return {
    ...tab,
    groups: tab.groups.map((g) => ({
      ...g,
      smallColumns: !g.items.some((i) => i.row),
      items: g.items.map((i) => (i.menu || i.menuContent ? { ...i, compactMenu: true } : i)),
    })),
  };
}

/**
 * Home: the small buttons of these groups show only their icon (the name is in the
 * tooltip), as the desktop presentation app does.
 */
const ICON_ONLY_GROUPS = ['clipboard', 'font', 'paragraph'];

function iconOnly(group: RibbonGroup): RibbonGroup {
  if (!ICON_ONLY_GROUPS.includes(group.id)) return group;
  return {
    ...group,
    items: group.items.map((i) =>
      i.size === 'small' && !i.render
        ? { ...i, labelled: false, icon: i.icon ?? <Icon name={i.iconName ?? i.id} size={20} /> }
        : i,
    ),
  };
}

/** The layouts of the deck as menu entries (`id` prefix and what picking one does). */
function layoutItems(
  { state, edit }: RibbonContext,
  prefix: string,
  heading: string,
  onPick: (layout: number) => void,
): RibbonItem[] {
  if (state.masterView) return [];
  const masters = edit?.design?.masters ?? [];
  return masters.flatMap((m) =>
    m.layouts.map((l, i) => ({
      id: `${prefix}.${l.index}`,
      label: l.name,
      iconName: 'slide.layout',
      menuHeading: i > 0 ? undefined : m.theme || m.name || heading,
      enabled: state.hasDeck,
      onSelect: () => onPick(l.index),
    })),
  );
}

/** Layout ▾ (Home and Design). */
function layoutMenu(c: RibbonContext, size: 'large' | 'small'): RibbonItem {
  const label = c.t('slideRibbon.layout');
  const menu = layoutItems(c, 'design.layout', c.t('slideEditor.design.groupLayouts'), (layout) =>
    c.run({ cmd: 'applyLayout', layout, slides: c.slides }),
  );
  return kit(c).drop('slide.layout', label, 'slide.layout', menu, {
    size,
    enabled: c.state.hasDeck && menu.length > 0,
    menuContent: (close) => <LayoutGallery c={c} items={menu} close={close} pressed />,
  });
}

/** New slide with its menu of layouts and the commands on slides. */
function newSlide(c: RibbonContext): RibbonItem {
  const { t, item } = c;
  const layouts = layoutItems(c, 'slide.newLayout', t('slideRibbon.newWithLayout'), (layout) =>
    c.run({ cmd: 'addSlide', layout }),
  );
  return {
    ...item('slide.new', t('slideEditor.newSlide'), null),
    menuContent: (close) => (
      <LayoutGallery
        c={c}
        items={layouts}
        close={close}
        more={(
          [
            ['slide.duplicate', 'slideMenus.duplicateSlides'],
            ['slide.fromOutline', 'slideMenus.fromOutline'],
            ['slide.reuse', 'slideMenus.reuse'],
          ] as const
        ).map(([id, key]) => ({
          id,
          label: t(key),
          icon: <Icon name={id} size={20} />,
          enabled: item(id, '', null).enabled !== false,
          // The pane of the reused slides is open.
          ...(id === 'slide.reuse' && { checked: !!item(id, '', null).checked }),
          onSelect: () => {
            close();
            c.exec(id);
          },
        }))}
      />
    ),
    // What `Find a command` offers.
    menu: [
      ...layouts,
      {
        ...item('slide.duplicate', t('slideEditor.duplicateSlide'), null),
        menuHeading: t('slideEditor.groupSlides'),
      },
      item('slide.fromOutline', t('slideEditor.outlineImport.command'), null),
      item('slide.reuse', t('slideEditor.reuse.command'), null),
      item('slide.delete', t('slideEditor.deleteSlide'), null),
      item('slide.hide', t('slideEditor.hideSlide'), null),
      item('slide.moveUp', t('slideEditor.moveSlideUp'), null),
      item('slide.moveDown', t('slideEditor.moveSlideDown'), null),
      item('slide.copy', t('slideEditor.copySlide'), null),
      item('slide.cut', t('slideEditor.cutSlide'), null),
      item('slide.paste', t('slideEditor.pasteSlide'), null),
    ],
  };
}

/** Shapes ▾: a gallery that arms the pointer with a shape. */
export function shapesMenu(c: RibbonContext): RibbonItem {
  const { t, item } = c;
  const label = t('commands.insert.shapes');
  const items = SHAPE_TILES.map((s) => ({
    ...item(s.id, t(s.name), <ShapeDrawing path={s.path} />),
    iconName: '',
  }));
  return kit(c).drop('insert.shapes', label, 'insert.shapes', items, {
    menuContent: (close) => (
      <ShapeLibrary t={t} label={label} enabled={c.state.hasDeck} exec={c.exec} close={close} />
    ),
  });
}

/** The shapes that can replace the outline of the selected one, as tiles. */
export function ChangeShapeTiles({
  t,
  exec,
  close,
}: {
  t: T;
  exec: (id: string) => void;
  close: () => void;
}) {
  return (
    <ShapeLibrary t={t} label={t('slideObject.changeShape')} change exec={exec} close={close} />
  );
}

/** The shapes in reach on the Home tab, in rows of six. */
const HOME_SHAPES = [
  'insert.textBox',
  'insert.line.line',
  'insert.line.lineArrow',
  'insert.rect',
  'insert.ellipse',
  'insert.shape.roundRect',
  'insert.triangle',
  'insert.line.elbow',
  'insert.line.elbowArrow',
  'insert.arrow',
  'insert.shape.downArrow',
  'insert.shape.pentagon',
  'insert.path.scribble',
  'insert.path.curve',
  'insert.line.curve',
  'insert.shape.leftBrace',
  'insert.shape.rightBrace',
  'insert.shape.star5',
];

/** Insert Shapes on Home and the format tabs: shapes in three rows, all under the arrow. */
export function shapesGallery(c: RibbonContext, home = false): RibbonItem {
  const { t, item } = c;
  const label = t('commands.insert.shapes');
  const ids = home ? HOME_SHAPES : SHAPE_TILES.slice(0, 9).map((s) => s.id);
  const items = ids.map((id) => {
    const s = shapeOf(id);
    return {
      ...item(id, t(s?.name ?? ''), <ShapeDrawing path={s?.path ?? ''} />),
      iconName: '',
    };
  });
  return {
    ...kit(c).control(
      home ? 'insert.shapes' : 'insert.shapesGallery',
      label,
      <div className={styles.shapeStrip} role="group" aria-label={label}>
        <div className={home ? `${styles.shapeRows} ${styles.six}` : styles.shapeRows}>
          <Tiles items={items} tile={(i) => i.icon} />
        </div>
        <Popover
          label={label}
          testId={home ? 'insert.shapes-menu' : 'shapes-gallery'}
          className={styles.galleryMore}
          trigger={<ChevronDown size={14} aria-hidden />}
        >
          {(close) => (
            <ShapeLibrary
              t={t}
              label={label}
              enabled={c.state.hasDeck}
              exec={c.exec}
              close={close}
            />
          )}
        </Popover>
      </div>,
    ),
    ...(home ? { menu: items } : {}),
  };
}

function ShapeDrawing({ path }: { path: string }) {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
      <path d={path} fill="none" stroke="currentColor" strokeWidth="1.5" />
    </svg>
  );
}

/** Arrange ▾: order, group, align and the selection pane. */
function arrangeMenu(c: RibbonContext): RibbonItem {
  return kit(c).drop(
    'slide.arrange',
    c.t('slideEditor.arrangeTab'),
    'slide.arrange',
    arrangeCommands(c),
    {
      menuContent: (close) => <ArrangeMenu c={c} close={close} />,
    },
  );
}

const noGallery: GalleryLoader = () => Promise.resolve(null);
export const noPalette: PaletteLoader = () => Promise.resolve(null);

/** Quick Styles ▾: the shape styles of the theme. */
function quickStylesMenu(c: RibbonContext): RibbonItem {
  const items = styleItems(c.t, c.item).quick();
  return kit(c).drop(
    'slide.quickStyles',
    c.t('slideStyles.quickStyles'),
    'slide.quickStyles',
    items,
    {
      enabled: !!c.state.styleable,
      menuContent: (close) => (
        <QuickStylesPanel t={c.t} items={items} load={c.gallery ?? noGallery} close={close} />
      ),
    },
  );
}

/** An icon over a bar of the colour in use (font colour, highlight). */
function colorIcon(name: string, hex: string | null | undefined, fallback: string) {
  return (
    <span className={styles.colorIcon}>
      <Icon name={name} size={16} />
      <span style={{ background: hex ? `#${hex}` : fallback }} />
    </span>
  );
}

export interface HomeOptions {
  painterOn: boolean;
  /** Shapes or slides are selected. */
  canCopy: boolean;
  fontBox: ReactNode;
  sizeBox: ReactNode;
  lineSpacings: readonly number[];
  onClipboardPane: () => void;
}

/** The Home tab. Save, Undo and Redo are in the title bar, files in the File screen. */
export function homeTab(c: RibbonContext, o: HomeOptions): RibbonTab {
  const { t, item, state, edit, run, exec } = c;
  const { named, tiny, split, drop, control } = kit(c);
  const f = edit?.format;
  const text = state.hasText;
  const diagrams = styleItems(t, item).diagrams();
  const textBox = (part: 'columns' | 'direction' | 'anchor') => (close: () => void) => (
    <TextBoxMenu c={c} part={part} close={close} />
  );
  const colorDrop = (
    id: string,
    label: string,
    icon: ReactNode,
    enabled: boolean,
    kind: 'color' | 'highlight',
    none?: { id: string; label: string },
    row?: 1 | 2,
  ): RibbonItem =>
    drop(
      `${id}Menu`,
      label,
      '',
      [item(id, label, icon), ...(none ? [item(none.id, none.label, null)] : [])],
      {
        icon,
        size: 'small',
        row,
        enabled,
        menuContent: (close) => (
          <ShapeColorMenu
            load={c.palette ?? noPalette}
            none={none?.label}
            standard={kind === 'highlight' ? HIGHLIGHTS : undefined}
            onPick={(color) => {
              close();
              if (color?.scheme) {
                const highlight = kind === 'highlight';
                run({ cmd: 'formatText', format: { kind: 'themeColor', highlight, color } });
              } else if (color) run({ cmd: 'formatText', format: { kind, hex: color.rgb } });
              else if (none) exec(none.id);
            }}
            onMore={() => {
              close();
              exec(id);
            }}
          />
        ),
      },
    );
  const shapeColor = (
    id: string,
    label: string,
    icon: ReactNode,
    none: { id: string; label: string },
    part: 'fill' | 'line',
  ): RibbonItem => ({
    ...drop(`${id}Menu`, label, '', [item(id, label, icon), item(none.id, none.label, null)], {
      icon,
      size: 'small',
      enabled: state.hasSelection,
      menuContent: (close) => <PaintMenu c={c} of="shape" part={part} close={close} />,
    }),
    labelled: true,
  });
  const bulletMenu = (kind: 'bullet' | 'number'): Partial<RibbonItem> => ({
    menu: [],
    menuContent: (close) => (
      <BulletMenu
        kind={kind}
        now={text ? f?.bullet : undefined}
        close={close}
        onPick={(bullet) => run({ cmd: 'formatText', format: { kind: 'bullet', bullet } })}
        onMore={() => exec(kind === 'bullet' ? 'format.bulletsDialog' : 'format.numberingDialog')}
      />
    ),
  });
  const font = (
    id: string,
    label: string,
    checked: boolean | undefined,
    iconName: string,
  ): RibbonItem => ({
    ...item(id, label, null, 'small', checked),
    iconName,
    row: 2,
  });
  const align = (id: string, label: string, checked: boolean): RibbonItem => ({
    ...item(id, label, null, 'small', checked),
    row: 2,
  });
  const tab: RibbonTab = {
    id: 'home',
    label: t('ribbon.tabs.home'),
    groups: [
      {
        id: 'clipboard',
        label: t('slideEditor.groupClipboard'),
        launcher: {
          id: 'edit.clipboardPanel',
          label: t('clipHistory.open'),
          onSelect: o.onClipboardPane,
        },
        items: [
          {
            ...split('edit.paste', t('slideEditor.paste'), [
              item('edit.paste', t('slideEditor.paste'), null),
              item('edit.pasteSpecial', t('commands.edit.pasteSpecial'), null),
            ]),
            menuContent: (close) => <PasteMenu c={c} close={close} />,
          },
          tiny('edit.cut', t('slideEditor.cut'), { enabled: o.canCopy }),
          tiny('edit.copy', t('slideEditor.copy'), {
            enabled: o.canCopy,
            menu: [
              item('edit.copy', t('slideEditor.copy'), null),
              item('edit.duplicate', t('slideEditor.duplicate'), null),
            ],
          }),
          tiny('format.painter', t('commands.format.painter'), { checked: o.painterOn }),
        ],
      },
      {
        id: 'slides',
        label: t('slideEditor.groupSlides'),
        items: [
          newSlide(c),
          { ...layoutMenu(c, 'small'), labelled: true },
          named('slide.reset', t('slideStyles.reset'), { tooltip: t('slideStyles.resetTip') }),
          drop('slide.section', t('slideRibbon.section'), 'slide.section', sectionItems(c), {
            size: 'small',
            labelled: true,
          }),
        ],
      },
      {
        id: 'font',
        label: t('slideEditor.groupFont'),
        launcher: {
          id: 'format.fontDialog',
          label: t('slideFeel.font.title'),
          onSelect: () => exec('format.fontDialog'),
          enabled: item('format.fontDialog', '', null).enabled,
        },
        items: [
          control('format.fontName', t('slideEditor.font'), o.fontBox, { row: 1 }),
          control('format.fontSize', t('slideEditor.fontSize'), o.sizeBox, { row: 1 }),
          tiny('format.grow', t('slideEditor.growFont'), { row: 1 }),
          tiny('format.shrink', t('slideEditor.shrinkFont'), { row: 1 }),
          tiny('format.clearChar', t('commands.format.clearChar'), { row: 1 }),
          font('format.bold', t('slideEditor.bold'), f?.bold, 'slide.bold'),
          font('format.italic', t('slideEditor.italic'), f?.italic, 'slide.italic'),
          font('format.underline', t('slideEditor.underline'), f?.underline, 'slide.underline'),
          font('format.shadow', t('slideRibbon.textShadow'), !!f?.shadow, 'slide.shadow'),
          font('format.strike', t('slideEditor.strike'), f?.strike, 'slide.strike'),
          drop(
            'format.charSpacing',
            t('slideRibbon.charSpacing'),
            'slide.charSpacing',
            [
              ...CHAR_SPACINGS.map(([k, points]) => ({
                ...item(`format.charSpacing.${k}`, t(`slideRibbon.spacing.${k}`), null),
                checked: text && (f?.spacing ?? 0) === points,
              })),
              item('format.fontDialog', t('slideRibbon.moreSpacing'), null),
            ],
            { size: 'small', row: 2, enabled: text },
          ),
          drop(
            'format.caseMenu',
            t('commands.format.changeCase'),
            'format.changeCase',
            CASE_MODES.map((m) => item(`format.case.${m}`, t(`commands.format.case.${m}`), null)),
            { size: 'small', row: 2, enabled: text },
          ),
          colorDrop(
            'format.highlight',
            t('slideEditor.highlight'),
            colorIcon('format.highlighter', f?.highlight, 'transparent'),
            text,
            'highlight',
            { id: 'format.noHighlight', label: t('slideEditor.noHighlight') },
            2,
          ),
          colorDrop(
            'format.color',
            t('slideEditor.fontColor'),
            colorIcon('format.fontColor', f?.color, 'var(--bo-text)'),
            text,
            'color',
            undefined,
            2,
          ),
        ],
      },
      {
        id: 'paragraph',
        label: t('slideEditor.groupParagraph'),
        launcher: {
          id: 'format.paragraphDialog',
          label: t('slideFormat.paragraph'),
          onSelect: () => exec('format.paragraphDialog'),
          enabled: item('format.paragraphDialog', '', null).enabled,
        },
        items: [
          tiny('format.bullets', t('slideEditor.bullets'), {
            row: 1,
            checked: !!f?.bullets,
            ...bulletMenu('bullet'),
          }),
          tiny('format.numbering', t('slideEditor.numbering'), {
            row: 1,
            checked: !!f?.numbering,
            ...bulletMenu('number'),
          }),
          tiny('format.outdent', t('slideEditor.outdent'), { row: 1 }),
          tiny('format.indent', t('slideEditor.indent'), { row: 1 }),
          drop(
            'format.lineSpacingMenu',
            t('slideEditor.lineSpacing'),
            'format.spacing',
            [
              ...o.lineSpacings.map((v) => ({
                ...item(`format.lineSpacing.${v}`, v.toLocaleString(), null),
                checked: text && (f?.lineSpacing ?? 1) === v,
              })),
              item('format.paragraphDialog', t('slideMenus.lineSpacingOptions'), null),
            ],
            { size: 'small', row: 1, enabled: text },
          ),
          align('format.alignLeft', t('slideEditor.alignLeft'), !!f?.hasText && f.align === 'left'),
          align('format.alignCenter', t('slideEditor.alignCenter'), f?.align === 'center'),
          align('format.alignRight', t('slideEditor.alignRight'), f?.align === 'right'),
          align('format.justify', t('commands.format.justify'), f?.align === 'justify'),
          drop(
            'format.columnsMenu',
            t('slideRibbon.columns'),
            'slide.columns',
            TEXT_COLUMNS.map((n) =>
              item(`format.columns.${n}`, t(`slideRibbon.columnCount.${n}`), null),
            ),
            { size: 'small', row: 2, enabled: text, menuContent: textBox('columns') },
          ),
          drop(
            'format.directionMenu',
            t('slideRibbon.textDirection'),
            'slide.textDirection',
            TEXT_DIRECTIONS.map((d) =>
              item(`format.direction.${d}`, t(`slideRibbon.direction.${d}`), null),
            ),
            {
              size: 'small',
              labelled: true,
              aside: true,
              enabled: text,
              menuContent: textBox('direction'),
            },
          ),
          drop(
            'format.anchorMenu',
            t('slideRibbon.alignText'),
            'slide.anchor',
            TEXT_ANCHORS.map((a) => item(`format.anchor.${a}`, t(`slideRibbon.anchor.${a}`), null)),
            {
              size: 'small',
              labelled: true,
              aside: true,
              enabled: text,
              menuContent: textBox('anchor'),
            },
          ),
          drop('format.toDiagramMenu', t('slideStyles.toDiagram'), 'slide.toDiagram', diagrams, {
            size: 'small',
            labelled: true,
            aside: true,
            enabled: canConvert(state),
            menuContent: (close) => (
              <ToDiagramPanel
                t={t}
                items={new Map(diagrams.map((i) => [i.id.split('.').at(-1) ?? '', i]))}
                load={c.diagrams ?? (() => Promise.resolve([]))}
                close={close}
              />
            ),
          }),
        ],
      },
      {
        id: 'drawing',
        label: t('slideEditor.groupDrawing'),
        launcher: {
          id: 'format.shapePane',
          label: t('slideFormat.shape'),
          onSelect: () => exec('format.shapePane'),
          enabled: item('format.shapePane', '', null).enabled,
        },
        items: [
          { ...shapesGallery(c, true), size: 'large' },
          arrangeMenu(c),
          quickStylesMenu(c),
          shapeColor(
            'format.fill',
            t('slideRibbon.shapeFill'),
            <Icon name="slide.fill" size={16} />,
            { id: 'format.noFill', label: t('slideEditor.noFill') },
            'fill',
          ),
          shapeColor(
            'format.line',
            t('slideRibbon.shapeOutline'),
            <Icon name="slide.outline" size={16} />,
            { id: 'format.noLine', label: t('slideRibbon.noOutline') },
            'line',
          ),
          drop('slide.effectsMenu', t('slideRibbon.shapeEffects'), 'slide.effects', [], {
            size: 'small',
            labelled: true,
            enabled: !!state.isShape || !!state.mergeable,
            menuContent: (close) => (
              <EffectsMenu c={c} of={state.isPicture ? 'picture' : 'shape'} close={close} />
            ),
          }),
        ],
      },
      {
        id: 'find',
        label: t('slideEditor.groupEdit'),
        items: [
          named('edit.find', t('commands.edit.find')),
          named('edit.replace', t('commands.edit.replace'), {
            menu: [
              item('edit.replace', t('commands.edit.replace'), null),
              {
                ...item('edit.replaceFonts', t('slideFormat.replaceFontsMenu'), null),
                iconName: 'format.fontDialog',
              },
            ],
          }),
          drop(
            'slide.select',
            t('slideRibbon.select'),
            'slide.select',
            [
              item('edit.selectAll', t('commands.edit.selectAll'), null),
              item('draw.select', t('slideMenus.selectObjects'), null),
              item('view.selectionPane', t('slideEditor.selectionPane'), null),
            ],
            { size: 'small', labelled: true },
          ),
        ],
      },
    ],
  };
  return {
    ...tab,
    groups: tab.groups.map((g) => ({ ...iconOnly(g), smallColumns: g.id === 'drawing' })),
  };
}

function fileItems({ t, item }: RibbonContext): RibbonItem[] {
  return [
    item('file.saveAs', t('commands.file.saveAs'), null),
    item('file.editTemplate', t('fileVariants.editTemplate'), null),
    item('design.saveThemeFile', t('fileVariants.saveThemeFile'), null),
    item('file.savePassword', t('commands.review.savePassword'), null),
    item('file.protect', t('protect.cmd.protect'), null),
    item('file.exportPdf', t('slideEditor.exportPdf'), null),
    item('file.exportPng', t('slideEditor.exportPng'), null),
    item('file.exportVideo', t('slideEditor.exportVideo'), null),
    item('file.exportDocs', t('slideExport.title'), null),
    item('file.exportPdfOptions', t('commands.file.exportPdfOptions'), null),
    item('file.print', t('slideEditor.print'), null),
  ];
}

/**
 * Commands that are on no tab (they have a key, a dialog or the File screen): `Find a command`
 * still offers them.
 */
export function searchOnlyTab(c: RibbonContext): RibbonTab {
  const { t, item } = c;
  return {
    id: 'more',
    label: t('ribbon.tabs.file'),
    groups: [
      {
        id: 'fileCommands',
        label: t('slideEditor.groupFile'),
        items: [
          item('file.new', t('commands.file.new'), null),
          item('file.open', t('slideEditor.open'), null),
          item('file.save', t('slideEditor.save'), null),
          ...fileItems(c),
          item('edit.undo', t('slideEditor.undo'), null),
          item('edit.redo', t('slideEditor.redo'), null),
          item('edit.delete', t('slideEditor.delete'), null),
          item('format.superscript', t('commands.format.superscript'), null),
          item('format.subscript', t('commands.format.subscript'), null),
          item('window.sideBySide', t('commands.window.sideBySide'), null),
          item('window.syncScroll', t('commands.window.syncScroll'), null),
          item('draw.pen', t('drawTools.pen'), null),
          item('draw.highlighter', t('drawTools.highlighter'), null),
        ],
      },
    ],
  };
}

function sectionItems({ t, item }: RibbonContext): RibbonItem[] {
  return (
    [
      'add',
      'rename',
      'remove',
      'removeWithSlides',
      'removeAll',
      'moveUp',
      'moveDown',
      'collapseAll',
      'expandAll',
    ] as const
  ).map((k) => item(`section.${k}`, t(`slideEditor.sections.${k}`), null));
}

/** Screenshot ▾: a whole window or screen, or a part of it. */
export function screenshotMenu({ t, item }: RibbonContext, size: 'large' | 'small'): RibbonItem {
  return {
    ...item('insert.screenshot', t('commands.insert.screenshot'), null, size),
    labelled: size === 'small',
    menu: [
      item('insert.screenshot', t('slideStyles.screenshotWhole'), null),
      {
        ...item('insert.screenClipping', t('commands.insert.screenClipping'), null),
        iconName: 'insert.screenshot',
      },
    ],
  };
}

/** Audio ▾: from a file or recorded. */
export function audioItem(c: RibbonContext, host: { microphone?: boolean }): RibbonItem {
  const { t, item } = c;
  const audio = t('recordTab.audio');
  return host.microphone
    ? kit(c).drop('insert.audioMenu', audio, 'slide.audio', [
        item('insert.audio', t('slideMenus.audioFile'), null),
        item('insert.recordAudio', t('slideMenus.recordAudio'), null),
      ])
    : item('insert.audio', audio, null);
}

/** Video, Audio ▾ and Screen Recording. */
export function mediaItems(
  c: RibbonContext,
  host: { record?: boolean; microphone?: boolean },
): RibbonItem[] {
  const { t, item } = c;
  return [
    item('insert.video', t('recordTab.video'), null),
    audioItem(c, host),
    ...(host.record ? [item('insert.screenRecording', t('recordTab.screen'), null)] : []),
  ];
}

/** The Insert tab. */
export function insertTab(
  c: RibbonContext,
  zoomItems: RibbonItem[],
  /** What the platform can capture and record. */
  host: { capture?: boolean; record?: boolean; microphone?: boolean } = {},
  /** Equation ▾. */
  equation?: RibbonItem,
): RibbonTab {
  const { t, item } = c;
  const { split, drop } = kit(c);
  const wordArt = styleItems(t, item).wordArt('insert');
  return {
    id: 'insert',
    label: t('ribbon.tabs.insert'),
    groups: [
      { id: 'slides', label: t('slideEditor.groupSlides'), items: [newSlide(c)] },
      {
        id: 'tables',
        label: t('ribbon.groups.tables'),
        items: [{ ...item('insert.table', t('slideEditor.table'), null), opensPanel: true }],
      },
      {
        id: 'images',
        label: t('slideRibbon.images'),
        items: [
          item('insert.picture', t('slideEditor.picture'), null),
          ...(host.capture ? [screenshotMenu(c, 'large')] : []),
          item('insert.photoAlbum', t('slideEditor.album.command'), null),
        ],
      },
      {
        id: 'illustrations',
        label: t('ribbon.groups.illustrations'),
        items: [
          shapesMenu(c),
          item('insert.icon', t('commands.insert.icon'), null),
          item('insert.model3d', t('slideEditor.model3d.insert'), null),
          item('insert.smartart', t('slideEditor.smartart.button'), null),
          item('insert.chart', t('slideEditor.chart'), null),
        ],
      },
      {
        id: 'links',
        label: t('slideActions.group'),
        items: [
          drop('insert.zoom', t('slideEditor.zoom.group'), 'slide.zoom', zoomItems),
          split('insert.link', t('slideActions.link'), [
            item('insert.link', t('slideActions.link'), null),
            item('link.remove', t('slideActions.removeLink'), null),
          ]),
          split('insert.action', t('slideActions.action'), [
            item('insert.action', t('slideActions.action'), null),
            item('insert.actionButtons', t('slideActions.buttons'), null),
          ]),
        ],
      },
      {
        id: 'comments',
        label: t('slideEditor.comments.title'),
        items: [item('review.newComment', t('slideRibbon.comment'), null)],
      },
      {
        id: 'text',
        label: t('slideEditor.groupText'),
        items: [
          item('insert.textBox', t('slideEditor.textBox'), null),
          item('insert.headerFooter', t('slideRibbon.headerFooter'), null),
          drop('insert.wordArtMenu', t('slideStyles.wordArt'), 'slide.wordArt', wordArt, {
            menuContent: (close) => (
              <WordArtPanel items={wordArt} load={c.gallery ?? noGallery} close={close} />
            ),
          }),
          item('insert.dateTime', t('slideRibbon.dateTime'), null),
          item('insert.slideNumber', t('slideRibbon.slideNumber'), null),
          split('object.insert', t('commands.object.insert'), [
            item('object.insert', t('commands.object.insert'), null),
            item('object.updateLinks', t('commands.object.updateLinks'), null),
          ]),
        ],
      },
      {
        id: 'symbols',
        label: t('ribbon.groups.symbols'),
        items: [
          ...(equation ? [equation] : []),
          item('insert.symbol', t('commands.insert.symbol'), null),
        ],
      },
      {
        id: 'media',
        label: t('ribbon.groups.media'),
        items: mediaItems(c, host),
      },
    ],
  };
}

/** Themes on the Design tab before its arrow. */
const THEMES_SHOWN = 6;

/** The Design tab: themes, colours, fonts, background, layout, slide size, design ideas. */
/** Slide Size ▾: Standard, Widescreen, Custom… */
export function slideSizeMenu(c: RibbonContext): RibbonItem {
  const { t, item, edit } = c;
  const now = edit?.design;
  const preset = (id: 'standard' | 'widescreen') => ({
    ...item(
      `design.size.${id}`,
      t(`slideSize.${id}`),
      null,
      'large',
      now?.cx === SLIDE_SIZES[id].cx && now.cy === SLIDE_SIZES[id].cy,
    ),
    iconName: `design.size.${id}`,
  });
  return kit(c).drop(
    'design.slideSizeMenu',
    t('slideEditor.design.slideSize'),
    'design.slideSize',
    [
      preset('standard'),
      preset('widescreen'),
      item('design.slideSize', t('slideSize.custom'), null),
    ],
  );
}

export function designTab(c: RibbonContext): RibbonTab {
  const { t, item, state, edit } = c;
  const { drop } = kit(c);
  const design = edit?.design;
  const themes = (design?.themes ?? []).map((x) => {
    const name = t(`slideEditor.design.theme.${x.id}`);
    return {
      ...item(`design.theme.${x.id}`, name, <ThemeTile choice={x} name={name} />),
      iconName: '',
    };
  });
  const colors = (design?.colorVariants ?? []).map((x) => ({
    ...item(
      `design.colors.${x.id}`,
      t(`slideEditor.design.theme.${x.id}`),
      null,
      'large',
      [`blueoffice ${x.id}`, x.id].includes(design?.colors.toLowerCase() ?? ''),
    ),
    iconName: '',
  }));
  const fonts = (design?.fontVariants ?? []).map((x) => ({
    ...item(
      `design.fonts.${x.id}`,
      t('slideEditor.design.fontsOf', { major: x.fonts?.[0], minor: x.fonts?.[1] }),
      <span style={x.fonts ? { fontFamily: x.fonts[0] } : undefined}>Aa</span>,
      'large',
      !!x.fonts && x.fonts.every((f, i) => f === design?.fontPair?.[i]),
    ),
    iconName: '',
  }));
  const own = c.own ?? { colors: [], fonts: [], themes: [] };
  const deckThemes = (design?.deckThemes ?? []).map((x) => ({
    ...item(
      `design.deckTheme.${x.master}`,
      t('themeSets.inDeck', { name: x.name }),
      <ThemeTile choice={x} name={x.name} />,
    ),
    iconName: '',
  }));
  const ownThemes = own.themes.map((x, i) => ({
    ...item(`design.customTheme.${i}`, x.name, <ThemeTile choice={x.look} name={x.name} />),
    iconName: '',
  }));
  const set = (id: string, name: string, checked: boolean): RibbonItem => ({
    ...item(id, name, null, 'large', checked),
    iconName: '',
  });
  const ownColors: SetRow[] = allColors(design?.customColors, own.colors).map((x, i) => ({
    item: set(`design.customColors.${i}`, x.name, design?.colors === x.name),
    colors: x.colors.slice(2, 10),
    onEdit: () => c.editThemeSet?.({ kind: 'colors', from: x }),
    onDelete: () => {
      forget('colors', x.name);
      if (design?.customColors?.some((d) => d.name === x.name))
        c.run({ cmd: 'forgetThemeColors', name: x.name });
    },
  }));
  const ownFonts: SetRow[] = own.fonts.map((x, i) => ({
    item: set(`design.customFonts.${i}`, x.name, design?.fonts === x.name),
    fonts: x.fonts,
    onEdit: () => c.editThemeSet?.({ kind: 'fonts', from: x }),
    onDelete: () => forget('fonts', x.name),
  }));
  // The colours and fonts the theme has now, whatever their name.
  const present = (id: string, label: string): RibbonItem => ({
    id,
    label,
    checked: true,
    onSelect: () => undefined,
  });
  const customizeColors = item('design.customizeColors', t('themeSets.customizeColors'), null);
  const customizeFonts = item('design.customizeFonts', t('themeSets.customizeFonts'), null);
  const grounds = (design?.grounds ?? []).map((x) => ({
    ...item(
      `design.ground.${x.id}`,
      t(`slideView.variant.${x.id}`),
      <VariantTile choice={x} />,
      'large',
      design?.ground === x.id,
    ),
    iconName: '',
  }));
  const effects = styleItems(t, item).effects();
  const themeFile = item('design.themeFile', t('slideEditor.design.themeFile'), null);
  const saveTheme = item('design.saveThemeFile', t('fileVariants.saveThemeFile'), null);
  const label = t('slideEditor.design.groupThemes');
  const wide = (i: RibbonItem) => ({
    ...i,
    icon: <span className={styles.themeFile}>{i.label}</span>,
  });
  const hide = `design.hideGraphics.${state.hideGraphics ? 'off' : 'on'}`;
  const reset = item('design.resetBackground', t('slideEditor.design.resetBackground'), null);
  const formatBackground = item(
    'design.formatBackground',
    t('slideFormat.formatBackgroundMenu'),
    null,
  );
  return {
    id: 'design',
    label: t('slideEditor.design.tab'),
    groups: [
      {
        id: 'designThemes',
        label,
        items: [
          {
            id: 'design.themes',
            label,
            size: 'large',
            onSelect: () => undefined,
            menu: [...deckThemes, ...ownThemes, ...themes, themeFile, saveTheme],
            render: (
              <Gallery
                id="design.themes"
                label={label}
                kind="theme"
                shown={[...deckThemes.slice(0, 1), ...themes].slice(0, THEMES_SHOWN)}
                groups={[
                  { heading: t('themeSets.thisPresentation'), items: deckThemes },
                  { heading: t('themeSets.customHead'), items: ownThemes },
                  { heading: t('themeSets.builtin'), items: themes },
                  {
                    heading: t('slideRibbon.fromFile'),
                    items: [wide(themeFile), wide(saveTheme)],
                  },
                ].filter((g) => g.items.length > 0)}
              />
            ),
          },
        ],
      },
      {
        id: 'designCustomize',
        label: t('slideEditor.design.groupCustomize'),
        items: [
          drop('design.variants', t('slideView.variants'), 'slide.variants', grounds, {
            enabled: state.hasDeck && grounds.length > 0,
            menuContent: (close) => (
              <div className={styles.variants} role="group" aria-label={t('slideView.variants')}>
                <Tiles items={grounds} tile={(i) => i.icon} onDone={close} />
              </div>
            ),
          }),
          drop(
            'design.colorsMenu',
            t('slideRibbon.colors'),
            'slide.themeColors',
            [...ownColors.map((r) => r.item), ...colors, customizeColors],
            {
              enabled: colors.some((i) => i.enabled),
              menuContent: (close) => (
                <ThemeSets
                  t={t}
                  label={t('slideRibbon.colors')}
                  testId="theme-color-sets"
                  groups={[
                    {
                      heading: t('themeSets.thisPresentation'),
                      rows: design?.scheme
                        ? [
                            {
                              item: present('design.colorsNow', design.colors),
                              colors: design.scheme.slice(2, 10),
                            },
                          ]
                        : [],
                    },
                    { heading: t('themeSets.customHead'), rows: ownColors },
                    {
                      heading: t('themeSets.builtin'),
                      rows: colors.map((i, n) => ({
                        item: i,
                        colors: design?.colorVariants[n]?.colors,
                      })),
                    },
                  ]}
                  commands={[customizeColors]}
                  close={close}
                />
              ),
            },
          ),
          drop(
            'design.fontsMenu',
            t('slideRibbon.fonts'),
            'slide.themeFonts',
            [...ownFonts.map((r) => r.item), ...fonts, customizeFonts],
            {
              enabled: fonts.some((i) => i.enabled),
              menuContent: (close) => (
                <ThemeSets
                  t={t}
                  label={t('slideRibbon.fonts')}
                  testId="theme-font-sets"
                  groups={[
                    {
                      heading: t('themeSets.thisPresentation'),
                      rows: design?.fontPair
                        ? [
                            {
                              item: present('design.fontsNow', design.fonts),
                              fonts: design.fontPair,
                            },
                          ]
                        : [],
                    },
                    { heading: t('themeSets.customHead'), rows: ownFonts },
                    {
                      heading: t('themeSets.builtin'),
                      rows: fonts.map((i, n) => ({
                        item: {
                          ...i,
                          label: design?.fontVariants[n]?.fonts?.join(' / ') ?? i.label,
                        },
                        fonts: design?.fontVariants[n]?.fonts,
                      })),
                    },
                  ]}
                  commands={[customizeFonts]}
                  close={close}
                />
              ),
            },
          ),
          drop('design.effectsMenu', t('slideStyles.effects'), 'slide.themeEffects', effects, {
            enabled: state.hasDeck && !state.pageMaster,
            menuContent: (close) => (
              <EffectsPanel items={effects} load={c.gallery ?? noGallery} close={close} />
            ),
          }),
          drop(
            'design.backgroundMenu',
            t('slideRibbon.background'),
            'slide.background',
            [
              reset,
              formatBackground,
              {
                ...item(hide, t('slideEditor.design.hideGraphics'), null),
                checked: !!state.hideGraphics,
              },
            ],
            {
              menuContent: (close) => (
                <BackgroundStyles c={c} close={close} commands={[formatBackground, reset]}>
                  <label className={styles.checkRow}>
                    <input
                      type="checkbox"
                      data-command={hide}
                      checked={!!state.hideGraphics}
                      onChange={() => {
                        close();
                        c.exec(hide);
                      }}
                    />
                    {t('slideEditor.design.hideGraphics')}
                  </label>
                </BackgroundStyles>
              ),
            },
          ),
        ],
      },
      {
        id: 'designSlides',
        label: t('slideEditor.groupSlides'),
        items: [...(state.masterView ? [] : [layoutMenu(c, 'large')]), slideSizeMenu(c)],
      },
      ...(state.masterView
        ? []
        : [
            {
              id: 'designIdeas',
              label: t('designIdeas.group'),
              items: [item('design.ideas', t('slideRibbon.designIdeas'), null)],
            },
          ]),
    ],
  };
}

/** Transitions on the ribbon before the gallery's arrow, as the reference orders them. */
const TRANSITIONS_SHOWN = [
  'none',
  'morph',
  'fade',
  'push',
  'wipe',
  'split',
  'reveal',
  'cut',
  'randomBar',
];

export interface TransitionOptions {
  /** Ask for a WAV file; `null` when cancelled. */
  pickSound: () => Promise<{ bytes: Uint8Array; name: string } | null>;
}

/** The Transitions tab. */
export function transitionsTab(c: RibbonContext, o: TransitionOptions): RibbonTab {
  const { t, item, state, edit, run } = c;
  const { named, drop, check, control } = kit(c);
  const tr = edit?.transition ?? null;
  const kind = tr?.kind ?? 'none';
  const all = TRANSITIONS.map((k) => {
    const i = item(`transition.${k}`, t(`slideEditor.transition.${k}`), null);
    return TRANSITIONS_SHOWN.includes(k) || k === 'cover'
      ? i
      : { ...i, iconName: 'slide.transition' };
  });
  const byId = new Map(all.map((i) => [i.id, i]));
  const pick = (kinds: readonly string[]) =>
    kinds.flatMap((k) => byId.get(`transition.${k}`) ?? []);
  const set = (
    patch: Omit<Extract<SlideCommand, { cmd: 'setTransition' }>['transition'], 'kind'>,
  ) => run({ cmd: 'setTransition', transition: { kind: 'keep', ...patch } });
  const dirs = tr ? (tr.dirs ?? transitionDirs(kind)) : [];
  const label = t('slideRibbon.transitionGroup');
  const sound = tr?.sound ?? null;
  const onSound = async (v: string) => {
    if (v === 'none' || v === 'stop') return set({ sound: v });
    if (v !== 'pick') return;
    const f = await o.pickSound();
    if (f) set({ soundData: base64Of(f.bytes), soundName: f.name });
  };
  return {
    id: 'transitions',
    label: t('slideEditor.transitionTab'),
    groups: [
      previewGroup(c, 'transition'),
      {
        id: 'transitionEffects',
        label,
        items: [
          {
            id: 'transition.gallery',
            label,
            size: 'large',
            onSelect: () => undefined,
            menu: all,
            render: (
              <Gallery
                id="transition.gallery"
                label={label}
                kind="icon"
                shown={pick(TRANSITIONS_SHOWN)}
                groups={[
                  { heading: t('slideEditor.transition.none'), items: pick(['none']) },
                  ...TRANSITION_GROUPS.map((g) => ({
                    heading: t(`slideEditor.transitionGroup.${g.group}`),
                    items: pick(g.kinds),
                  })),
                ]}
              />
            ),
          },
          drop(
            'transition.options',
            t('slideRibbon.effectOptions'),
            'slide.effectOptions',
            dirs.map((dir) => ({
              id: `transition.dir.${dir}`,
              label: t(`slideEditor.dir.${dir}`),
              iconName: 'slide.effectOptions',
              checked: (tr?.dir ?? dirs[0]) === dir,
              onSelect: () =>
                run({
                  cmd: 'setTransition',
                  transition: {
                    kind: kind as Extract<
                      SlideCommand,
                      { cmd: 'setTransition' }
                    >['transition']['kind'],
                    dir,
                  },
                }),
            })),
            { enabled: dirs.length > 0 },
          ),
        ],
      },
      {
        id: 'transitionTiming',
        label: t('slideEditor.groupTiming'),
        threeRows: true,
        items: [
          control(
            'transition.sound',
            t('slideEditor.transitionSound'),
            <SelectField
              id="ribbon-transition-sound"
              label={t('slideEditor.transitionSound')}
              icon="slide.sound"
              disabled={!tr}
              value={!sound ? 'none' : sound.stop ? 'stop' : 'file'}
              options={[
                ['none', t('slideEditor.sound.none')],
                ['stop', t('slideEditor.sound.stop')],
                ...(sound && !sound.stop
                  ? ([['file', sound.name || t('slideEditor.transitionSound')]] as [
                      string,
                      string,
                    ][])
                  : []),
                ['pick', t('slideEditor.sound.file')],
              ]}
              onChange={(v) => void onSound(v)}
            />,
            { size: 'small' },
          ),
          control(
            'transition.duration',
            t('slideEditor.durationSec'),
            <TimeField
              id="ribbon-transition-duration"
              label={t('slideEditor.durationSec')}
              icon="slide.clock"
              ms={tr?.durMs ?? null}
              min={0.1}
              disabled={!tr}
              onChange={(durMs) => set({ durMs })}
            />,
            { size: 'small' },
          ),
          named('transition.applyAll', t('slideEditor.applyAll')),
          control(
            'transition.advance',
            t('slideRibbon.advanceSlide'),
            <span className={styles.caption}>{t('slideRibbon.advanceSlide')}</span>,
            { size: 'small' },
          ),
          check('transition.onClick', t('slideRibbon.onClick'), tr?.advanceOnClick ?? true),
          control(
            'transition.after',
            t('slideEditor.advanceAfter'),
            <span className={styles.field}>
              <input
                type="checkbox"
                data-testid="ribbon-advance-after"
                aria-label={t('slideEditor.advanceAfter')}
                disabled={!state.hasDeck}
                checked={tr?.advanceAfterMs != null}
                // 0 = never by itself.
                onChange={(e) => set({ advanceAfterMs: e.target.checked ? 5000 : 0 })}
              />
              <TimeField
                id="ribbon-advance-seconds"
                minutes
                label={t('slideEditor.advanceAfter')}
                ms={tr?.advanceAfterMs ?? null}
                min={0.1}
                disabled={!state.hasDeck}
                onChange={(advanceAfterMs) => set({ advanceAfterMs })}
              />
            </span>,
            { size: 'small' },
          ),
        ],
      },
    ],
  };
}

function previewGroup({ t, item }: RibbonContext, id: 'anim' | 'transition'): RibbonGroup {
  const play = {
    ...item(`${id}.preview`, t('slideEditor.preview'), null),
    iconName: 'anim.preview',
  };
  return {
    id: 'animPreview',
    label: t('slideEditor.groupPreview'),
    items: [
      id === 'anim'
        ? { ...play, menu: [play, item('anim.autoPreview', t('slideMenus.autoPreview'), null)] }
        : play,
    ],
  };
}

/** The effect the Animations tab shows and edits: the first one of the selected shapes. */
export function currentAnimation(edit: SlideEditResult | null): SlideAnimInfo | null {
  const ids = new Set((edit?.selection ?? []).map((s) => s.id));
  return (edit?.animations ?? []).find((a) => ids.has(a.shapeId)) ?? null;
}

/** Effects of the gallery and of Add animation, by class. */
export const ANIMATION_CLASSES: {
  cls: 'entr' | 'emph' | 'exit';
  icon: string;
  effects: SlideAnimEffect[];
}[] = [
  { cls: 'entr', icon: 'slide.entrance', effects: ENTRANCE_EFFECTS },
  { cls: 'emph', icon: 'slide.emphasis', effects: EMPHASIS_EFFECTS },
  { cls: 'exit', icon: 'slide.exit', effects: ENTRANCE_EFFECTS },
];
const ANIMATIONS_SHOWN = ['appear', 'fade', 'flyIn', 'float', 'split', 'wipe'];

/** The Animations tab. */
export function animationsTab(c: RibbonContext): RibbonTab {
  const { t, item, state, edit, run } = c;
  const { named, drop, control } = kit(c);
  const a = currentAnimation(edit);
  const effects = (prefix: string, cls: (typeof ANIMATION_CLASSES)[number]) =>
    cls.effects.map((e) => {
      const i = item(
        `${prefix}.${cls.cls === 'entr' ? 'in' : cls.cls === 'exit' ? 'out' : 'emph'}.${e}`,
        cls.cls === 'entr'
          ? t(`slideEditor.effect.${e}`)
          : `${t(`slideEditor.effect.${e}`)} (${t(`slideEditor.animClass.${cls.cls}`)})`,
        null,
      );
      const drawn = cls.cls === 'entr' && ANIMATIONS_SHOWN.includes(e);
      return { ...i, iconName: drawn ? `anim.in.${e}` : cls.icon };
    });
  const groups = ANIMATION_CLASSES.map((x) => ({
    heading: t(`slideEditor.effectGroup.${x.cls}`),
    items: effects('anim', x),
  }));
  const none = item('anim.none', t('slideRibbon.noAnimation'), null);
  const entrances = new Map(groups[0]?.items.map((i) => [i.id, i]));
  const label = t('slideRibbon.animationGroup');
  const set = (patch: Omit<Extract<SlideCommand, { cmd: 'setAnimation' }>, 'cmd' | 'index'>) => {
    if (a) run({ cmd: 'setAnimation', index: a.index, ...patch });
  };
  const dirs = a?.dirs ?? [];
  const path = item('anim.drawPath', t('slideEditor.drawPath'), null);
  return {
    id: 'animations',
    label: t('slideEditor.animationsTab'),
    groups: [
      previewGroup(c, 'anim'),
      {
        id: 'animation',
        label,
        items: [
          {
            id: 'anim.gallery',
            label,
            size: 'large',
            onSelect: () => undefined,
            menu: [none, ...groups.flatMap((g) => g.items)],
            render: (
              <Gallery
                id="anim.gallery"
                label={label}
                kind="icon"
                shown={[
                  none,
                  ...ANIMATIONS_SHOWN.flatMap((e) => entrances.get(`anim.in.${e}`) ?? []),
                ]}
                groups={[{ heading: none.label, items: [none] }, ...groups]}
                nameOf={(i) =>
                  i.id === none.id
                    ? i.label
                    : t(`slideEditor.effect.${i.id.split('.').pop() ?? ''}`)
                }
              />
            ),
          },
          drop(
            'anim.options',
            t('slideRibbon.effectOptions'),
            'slide.effectOptions',
            dirs.map((direction) => ({
              id: `anim.dir.${direction}`,
              label: t(`slideEditor.animDir.${direction}`),
              iconName: 'slide.effectOptions',
              checked: (a?.direction ?? dirs[0]) === direction,
              onSelect: () => set({ direction }),
            })),
            { enabled: dirs.length > 0 },
          ),
        ],
      },
      {
        id: 'animAdvanced',
        label: t('slideRibbon.advancedAnimation'),
        items: [
          drop(
            'anim.addMenu',
            t('slideRibbon.addAnimation'),
            'slide.addAnimation',
            [
              ...ANIMATION_CLASSES.flatMap((x) =>
                effects('anim.add', x).map((i, n) => ({
                  ...i,
                  menuHeading: n === 0 ? t(`slideEditor.effectGroup.${x.cls}`) : undefined,
                })),
              ),
              {
                ...path,
                iconName: 'slide.path',
                menuHeading: t('slideEditor.effectGroup.path'),
              },
            ],
            { enabled: state.hasSelection },
          ),
          named('view.animationPane', t('slideEditor.animPane')),
          drop(
            'anim.triggerMenu',
            t('slideEditor.triggerShape'),
            'slide.trigger',
            [
              {
                id: 'anim.triggerSequence',
                label: t('slideEditor.triggerSequence'),
                iconName: 'slide.trigger',
                checked: a?.triggerShape == null,
                onSelect: () => set({ triggerShape: 0 }),
              },
              ...(edit?.objects ?? [])
                .filter((x) => x.id !== a?.shapeId)
                .map((x) => ({
                  id: `anim.triggerOn.${x.id}`,
                  label: t('slideEditor.triggerOnClickOf', { name: x.name || `#${x.id}` }),
                  iconName: 'slide.trigger',
                  checked: a?.triggerShape === x.id,
                  onSelect: () => set({ triggerShape: x.id }),
                })),
            ],
            { size: 'small', labelled: true, enabled: !!a },
          ),
          named('anim.painter', t('slideRibbon.animationPainter')),
        ],
      },
      {
        id: 'animTiming',
        label: t('slideEditor.groupTiming'),
        threeRows: true,
        items: [
          control(
            'anim.start',
            t('slideEditor.trigger'),
            <SelectField
              id="ribbon-anim-start"
              label={t('slideEditor.trigger')}
              icon="anim.preview"
              disabled={!a}
              value={a?.trigger ?? 'onClick'}
              options={(['onClick', 'withPrevious', 'afterPrevious'] as const).map((k) => [
                k,
                t(`slideEditor.triggers.${k}`),
              ])}
              onChange={(v) => set({ trigger: v as SlideAnimInfo['trigger'] })}
            />,
            { size: 'small' },
          ),
          control(
            'anim.duration',
            t('slideEditor.durationSec'),
            <TimeField
              id="ribbon-anim-duration"
              label={t('slideEditor.durationSec')}
              icon="slide.clock"
              ms={a?.durMs ?? null}
              min={0.1}
              disabled={!a}
              onChange={(durMs) => set({ durMs })}
            />,
            { size: 'small' },
          ),
          control(
            'anim.delay',
            t('slideEditor.delaySec'),
            <TimeField
              id="ribbon-anim-delay"
              label={t('slideEditor.delaySec')}
              icon="slide.clock"
              ms={a?.delayMs ?? null}
              min={0}
              disabled={!a}
              onChange={(delayMs) => set({ delayMs })}
            />,
            { size: 'small' },
          ),
          control(
            'anim.reorder',
            t('slideRibbon.reorder'),
            <span className={styles.caption}>{t('slideRibbon.reorder')}</span>,
            { size: 'small' },
          ),
          named('anim.moveEarlier', t('slideEditor.moveEarlier')),
          named('anim.moveLater', t('slideEditor.moveLater')),
        ],
      },
    ],
  };
}

/** The Review tab. */
export function reviewTab(c: RibbonContext): RibbonTab {
  const { t, item } = c;
  const { split, drop } = kit(c);
  const deletes = [
    item('review.deleteComment', t('commands.review.deleteComment'), null),
    item('review.deleteSlideComments', t('commands.review.deleteSlideComments'), null),
    item('review.deleteAllComments', t('commands.review.deleteAllComments'), null),
  ];
  return {
    id: 'review',
    label: t('ribbon.tabs.review'),
    groups: [
      {
        id: 'proofing',
        label: t('ribbon.groups.proofing'),
        items: [
          {
            ...split('review.spellingDialog', t('slideRibbon.spelling'), [
              item('review.spellingDialog', t('commands.review.spellingDialog'), null),
              item('review.spelling', t('commands.review.spelling'), null),
              item('review.autoCorrect', t('commands.review.autoCorrect'), null),
            ]),
            tooltip: t('commands.review.spellingDialog'),
          },
          item('review.thesaurus', t('commands.review.thesaurus'), null),
        ],
      },
      {
        id: 'check',
        label: t('slideRibbon.accessibility'),
        items: [
          kit(c).split('review.checkDocument', t('slideRibbon.checkDocument'), [
            item('review.checkDocument', t('slideRibbon.checkDocument'), null),
            { ...item('format.altText', t('docRibbon.altText'), null), iconName: 'doc.altText' },
          ]),
        ],
      },
      {
        id: 'language',
        label: t('ribbon.groups.language'),
        items: [
          split('review.translate', t('commands.review.translate'), [
            item('review.translate', t('commands.review.translate'), null),
            item('review.translateDeck', t('commands.review.translateDeck'), null),
          ]),
          item('review.language', t('slideMenus.language'), null),
        ],
      },
      {
        id: 'speech',
        label: t('ribbon.groups.speech'),
        items: [
          split('review.readAloud', t('slideRibbon.readAloud'), [
            item('review.readAloud', t('slideRibbon.readAloud'), null),
            item('review.readAloudNotes', t('readAloud.withNotes'), null),
          ]),
          item('edit.dictate', t('commands.edit.dictate'), null),
        ],
      },
      {
        id: 'comments',
        label: t('slideEditor.comments.title'),
        items: [
          item('review.newComment', t('slideRibbon.newComment'), null),
          drop('review.deleteMenu', t('slideView.deleteComments'), 'doc.commentDelete', deletes, {
            enabled: deletes.some((i) => i.enabled),
          }),
          item('review.previousComment', t('slideView.previous'), null),
          item('review.nextComment', t('slideView.next'), null),
          split('review.comments', t('slideRibbon.showComments'), [
            item('review.comments', t('slideView.commentsPane'), null),
            item('review.showMarkup', t('slideView.showMarkup'), null),
          ]),
        ],
      },
      {
        id: 'ink',
        label: t('slideMenus.ink'),
        items: [
          split('review.hideInk', t('docDraw.hideInk'), [
            item('review.hideInk', t('docDraw.hideInk'), null),
            item('review.deleteInk', t('slideMenus.deleteInk'), null),
            item('review.deleteAllInk', t('slideMenus.deleteAllInk'), null),
          ]),
        ],
      },
      {
        id: 'versions',
        label: t('versions.group'),
        items: [item('review.versions', t('slideRibbon.compareVersions'), null)],
      },
      {
        id: 'ai',
        label: t('ribbon.groups.ai'),
        items: [item('ai.pane', t('commands.ai.pane'), null)],
      },
    ],
  };
}

export interface ViewAids {
  ruler: boolean;
  grid: boolean;
  guides: boolean;
}

/** The View tab. */
export function viewTab(
  c: RibbonContext,
  aids: ViewAids,
  colorMode: ColorMode = 'color',
  /** The open windows of the app, this one first. */
  windows: RibbonItem[] = [],
): RibbonTab {
  const { t, item } = c;
  const { named, check, drop } = kit(c);
  return {
    id: 'view',
    label: t('slideEditor.viewTab'),
    groups: [
      {
        id: 'views',
        label: t('slideRibbon.presentationViews'),
        items: [
          item('view.normal', t('slideEditor.normal'), null),
          item('view.outline', t('slideEditor.views.outline'), null),
          item('view.sorter', t('slideEditor.sorter'), null),
          item('view.notesPage', t('slideEditor.views.notesPage'), null),
          item('view.reading', t('slideEditor.reading'), null),
        ],
      },
      {
        id: 'masterViews',
        label: t('slideEditor.views.groupMasters'),
        items: [
          item('view.slideMaster', t('slideEditor.master.view'), null),
          item('view.handoutMaster', t('slideEditor.views.handoutMaster'), null),
          item('view.notesMaster', t('slideEditor.views.notesMaster'), null),
        ],
      },
      {
        id: 'showAids',
        label: t('ribbon.groups.show'),
        launcher: {
          id: 'view.gridSettings',
          label: t('commands.view.gridSettings'),
          onSelect: () => c.exec('view.gridSettings'),
          enabled: c.state.hasDeck,
        },
        items: [
          check('view.ruler', t('commands.view.ruler'), aids.ruler),
          check('view.gridlines', t('commands.view.gridlines'), aids.grid),
          check('view.guides', t('commands.view.guides'), aids.guides),
          item('view.notes', t('commands.view.notes'), null),
        ],
      },
      {
        id: 'zoom',
        label: t('ribbon.groups.zoom'),
        items: [
          item('view.zoomDialog', t('ribbon.groups.zoom'), null),
          item('view.fitWindow', t('commands.view.fitSlide'), null),
        ],
      },
      {
        id: 'colorMode',
        label: t('slideColor.group'),
        items: COLOR_MODES.map((m) => ({
          ...item(`view.${m}`, t(`slideColor.${m}`), null, 'small', colorMode === m),
          labelled: true,
        })),
      },
      {
        id: 'window',
        label: t('ribbon.groups.window'),
        items: [
          item('window.new', t('commands.window.new'), null),
          named('window.arrangeAll', t('commands.window.arrangeAll'), {
            menu: [
              item('window.arrangeAll', t('commands.window.arrangeAll'), null),
              item('window.resetPosition', t('commands.window.resetPosition'), null),
            ],
          }),
          named('window.cascade', t('commands.window.cascade')),
          named('window.moveSplit', t('commands.window.moveSplit')),
          drop('window.switch', t('slideView.switchWindows'), 'doc.windowSwitch', windows, {
            enabled: true,
            menuContent: (close) => (
              <WindowList label={t('slideView.switchWindows')} windows={windows} close={close} />
            ),
          }),
        ],
      },
      {
        id: 'automation',
        label: t('slideRibbon.macros'),
        items: [
          drop('script.menu', t('slideRibbon.macros'), 'slide.macros', [
            item('script.editor', t('commands.view.scriptEditor'), null),
            item('script.record', t('commands.view.recordScript'), null),
            item('script.convertVba', t('commands.view.convertVba'), null),
            item('script.viewMacros', t('commands.view.viewMacros'), null),
          ]),
        ],
      },
    ],
  };
}
