/**
 * Shape Format and Picture Format: the contextual tabs of the pictures and shapes over the
 * cells, grouped like the desktop spreadsheet (black-box measurement of a 1520 px wide window
 * at 125 %). The galleries, menus and the pane are those of the slides and the documents; the
 * engine runs the slide's commands on the objects of the sheet (`formatShapes`).
 */
import {
  ArtisticPanel,
  PictureBorderPanel,
  PictureEffectsPanel,
  ObjectsSize,
  PictureSize,
  QuickStylesStrip,
  pictureTabLabels,
  registerPictureCommands,
  type CommandRegistry,
} from '@blueoffice/editor';
import type {
  PictureCommand,
  SheetCommand,
  SheetDrawing,
  SheetHost,
  SlideCommand,
  SlideEditResult,
  SlidePaintColor,
  SlidePaintFill,
  SheetObjectLink,
} from '@blueoffice/platform';
import {
  FormatShapePane,
  QUICK_COLUMNS,
  QUICK_ROWS,
  ShapeColorMenu,
  WORD_ART,
  WordArtPanel,
  WordArtTile,
  shapeStyleGroups,
  useGallery,
  warpPreviewLoader,
  type GalleryLoader,
  type PaletteLoader,
} from '@blueoffice/slide-editor/shapes';
import {
  Icon,
  PRESET_SHAPES,
  PictureActionsHub,
  Popover,
  SHAPE_GROUPS,
  ShapeEffectsMenu,
  StyleStrip,
  TextEffectsMenu,
  WARP_PRESETS,
  allEffectIds,
  effectOpOf,
  shapeIconPath,
  toBase64,
  usePictureTools,
  type EffectLabel,
  type RibbonGroup,
  type RibbonItem,
  type RibbonTab,
} from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import styles from './SheetEditor.module.css';
import { arrangeItems, ribbonButtons, type RibbonTools } from './ribbonTabs';

type T = RibbonTools['t'];
type Result = SlideEditResult | null;
/** A command for `formatShapes`. */
export type ShapeFormatCommand =
  SlideCommand | PictureCommand | { cmd: 'changeShape'; preset: string };

/** The text box and the lines, with their drawings; the engine knows them by these names. */
const LINES: Record<string, string> = {
  textBox: 'M3 5h18v14H3zM8 9h8M12 9v7',
  line: 'M4 4l16 16',
  lineArrow: 'M4 4l16 16M20 13v7h-7',
  lineDoubleArrow: 'M4 4l16 16M20 13v7h-7M4 11V4h7',
  elbow: 'M4 5h8v14h8',
  elbowArrow: 'M4 5h8v14h8M16 15l4 4-4 4',
  elbowDoubleArrow: 'M4 5h8v14h8M16 15l4 4-4 4M8 1L4 5l4 4',
  curve: 'M4 5c8 0 8 14 16 14',
  curveArrow: 'M4 5c8 0 8 14 16 14M16 15l4 4-4 4',
  curveDoubleArrow: 'M4 5c8 0 8 14 16 14M16 15l4 4-4 4M8 1L4 5l4 4',
};
type ShapeGroup = (typeof SHAPE_GROUPS)[number];
const LINE_GROUP: ShapeGroup = {
  id: 'lines',
  shapes: Object.keys(LINES).filter((s) => s !== 'textBox'),
};
/** The text box is the first of the basic shapes. */
const PRESET_GROUPS: readonly ShapeGroup[] = SHAPE_GROUPS.map((g) =>
  g.id === 'basic' ? { ...g, shapes: ['textBox', ...g.shapes] } : g,
);

/** Shapes to insert: the text box and the lines, then the preset geometries. */
export const SHEET_SHAPES: readonly string[] = ['textBox', ...LINE_GROUP.shapes, ...PRESET_SHAPES];

/** Those on the ribbon itself: three rows of seven, or two of eleven. */
const SHOWN = [
  'textBox',
  'line',
  'lineArrow',
  'rect',
  'ellipse',
  'roundRect',
  'triangle',
  'elbow',
  'elbowArrow',
  'curve',
  'rightArrow',
  'downArrow',
  'leftArrow',
  'upArrow',
  'diamond',
  'pentagon',
  'hexagon',
  'star5',
  'flowChartDocument',
  'cloud',
  'wedgeRectCallout',
];

/** Name of a shape of [`SHEET_SHAPES`]. */
export const shapeLabel = (t: T, id: string) =>
  id in LINES ? t(`sheetEditor.shapeTools.${id}`) : t(`presetShapes.name.${id}`);

/** What the commands need of the editor's state. */
export interface ShapeFormatState {
  hasWorkbook: boolean;
  /** The selected objects, by kind. */
  shapeKinds: {
    pictures: number;
    shapes: number;
    text: number;
    /** A group is among them. */
    group?: boolean;
    /** The link of the first one. */
    link?: SheetObjectLink | null;
  };
}

const some = (s: ShapeFormatState) => s.shapeKinds.pictures + s.shapeKinds.shapes > 0;

/** Registers the commands of the two tabs. */
export function registerShapeFormat<S extends ShapeFormatState>(
  reg: CommandRegistry<S>,
  o: {
    run: (s: S, cmd: ShapeFormatCommand) => void | Promise<unknown>;
    hub: PictureActionsHub;
    /** The next drag over the cells draws this shape. */
    arm: (shape: string) => void;
    /** Puts a WordArt of this style in the middle of the view. */
    putWordArt: (style: number) => Promise<unknown>;
    togglePane: () => void;
    paneOpen: boolean;
    altText: () => void;
  },
): void {
  const add = (id: string, isEnabled: (s: S) => boolean, cmd: ShapeFormatCommand) =>
    reg.register({ id, isEnabled, run: async (s) => void (await o.run(s, cmd)) });
  const shapes = (s: S) => s.shapeKinds.shapes > 0;
  const text = (s: S) => s.shapeKinds.text > 0;
  for (let i = 0; i < QUICK_ROWS * QUICK_COLUMNS; i++)
    add(`format.quickStyle.${i}`, shapes, { cmd: 'quickStyle', style: i });
  for (let i = 0; i < WORD_ART; i++)
    add(`format.wordArt.${i}`, text, { cmd: 'wordArtStyle', style: i });
  add('format.wordArt.clear', text, { cmd: 'wordArtStyle' });
  for (let i = 0; i < WORD_ART; i++)
    reg.register({
      id: `insert.wordArt.${i}`,
      isEnabled: (s) => s.hasWorkbook,
      run: async () => void (await o.putWordArt(i)),
    });
  for (const id of allEffectIds(WARP_PRESETS)) {
    const op = effectOpOf(id);
    if (op) add(id, shapes, { cmd: 'shapeEffects', op });
  }
  for (const id of SHEET_SHAPES) {
    reg.register({
      id: `insert.shape.${id}`,
      isEnabled: (s) => s.hasWorkbook,
      run: () => o.arm(id),
    });
    if (!(id in LINES)) add(`shape.change.${id}`, some, { cmd: 'changeShape', preset: id });
  }
  reg.register({
    id: 'shape.formatPane',
    isEnabled: some,
    isChecked: () => o.paneOpen,
    run: o.togglePane,
  });
  reg.register({ id: 'shape.altText', isEnabled: some, run: o.altText });
  registerPictureCommands(
    reg,
    (s) => s.shapeKinds.pictures > 0,
    () => o.hub.get(),
  );
}

function ShapeTile({ item: i, onDone }: { item: RibbonItem; onDone?: () => void }) {
  const id = i.id.slice(i.id.lastIndexOf('.') + 1);
  return (
    <button
      type="button"
      role={onDone && 'menuitem'}
      data-command={i.id}
      title={i.label}
      aria-label={i.label}
      disabled={i.enabled === false}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        onDone?.();
        i.onSelect();
      }}
    >
      <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true">
        <path
          d={LINES[id] ?? shapeIconPath(id)}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.3"
        />
      </svg>
    </button>
  );
}

/** The shapes under the names of their kinds. */
function ShapeTiles({
  t,
  groups,
  item,
  close,
}: {
  t: T;
  groups: readonly ShapeGroup[];
  item: (id: string) => RibbonItem;
  close: () => void;
}) {
  return (
    <div className={styles.shapeMenu} role="menu" aria-label={t('commands.insert.shapes')}>
      {groups.map((g) => (
        <div key={g.id} role="group" aria-label={t(`presetShapes.group.${g.id}`)}>
          <div className={styles.shapeKind} aria-hidden="true">
            {t(`presetShapes.group.${g.id}`)}
          </div>
          <div className={styles.shapeTiles}>
            {g.shapes.map((id) => (
              <ShapeTile key={id} item={item(id)} onDone={close} />
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}

const ALL_GROUPS = [LINE_GROUP, ...PRESET_GROUPS];

/** Insert Shapes: the usual shapes on the ribbon, all of them under the arrow. */
function shapesStrip({ t, item }: RibbonTools): RibbonItem {
  const one = (id: string) => item(`insert.shape.${id}`, shapeLabel(t, id), null, 'small');
  const label = t('commands.insert.shapes');
  return {
    id: 'insert.shapes',
    label,
    size: 'large',
    menu: SHEET_SHAPES.map(one),
    onSelect: () => undefined,
    render: (
      <div className={styles.shapeStrip} role="group" aria-label={label}>
        <div>
          {SHOWN.map((id) => (
            <ShapeTile key={id} item={one(id)} />
          ))}
        </div>
        <Popover
          label={label}
          testId="insert.shapes-menu"
          menuId="insert.shapes"
          className={styles.shapeMore}
          trigger={<ChevronDown size={14} aria-hidden="true" />}
        >
          {(close) => <ShapeTiles t={t} groups={ALL_GROUPS} item={one} close={close} />}
        </Popover>
      </div>
    ),
  };
}

/** WordArt looks on the ribbon, as many as the desktop shows. */
const WORD_ART_SHOWN = 3;

/** WordArt Styles: the first looks on the ribbon, all of them under the arrow. */
function WordArtStrip({
  label,
  items,
  clear,
  load,
  disabled,
}: {
  label: string;
  items: RibbonItem[];
  clear: RibbonItem | undefined;
  load: GalleryLoader;
  disabled: boolean;
}) {
  const g = useGallery(load);
  return (
    <StyleStrip
      label={label}
      count={WORD_ART_SHOWN}
      disabled={disabled}
      testId="format.wordArtMenu-menu"
      choices={items.map((i, k) => {
        const look = g?.wordArt[k];
        return { id: i.id, label: i.label, preview: look && <WordArtTile look={look} size={50} /> };
      })}
      onPick={(id) => items.find((i) => i.id === id)?.onSelect()}
    >
      {(close) => (
        <WordArtPanel items={items} {...(clear ? { clear } : {})} load={load} close={close} />
      )}
    </StyleStrip>
  );
}

/** Insert › Shapes ▾. */
export function shapesDrop({ t, item }: RibbonTools, size: 'large' | 'small'): RibbonItem {
  const one = (id: string) => item(`insert.shape.${id}`, shapeLabel(t, id), null, 'small');
  const items = SHEET_SHAPES.map(one);
  return {
    id: 'insert.shapes',
    label: t('commands.insert.shapes'),
    icon: <Icon name="insert.shapes" size={size === 'large' ? 32 : 16} />,
    iconName: 'insert.shapes',
    size,
    labelled: true,
    menuOnly: true,
    menu: items,
    enabled: items.some((i) => i.enabled !== false),
    onSelect: () => undefined,
    menuContent: (close) => <ShapeTiles t={t} groups={ALL_GROUPS} item={one} close={close} />,
  };
}

/** Hands the command what puts a WordArt into the present view. */
export class WordArtHub {
  private act: ((style: number) => Promise<void>) | null = null;

  set(act: (style: number) => Promise<void>): void {
    this.act = act;
  }

  async put(style: number): Promise<void> {
    await this.act?.(style);
  }
}

/** Insert › WordArt ▾. */
export function wordArtDrop({ t, item }: RibbonTools, load: GalleryLoader): RibbonItem {
  const items = Array.from({ length: WORD_ART }, (_, i) =>
    item(`insert.wordArt.${i}`, t('slideStyles.wordArtN', { n: i + 1 }), null, 'small'),
  );
  return {
    id: 'insert.wordArtMenu',
    label: t('slideStyles.wordArt'),
    icon: <Icon name="slide.wordArt" size={32} />,
    iconName: 'slide.wordArt',
    size: 'large',
    labelled: true,
    menuOnly: true,
    menu: items,
    enabled: items.some((i) => i.enabled !== false),
    onSelect: () => undefined,
    menuContent: (close) => <WordArtPanel items={items} load={load} close={close} />,
  };
}

const solid = (color: SlidePaintColor | null): SlidePaintFill =>
  color ? { kind: 'solid', color } : { kind: 'none' };

export interface ShapeFormatOptions extends RibbonTools {
  host: SheetHost | null;
  sheet: number;
  /** Indexes of the selected objects, and the objects as last listed. */
  shapes: readonly number[];
  objects: readonly SheetDrawing[];
  language: string;
  /** Counts the changes of the workbook. */
  revision: number;
  exec: <R>(cmd: SheetCommand) => Promise<R | null>;
  /** Runs a registry command. */
  execId: (id: string) => void;
  hub: PictureActionsHub;
  pickFile: () => Promise<{ bytes: Uint8Array; name: string } | null>;
  fail: (e: unknown) => void;
  focusGrid: () => void;
  /** Selects a diagram the pictures have become. */
  onSmartArt: (index: number) => void;
}

const PICTURE_LAYOUTS = ['picture', 'pictureStrip'] as const;
type PictureLayout = (typeof PICTURE_LAYOUTS)[number];

/** Picture Layout ▾: the diagram layouts that show pictures. */
function PictureLayouts({
  host,
  t,
  onPick,
}: {
  host: SheetHost | null;
  t: T;
  onPick: (layout: PictureLayout) => void;
}) {
  const [svgs, setSvgs] = useState<ReadonlyMap<string, string>>(new Map());
  useEffect(() => {
    let live = true;
    host
      ?.exec<{ previews: { layout: string; svg: string }[] }>({ cmd: 'smartArtPreviews' })
      .then((r) => live && setSvgs(new Map(r.previews.map((p) => [p.layout, p.svg]))))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host]);
  return (
    <div className={styles.pictureLayouts} role="menu" aria-label={t('docR7.cmd.pictureLayout')}>
      {PICTURE_LAYOUTS.map((layout) => {
        const name = t(`slideEditor.smartart.layouts.${layout}`);
        const svg = svgs.get(layout);
        return (
          <button
            key={layout}
            type="button"
            role="menuitem"
            title={name}
            aria-label={name}
            data-picture-layout={layout}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onPick(layout)}
          >
            {svg && <img alt="" src={`data:image/svg+xml;utf8,${encodeURIComponent(svg)}`} />}
          </button>
        );
      })}
    </div>
  );
}

const NO_TABS: RibbonTab[] = [];

export interface ShapeFormat {
  tabs: RibbonTab[];
  dialogs: ReactNode;
  /** Content of the Format Shape pane. */
  pane: ReactNode;
  /** Colours of the workbook's theme. */
  palette: PaletteLoader;
}

/** The two tabs, their dialogs and the Format Shape pane for the selected objects. */
/** One side of several objects made `points` long, each from its own corner; the other side follows
 * where the object keeps its proportions. */
export function sizeCommands(
  sheet: number,
  objects: readonly Pick<SheetDrawing, 'kind' | 'index' | 'rect' | 'lockAspect'>[],
  side: 'w' | 'h',
  points: number,
): SheetCommand[] {
  return objects.flatMap(({ kind, index, rect, lockAspect }) => {
    if (!rect || !rect[side]) return [];
    const other = side === 'w' ? rect.h : rect.w;
    const own = points - rect[side];
    const follows = lockAspect ? (other * own) / rect[side] : 0;
    const size: [number, number] = side === 'w' ? [own, follows] : [follows, own];
    const cmd = kind === 'chart' ? 'moveChartBy' : 'moveShape';
    return [{ cmd, sheet, index, by: [0, 0], size }];
  });
}

export function useShapeFormat(o: ShapeFormatOptions): ShapeFormat {
  const { t, item, host, sheet, shapes, objects, language, revision, exec, execId, hub } = o;
  const { pickFile, fail } = o;
  const picked = shapes.join(',');
  const indexes = useMemo(() => (picked ? picked.split(',').map(Number) : []), [picked]);
  const query = useCallback(
    async (command: ShapeFormatCommand): Promise<Result> => {
      try {
        const r = await host?.exec<{ result: Result }>({
          cmd: 'formatShapes',
          sheet,
          indexes,
          command,
        });
        return r?.result ?? null;
      } catch {
        // The object is gone: the list follows.
        return null;
      }
    },
    [host, sheet, indexes],
  );
  const send = useCallback(
    async (command: ShapeFormatCommand): Promise<Result> =>
      (await exec<{ result: Result }>({ cmd: 'formatShapes', sheet, indexes, command }))?.result ??
      null,
    [exec, sheet, indexes],
  );
  const run = useCallback((cmd: ShapeFormatCommand) => void send(cmd), [send]);
  // Galleries in the theme of the workbook: asked when a tab opens.
  const loadStyles = useMemo<GalleryLoader>(
    () => async () => (await query({ cmd: 'styleGallery' }))?.styleGallery ?? null,
    [query],
  );
  const loadPalette = useMemo<PaletteLoader>(
    () => async () => (await query({ cmd: 'paintPalette' }))?.paintPalette ?? null,
    [query],
  );
  const loadWarps = useMemo(() => warpPreviewLoader(query), [query]);

  const pictures = objects.filter((x) => x.object === 'picture').length;
  const others = objects.length - pictures;
  const picture = usePictureTools({
    labels: pictureTabLabels(t),
    enabled: pictures > 0,
    selectionKey: `${sheet}:${picked}`,
    revision,
    run: (c) => {
      const reads = /^picture(Info|Previews|ArtisticPreviews|BackgroundPreview)$/.test(c.cmd);
      return (reads ? query : send)(c as ShapeFormatCommand) as ReturnType<
        Parameters<typeof usePictureTools>[0]['run']
      >;
    },
    exec: execId,
    pickFile,
    hub,
    onError: (code) => fail(new Error(code)),
  });

  const one = objects.length === 1 ? objects[0] : undefined;
  const box = one?.rect;
  const several = objects.length > 1 ? objects.flatMap((x) => x.rect ?? []) : [];
  /** The last size asked for, and of what. */
  const sized = useRef('');
  const edit = useMemo(
    () => ({ selection: { length: indexes.length }, slide: sheet, revision }),
    [indexes, sheet, revision],
  );
  const pane = (
    <FormatShapePane
      edit={edit}
      query={query}
      run={run}
      pickPicture={async () => {
        const f = await pickFile();
        return f ? toBase64(f.bytes) : null;
      }}
    />
  );

  const tools = { t, item };
  const b = ribbonButtons(tools);
  const drop = (
    id: string,
    label: string,
    icon: string,
    menuContent: (close: () => void) => ReactNode,
    extra?: Partial<RibbonItem>,
  ): RibbonItem => ({
    id,
    label,
    icon: <Icon name={icon} size={16} />,
    iconName: icon,
    size: 'small',
    labelled: true,
    menuOnly: true,
    menu: [],
    onSelect: () => undefined,
    menuContent,
    ...extra,
  });
  const colors = (none: string, onPick: (c: SlidePaintColor | null) => void) => (
    <ShapeColorMenu load={loadPalette} none={none} onPick={onPick} />
  );
  /** Colour, weight and dashes of an outline. */
  const outline = (close: () => void, set: (line: Record<string, unknown>) => void) => (
    <PictureBorderPanel
      close={close}
      send={(c) => {
        if (c.cmd !== 'pictureBorder') return;
        set({
          ...(c.weight === undefined ? {} : { width: c.weight }),
          ...(c.dash === undefined ? {} : { dash: c.dash }),
        });
      }}
      colors={colors(t('slideRibbon.noOutline'), (color) => {
        close();
        set({ fill: solid(color) });
      })}
    />
  );
  const effectLabel: EffectLabel = (key, vars) => t(`shapeEffects.${key}`, vars);
  const accessibility: RibbonGroup = {
    id: 'shapeAccessibility',
    label: t('docRibbon.groups.accessibility'),
    items: [
      b.big('shape.altText', {
        label: t('docRibbon.altText'),
        icon: <Icon name="doc.altText" size={32} />,
        iconName: 'doc.altText',
      }),
    ],
  };
  // Three rows, as the columns of the groups beside it.
  const arrange = {
    ...b.group('arrange', arrangeItems(b)),
    threeRows: true,
    smallColumns: true,
  };
  const launcher = {
    id: 'shape.formatPane',
    label: t('slideFormat.shape'),
    onSelect: () => execId('shape.formatPane'),
  };
  const size = (extra: RibbonItem[]): RibbonGroup => ({
    id: 'shapeSize',
    label: t('pictureTools.groupSize'),
    launcher,
    items: [
      ...extra,
      {
        id: 'shape.size',
        label: t('pictureTools.groupSize'),
        onSelect: () => undefined,
        enabled: !!box || several.length > 1,
        render: (
          // Enter takes the size and goes back to the sheet.
          <div onKeyDown={(e) => e.key === 'Enter' && o.focusGrid()}>
            {several.length > 1 ? (
              <ObjectsSize
                sizes={several}
                language={language}
                onSide={(side, points) => {
                  const told = [
                    revision,
                    picked,
                    side,
                    points,
                    ...several.map((s) => s[side]),
                  ].join();
                  if (sized.current === told) return;
                  sized.current = told;
                  void exec({ cmd: 'batch', cmds: sizeCommands(sheet, objects, side, points) });
                }}
              />
            ) : (
              <PictureSize
                size={box ? { width: box.w, height: box.h } : null}
                language={language}
                free={!one?.lockAspect}
                onResize={(width, height) => {
                  if (!one || !box) return;
                  // Enter and leaving the field both tell the size: the second one is no change.
                  // (Undone, the same size can be asked for again: another revision.)
                  const told = [revision, one.index, box.w, box.h, width, height].join();
                  if (sized.current === told) return;
                  sized.current = told;
                  const by: [number, number] = [0, 0];
                  const change: [number, number] = [width - box.w, height - box.h];
                  void exec({ cmd: 'moveShape', sheet, index: one.index, by, size: change });
                }}
              />
            )}
          </div>
        ),
      },
    ],
  });
  const tabs: RibbonTab[] = [];
  if (others > 0) {
    const text = objects.some((x) => x.takesText);
    const [look, art] = shapeStyleGroups(
      t,
      (id, label, icon) => item(id, label, icon),
      loadStyles,
      text,
    );
    // Several charts only: they are arranged here, their look is in their own pane.
    const drawn = { enabled: indexes.length > 0 };
    const change = (id: string) => item(`shape.change.${id}`, shapeLabel(t, id), null, 'small');
    const wordArt = art?.items[0];
    const arts = wordArt?.menu ?? [];
    tabs.push({
      id: 'shapeFormat',
      context: 'shape',
      label: t('shapeFormat.tab'),
      groups: [
        b.group('insertShapes', [
          shapesStrip(tools),
          drop(
            'shape.change',
            t('sheetEditor.shapeTools.change'),
            'insert.shapes',
            (close) => <ShapeTiles t={t} groups={SHAPE_GROUPS} item={change} close={close} />,
            { menu: PRESET_SHAPES.map(change) },
          ),
          b.named('insert.shape.textBox', {
            label: shapeLabel(t, 'textBox'),
            icon: <Icon name="insert.textBox" size={16} />,
            iconName: 'insert.textBox',
          }),
        ]),
        {
          id: 'shapeStyles',
          label: look?.label ?? '',
          smallColumns: true,
          launcher,
          items: [
            ...(look?.items ?? []),
            drop(
              'shape.fill',
              t('slideRibbon.shapeFill'),
              'slide.fill',
              (close) =>
                colors(t('slideEditor.noFill'), (color) => {
                  close();
                  run({ cmd: 'setShapeFill', fill: solid(color) });
                }),
              drawn,
            ),
            drop(
              'shape.outline',
              t('slideRibbon.shapeOutline'),
              'slide.outline',
              (close) => outline(close, (line) => run({ cmd: 'setShapeLine', line })),
              drawn,
            ),
            drop(
              'shape.effects',
              t('slideRibbon.shapeEffects'),
              'slide.effects',
              (close) => <ShapeEffectsMenu label={effectLabel} exec={execId} close={close} />,
              drawn,
            ),
          ],
        },
        {
          id: 'wordArtStyles',
          label: art?.label ?? '',
          smallColumns: true,
          // Its names go before those of Arrange, as in the desktop spreadsheet.
          compactFirst: true,
          items: [
            ...(wordArt
              ? [
                  {
                    ...wordArt,
                    menuOnly: false,
                    render: (
                      <WordArtStrip
                        label={art.label}
                        items={arts.slice(0, WORD_ART)}
                        clear={arts[WORD_ART]}
                        load={loadStyles}
                        disabled={!text}
                      />
                    ),
                  },
                ]
              : []),
            drop(
              'shape.textFill',
              t('slideFormat.textFill'),
              'format.fontColor',
              (close) =>
                colors(t('slideEditor.noFill'), (color) => {
                  close();
                  run({ cmd: 'setTextPaint', fill: solid(color) });
                }),
              { enabled: text },
            ),
            drop(
              'shape.textOutline',
              t('slideFormat.textLine'),
              'slide.outline',
              (close) => outline(close, (line) => run({ cmd: 'setTextPaint', line })),
              { enabled: text },
            ),
            drop(
              'shape.textEffects',
              effectLabel('textEffects'),
              'slide.wordArt',
              (close) => (
                <TextEffectsMenu
                  label={effectLabel}
                  exec={execId}
                  close={close}
                  loadPreviews={loadWarps}
                />
              ),
              { enabled: text },
            ),
          ],
        },
        accessibility,
        arrange,
        size([]),
      ],
    });
  }
  if (pictures > 0) {
    const { info, panels } = picture;
    const style = (cmd: PictureCommand) => run(cmd);
    const small = (id: string, label: string, icon: string, extra?: Partial<RibbonItem>) => ({
      ...item(id, t(label), <Icon name={icon} size={16} />, 'small'),
      iconName: icon,
      ...extra,
    });
    const remove: RibbonItem = {
      ...item(
        'picture.removeBackground',
        t('pictureTools.removeBackground'),
        <Icon name="doc.removeBackground" size={32} />,
        'large',
      ),
      iconName: 'doc.removeBackground',
    };
    const large = { size: 'large' as const };
    tabs.push({
      id: 'pictureFormat',
      context: 'picture',
      label: t('docRibbon.pictureFormat'),
      groups: [
        {
          id: 'pictureAdjust',
          label: t('pictureTools.groupAdjust'),
          smallColumns: true,
          items: [
            { ...remove, enabled: remove.enabled !== false && info?.removable !== false },
            drop(
              'picture.corrections',
              t('docRibbon.corrections'),
              'doc.corrections',
              (close) => panels.gallery('corrections', close),
              large,
            ),
            drop('picture.color', t('docRibbon.color'), 'doc.pictureColor', (close) =>
              panels.gallery('color', close),
            ),
            drop('picture.artistic', t('docRibbon.artistic'), 'doc.artistic', (close) => (
              <ArtisticPanel
                load={async () =>
                  (await query({ cmd: 'pictureArtisticPreviews', size: 96 }))?.picture?.previews ??
                  null
                }
                send={style}
                close={close}
              />
            )),
            drop('picture.transparency', t('docRibbon.transparency'), 'doc.transparency', (close) =>
              panels.gallery('transparency', close),
            ),
            small('picture.compress', 'docRibbon.compress', 'doc.compress'),
            small('picture.change', 'docRibbon.changePicture', 'doc.changePicture'),
            small('picture.reset', 'docRibbon.resetPicture', 'doc.resetPicture', {
              menu: [
                small('picture.reset', 'docRibbon.resetPicture', 'doc.resetPicture'),
                small('picture.resetSize', 'docRibbon.resetSize', 'doc.resetPicture'),
              ],
            }),
          ],
        },
        {
          id: 'pictureStyles',
          label: t('docRibbon.groups.pictureStyles'),
          smallColumns: true,
          // Its looks go before the names of Arrange.
          compactFirst: true,
          launcher,
          items: [
            {
              id: 'picture.quickStyles',
              label: t('pictureStyles.quick'),
              size: 'large',
              onSelect: () => undefined,
              render: <QuickStylesStrip send={style} count={7} />,
            },
            drop('picture.border', t('pictureStyles.border'), 'doc.pictureBorder', (close) =>
              outline(close, (line) => run({ cmd: 'setShapeLine', line })),
            ),
            drop('picture.effects', t('pictureStyles.effects'), 'doc.pictureEffects', (close) => (
              <PictureEffectsPanel send={style} close={close} />
            )),
            drop('picture.layout', t('docR7.cmd.pictureLayout'), 'insert.smartart', (close) => (
              <PictureLayouts
                host={host}
                t={t}
                onPick={(layout) => {
                  close();
                  // The pictures of the selection, in their order.
                  const list = objects.filter((x) => x.object === 'picture').map((x) => x.index);
                  const text = t('sheetInsert.smartText');
                  const cmd = 'picturesToSmartArt';
                  void exec<{ index: number }>({ cmd, sheet, indexes: list, layout, text }).then(
                    (r) => r && o.onSmartArt(r.index),
                  );
                }}
              />
            )),
          ],
        },
        accessibility,
        arrange,
        size([
          drop('picture.crop', t('pictureTools.crop'), 'doc.crop', panels.crop, {
            ...large,
            menu: [
              small('picture.customCrop', 'pictureTools.customCrop', 'doc.crop'),
              small('picture.fill', 'pictureTools.fill', 'doc.crop'),
              small('picture.fit', 'pictureTools.fit', 'doc.crop'),
            ],
          }),
        ]),
      ],
    });
  }
  return {
    tabs: tabs.length ? tabs : NO_TABS,
    dialogs: picture.dialogs,
    pane,
    palette: loadPalette,
  };
}
