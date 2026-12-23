/**
 * Shape Format and Picture Format: the contextual tabs of the pictures and shapes over the
 * cells, grouped like the desktop spreadsheet (black-box measurement of a 1520 px wide window
 * at 125 %). The galleries, menus and the pane are those of the slides and the documents; the
 * engine runs the slide's commands on the objects of the sheet (`formatShapes`).
 */
import {
  ArtisticPanel,
  DOC_SHAPES,
  PictureBorderPanel,
  PictureEffectsPanel,
  PictureQuickStylesPanel,
  PictureSize,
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
} from '@blueoffice/platform';
import {
  FormatShapePane,
  QUICK_COLUMNS,
  QUICK_ROWS,
  ShapeColorMenu,
  WORD_ART,
  shapeStyleGroups,
  warpPreviewLoader,
  type GalleryLoader,
  type PaletteLoader,
} from '@blueoffice/slide-editor/shapes';
import {
  Icon,
  PictureActionsHub,
  ShapeEffectsMenu,
  TextEffectsMenu,
  WARP_PRESETS,
  allEffectIds,
  effectOpOf,
  toBase64,
  usePictureTools,
  type EffectLabel,
  type RibbonGroup,
  type RibbonItem,
  type RibbonTab,
} from '@blueoffice/ui';
import { useCallback, useMemo, useRef, type ReactNode } from 'react';
import styles from './SheetEditor.module.css';
import { arrangeItems, ribbonButtons, type RibbonTools } from './ribbonTabs';

type T = RibbonTools['t'];
type Result = SlideEditResult | null;
/** A command for `formatShapes`. */
export type ShapeFormatCommand =
  SlideCommand | PictureCommand | { cmd: 'changeShape'; preset: string };

/** Shapes to insert: lines and the text box, then the preset geometries of the documents. */
export const SHEET_SHAPES: readonly { id: string; path: string }[] = [
  { id: 'textBox', path: 'M3 5h18v14H3zM8 9h8M12 9v7' },
  { id: 'line', path: 'M4 4l16 16' },
  { id: 'lineArrow', path: 'M4 4l16 16M20 13v7h-7' },
  { id: 'elbow', path: 'M4 5h8v14h8' },
  ...DOC_SHAPES.map((s) => ({ id: s.preset, path: s.path })),
];
const isGeometry = (id: string) => !['textBox', 'line', 'lineArrow', 'elbow'].includes(id);

/** Name of a shape of [`SHEET_SHAPES`]. */
export const shapeLabel = (t: T, id: string) =>
  isGeometry(id) ? t(`shapes.${id}`) : t(`sheetEditor.shapeTools.${id}`);

/** What the commands need of the editor's state. */
export interface ShapeFormatState {
  hasWorkbook: boolean;
  /** The selected objects, by kind. */
  shapeKinds: { pictures: number; shapes: number; text: number };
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
  for (const id of allEffectIds(WARP_PRESETS)) {
    const op = effectOpOf(id);
    if (op) add(id, shapes, { cmd: 'shapeEffects', op });
  }
  for (const { id } of SHEET_SHAPES) {
    reg.register({
      id: `insert.shape.${id}`,
      isEnabled: (s) => s.hasWorkbook,
      run: () => o.arm(id),
    });
    if (isGeometry(id)) add(`shape.change.${id}`, some, { cmd: 'changeShape', preset: id });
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

function ShapeTiles({
  t,
  ids,
  item,
  close,
}: {
  t: T;
  ids: readonly { id: string; path: string }[];
  item: (id: string) => RibbonItem;
  close: () => void;
}) {
  return (
    <div className={styles.shapeTiles} role="menu" aria-label={t('commands.insert.shapes')}>
      {ids.map((s) => {
        const i = item(s.id);
        return (
          <button
            key={s.id}
            type="button"
            role="menuitem"
            data-command={i.id}
            title={i.label}
            aria-label={i.label}
            disabled={i.enabled === false}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              close();
              i.onSelect();
            }}
          >
            <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
              <path d={s.path} fill="none" stroke="currentColor" strokeWidth="1.5" />
            </svg>
          </button>
        );
      })}
    </div>
  );
}

/** Insert › Shapes ▾ (also the first group of Shape Format). */
export function shapesDrop({ t, item }: RibbonTools, size: 'large' | 'small'): RibbonItem {
  const one = (id: string) => item(`insert.shape.${id}`, shapeLabel(t, id), null, 'small');
  const items = SHEET_SHAPES.map((s) => one(s.id));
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
    menuContent: (close) => <ShapeTiles t={t} ids={SHEET_SHAPES} item={one} close={close} />,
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
}

const NO_TABS: RibbonTab[] = [];

export interface ShapeFormat {
  tabs: RibbonTab[];
  dialogs: ReactNode;
  /** Content of the Format Shape pane. */
  pane: ReactNode;
}

/** The two tabs, their dialogs and the Format Shape pane for the selected objects. */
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
        enabled: !!box,
        render: (
          // Enter takes the size and goes back to the sheet.
          <div onKeyDown={(e) => e.key === 'Enter' && o.focusGrid()}>
            <PictureSize
              size={box ? { width: box.w, height: box.h } : null}
              language={language}
              free={!one?.lockAspect}
              onResize={(width, height) => {
                if (!one || !box) return;
                // Enter and leaving the field both tell the size: the second one is no change.
                const told = [one.index, box.w, box.h, width, height].join();
                if (sized.current === told) return;
                sized.current = told;
                const by: [number, number] = [0, 0];
                const change: [number, number] = [width - box.w, height - box.h];
                void exec({ cmd: 'moveShape', sheet, index: one.index, by, size: change });
              }}
            />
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
    const change = (id: string) => item(`shape.change.${id}`, shapeLabel(t, id), null, 'small');
    const geometries = SHEET_SHAPES.filter((s) => isGeometry(s.id));
    tabs.push({
      id: 'shapeFormat',
      context: 'shape',
      label: t('shapeFormat.tab'),
      groups: [
        b.group('insertShapes', [
          shapesDrop(tools, 'large'),
          drop(
            'shape.change',
            t('sheetEditor.shapeTools.change'),
            'insert.shapes',
            (close) => <ShapeTiles t={t} ids={geometries} item={change} close={close} />,
            { menu: geometries.map((s) => change(s.id)) },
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
            drop('shape.fill', t('slideRibbon.shapeFill'), 'slide.fill', (close) =>
              colors(t('slideEditor.noFill'), (color) => {
                close();
                run({ cmd: 'setShapeFill', fill: solid(color) });
              }),
            ),
            drop('shape.outline', t('slideRibbon.shapeOutline'), 'slide.outline', (close) =>
              outline(close, (line) => run({ cmd: 'setShapeLine', line })),
            ),
            drop('shape.effects', t('slideRibbon.shapeEffects'), 'slide.effects', (close) => (
              <ShapeEffectsMenu label={effectLabel} exec={execId} close={close} />
            )),
          ],
        },
        {
          id: 'wordArtStyles',
          label: art?.label ?? '',
          smallColumns: true,
          items: [
            ...(art?.items ?? []),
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
          launcher,
          items: [
            drop(
              'picture.quickStyles',
              t('pictureStyles.quick'),
              'doc.quickStyles',
              (close) => <PictureQuickStylesPanel send={style} close={close} />,
              large,
            ),
            drop('picture.border', t('pictureStyles.border'), 'doc.pictureBorder', (close) =>
              outline(close, (line) => run({ cmd: 'setShapeLine', line })),
            ),
            drop('picture.effects', t('pictureStyles.effects'), 'doc.pictureEffects', (close) => (
              <PictureEffectsPanel send={style} close={close} />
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
  return { tabs: tabs.length ? tabs : NO_TABS, dialogs: picture.dialogs, pane };
}
