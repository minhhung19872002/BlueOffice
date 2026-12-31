import type {
  BlockGalleryGroup,
  EditCommand,
  EditResult,
  SectionState,
} from '@blueoffice/platform';
import {
  Icon,
  type PicturePanels,
  type PictureToolsInfo,
  type RibbonGroup,
  type RibbonItem,
  type RibbonTab,
} from '@blueoffice/ui';
import { Check } from 'lucide-react';
import type { ReactNode } from 'react';
import { BreaksPanel } from './BreaksMenu';
import { canSaveBlock, MenuActions, SavedBlocks } from './BuildingBlocks';
import { CitationStylePicker } from './CitationDialogs';
import { BibliographyPanel, CitationPanel } from './CitationMenus';
import { MARGINS, marginsOf, PAPER, paperOf } from './DocDialogs';
import { ColorPalette } from './DocColorPalette';
import { COLUMN_PRESETS, columnsPreset } from './LayoutDialogs';
import { LayoutParagraph } from './LayoutParagraph';
import { MarkupModeSelect, reviewersOf, ShowMarkupPanel, type MarkupEntry } from './MarkupMenus';
import { NOTE_STEPS, type NoteStep } from './NextNoteMenu';
import {
  DocumentStyleSetGallery,
  StyleSetPanel,
  ThemePanel,
  ThemePartPanel,
  WatermarkPanel,
} from './PageBackgroundDialogs';
import { TocGallery } from './TocDialogs';
import { ArtisticPanel, PictureSize, PositionPanel } from './PictureFormat';
import { PictureBorderPanel, PictureEffectsPanel, QuickStylesStrip } from './PictureStyles';
import { GalleryPreview, type ShowPreview } from './shapeFormat/livePreview';
import { ColumnsPicture, MarginsPicture, PaperPicture } from './LayoutPictures';
import { loadLastMargins } from './pageDefaults';
import { lengthText, paperMeasures } from './print/PrintTile';
import { setupOf } from './Ruler';
import type { BorderMenuCommand } from './ParagraphBorders';
import styles from './Editor.module.css';
import type { EditorState } from './store';

/**
 * The Design, Layout, References, Review and View tabs of BlueDoc. The groups, their order,
 * what is large or small and what is inside a menu follow black-box measurements of the desktop
 * word processor (1600 px wide at 125 %). Commands it has no button for sit in the menu of the
 * button they belong to, or in a last group of their own.
 */

type T = (key: string, o?: Record<string, unknown>) => string;
type Run = (cmd: EditCommand) => Promise<EditResult | null>;

export interface DocRibbonContext {
  t: T;
  /** A registry command as a ribbon item (`labelKey` is translated). */
  item: (id: string, labelKey: string, icon: ReactNode, size?: 'large' | 'small') => RibbonItem;
  /** A checkable registry command of the markup menus. */
  markupEntry: (id: string, labelKey: string) => MarkupEntry;
  state: EditorState;
  /** Engine command that keeps the focus where it is. */
  run: Run;
  /** Engine command, then the focus goes back to the document. */
  runFocus: Run;
  /** Reads without an undo step. */
  query: Run;
  /** Citation command that reports its refusal, then the focus goes back to the document. */
  runCite: Run;
  /** Theme commands (the picked theme is remembered for Set as Default). */
  runDesign: Run;
  exec: (id: string) => void;
  /** Two or more objects that can become a group are picked in the Selection pane. */
  canGroup: boolean;
  onStyleSet: (id: string) => void;
  onNoteStep: (step: NoteStep) => void;
  /** The accessibility checker that runs while one works (its state is in the status bar). */
  liveCheck: { on: boolean; toggle: () => void };
  windows: {
    title: string;
    peers: { id: string; title: string }[];
    switchTo: (id: string) => void;
  };
  density: string;
}

const none = () => undefined;
const same = (i: RibbonItem) => i;

/** View › Window › Switch Windows: the open documents, this window checked. */
function WindowList({
  label,
  windows,
  close,
}: {
  label: string;
  windows: RibbonItem[];
  close: () => void;
}) {
  return (
    <div className={styles.menu} role="menu" aria-label={label}>
      {windows.map((w) => (
        <button
          key={w.id}
          type="button"
          role="menuitemradio"
          aria-checked={!!w.checked}
          data-command={w.id}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            w.onSelect();
          }}
        >
          {w.checked ? (
            <Check size={14} aria-hidden="true" />
          ) : (
            <span style={{ width: 14 }} aria-hidden="true" />
          )}
          <span>{w.label}</span>
        </button>
      ))}
    </div>
  );
}

/** The commands under the lines of Borders ▾, on Home and on Table Design. */
export function borderCommands(item: DocRibbonContext['item']): BorderMenuCommand[][] {
  const command = (id: string, key: string, icon?: string, border = id): BorderMenuCommand => {
    const i = item(id, key, null);
    return {
      id: border,
      label: i.label,
      icon,
      enabled: i.enabled,
      checked: i.checked,
      run: i.onSelect,
    };
  };
  return [
    [
      command(
        'format.horizontalLine',
        'paragraphBorders.horizontalLine',
        undefined,
        'horizontalLine',
      ),
    ],
    [
      command('table.draw', 'commands.table.draw'),
      command('table.gridlines', 'docRibbon.table.viewGridlines', 'doc.tableGrid'),
      command('format.bordersDialog', 'paragraphBorders.dialog', 'doc.pageBorders', 'dialog'),
    ],
  ];
}

/** Builders of the ribbon items; `icon` is a name of the icon set. */
export function kit({ item, state, t }: DocRibbonContext) {
  const noDoc = !state.doc;
  return {
    /** A large button. */
    big: (id: string, key: string, icon: string): RibbonItem => ({
      ...item(id, key, null),
      iconName: icon,
    }),
    /** A small button showing its name. */
    named: (id: string, key: string, icon: string): RibbonItem => ({
      ...item(id, key, null, 'small'),
      iconName: icon,
      labelled: true,
    }),
    /** A small button showing only its icon, the name in the tooltip. */
    tiny: (id: string, key: string, icon: string): RibbonItem => ({
      ...item(id, key, <Icon name={icon} size={20} />, 'small'),
      iconName: icon,
    }),
    /** A command in a menu. */
    entry: (id: string, key: string, icon?: string): RibbonItem => ({
      ...item(id, key, null),
      tooltip: undefined,
      iconName: icon ?? '',
    }),
    /** The first entry of a new group of a menu: a line above it. */
    apart: (i: RibbonItem): RibbonItem => ({ ...i, menuSeparator: true }),
    /** A menu entry that is not a registry command. */
    choice: (
      id: string,
      label: string,
      onSelect: () => void,
      extra: Partial<RibbonItem> = {},
    ): RibbonItem => ({ id, label, onSelect, enabled: !noDoc, iconName: '', ...extra }),
    /** The command with a menu under (beside, when small) its arrow. */
    split: (main: RibbonItem, menu: RibbonItem[]): RibbonItem => ({
      ...main,
      tooltip: undefined,
      menu,
      compactMenu: true,
    }),
    /** A button that only opens a menu. */
    drop: (
      id: string,
      key: string,
      icon: string,
      menu: RibbonItem[],
      extra: Partial<RibbonItem> = {},
    ): RibbonItem => ({
      id,
      label: t(key),
      iconName: icon,
      menu,
      menuOnly: true,
      compactMenu: true,
      size: 'large',
      enabled: !noDoc,
      onSelect: none,
      ...extra,
    }),
    /** A small button showing its name that only opens a menu. */
    small: { size: 'small', labelled: true } as const,
    /** A check box command. */
    check: (id: string, key: string): RibbonItem => ({
      ...item(id, key, null, 'small'),
      labelled: true,
      checkbox: true,
    }),
    /** A control of its own, one small row high. */
    control: (id: string, label: string, render: ReactNode): RibbonItem => ({
      id,
      label,
      onSelect: none,
      size: 'small',
      render,
    }),
  };
}

/** One's own blocks of a gallery in a menu of these tabs. */
const savedIn = (c: DocRibbonContext) => (group: BlockGalleryGroup, close: () => void) => (
  <SavedBlocks group={group} query={c.query} run={c.runFocus} close={close} />
);

/** The Design tab: themes, style sets, colours, fonts; page background. */
export function designTab(c: DocRibbonContext): RibbonTab {
  const { t, state, exec } = c;
  const { big, named, entry, drop, small } = kit(c);
  const noDoc = !state.doc;
  const themeFiles = [
    entry('design.themeFile', 'docRibbon.browseThemes'),
    entry('design.saveThemeFile', 'docRibbon.saveTheme'),
  ];
  const part = (kind: 'colors' | 'fonts' | 'effects', icon: string, extra = {}) =>
    drop(`design.${kind}`, `commands.design.${kind}`, icon, [], {
      menuContent: (close) => (
        <ThemePartPanel
          part={kind}
          run={kind === 'effects' ? c.run : c.runDesign}
          close={close}
          onCustom={() => exec(kind === 'colors' ? 'design.customColors' : 'design.customFonts')}
        />
      ),
      ...extra,
    });
  const runStyleSet: Run = (cmd) => {
    if (cmd.cmd === 'applyDocumentStyleSet') c.onStyleSet(cmd.id);
    return c.run(cmd);
  };
  return {
    id: 'design',
    label: t('ribbon.tabs.design'),
    groups: [
      {
        id: 'documentFormatting',
        keepLarge: true,
        label: t('docRibbon.groups.documentFormatting'),
        items: [
          drop('design.themes', 'commands.design.themes', 'doc.themes', themeFiles, {
            menuContent: (close) => (
              <ThemePanel
                run={c.runDesign}
                close={close}
                actions={
                  <div className={styles.menu} role="menu" aria-label={t('docRibbon.themeFiles')}>
                    {themeFiles.map((i) => (
                      <button
                        key={i.id}
                        type="button"
                        role="menuitem"
                        data-command={i.id}
                        disabled={i.enabled === false}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          close();
                          i.onSelect();
                        }}
                      >
                        {i.label}
                      </button>
                    ))}
                  </div>
                }
              />
            ),
          }),
          {
            id: 'design.documentStyleSets',
            label: t('commands.design.documentStyleSets'),
            size: 'large',
            onSelect: none,
            render: (
              <DocumentStyleSetGallery
                run={runStyleSet}
                disabled={noDoc}
                onSave={() => exec('design.saveStyleSet')}
              />
            ),
            simplifiedRender: (
              <DocumentStyleSetGallery
                run={runStyleSet}
                disabled={noDoc}
                compact
                onSave={() => exec('design.saveStyleSet')}
              />
            ),
          },
          part('colors', 'slide.themeColors'),
          part('fonts', 'slide.themeFonts'),
          drop('design.styleSets', 'docRibbon.paragraphSpacing', 'format.spacing', [], {
            ...small,
            menuContent: (close) => (
              <StyleSetPanel
                run={c.run}
                close={close}
                onCustom={() => exec('design.customSpacing')}
              />
            ),
          }),
          part('effects', 'doc.effects', small),
          named('design.setDefault', 'docRibbon.setDefault', 'doc.setDefault'),
        ],
      },
      {
        id: 'pageBackground',
        keepLarge: true,
        label: t('docRibbon.groups.pageBackground'),
        items: [
          drop('design.watermark', 'commands.design.watermark', 'doc.watermark', [], {
            menuContent: (close) => (
              <WatermarkPanel
                run={c.run}
                close={close}
                onCustom={() => exec('design.customWatermark')}
                saved={savedIn(c)('watermark', close)}
                actions={
                  <MenuActions
                    close={close}
                    actions={[
                      {
                        id: 'design.saveWatermark',
                        label: t('commands.design.saveWatermark'),
                        disabled: !canSaveBlock(state),
                        onSelect: () => exec('design.saveWatermark'),
                      },
                    ]}
                  />
                }
              />
            ),
          }),
          drop('design.pageColor', 'docRibbon.pageColor', 'doc.pageColor', [], {
            menuContent: (close) => (
              <>
                <ColorPalette
                  kind="shading"
                  value={undefined}
                  testId="page-color"
                  onPick={(hex) => {
                    close();
                    void c.runFocus({ cmd: 'setPageColor', color: hex });
                  }}
                />
                <MenuActions
                  close={close}
                  actions={[
                    {
                      id: 'design.fillEffects',
                      label: t('commands.design.fillEffects'),
                      onSelect: () => exec('design.fillEffects'),
                    },
                  ]}
                />
              </>
            ),
          }),
          big('design.pageBorders', 'docRibbon.pageBorders', 'doc.pageBorders'),
        ],
      },
    ],
  };
}

/** A name without the measures in it: those have lines of their own. */
export const plainName = (name: string) => name.replace(/\s*\([^()]*(in|cm|mm)\b[^()]*\)$/, '');

/** The preset of Columns that a section has now, if any. */
export function columnsOf(
  s: Pick<SectionState, 'columns' | 'columnWidths'>,
): (typeof COLUMN_PRESETS)[number] | null {
  const [a, b] = s.columnWidths ?? [0, 0];
  if (Math.abs(a - b) < 30)
    return (['one', 'two', 'three'] as const)[s.columns - 1] ?? null;
  return s.columns !== 2 ? null : a < b ? 'left' : 'right';
}

/** Layout › Page Setup: margins, orientation, size and columns from a menu, breaks… */
function pageSetupGroup(c: DocRibbonContext): RibbonGroup {
  const { t, state, exec, runFocus } = c;
  const { apart, entry, choice, drop, small } = kit(c);
  const section = state.edit?.format.section;
  const setup = setupOf(state.edit?.format);
  const enabled = { enabled: !!state.doc && !!section };
  const landscape = !!setup && setup.width > setup.height;
  const apply = (patch: Partial<NonNullable<typeof setup>>) => {
    if (setup) {
      void runFocus({ cmd: 'setPageSetup', setup: { ...setup, ...patch }, scope: 'section' });
    }
  };
  const inPoints = (tw: number) => lengthText(tw / 20, state.language);
  /** The measures of the margins in two lines: inside and outside when pages face each other. */
  const measures = (top: number, bottom: number, left: number, right: number, facing: boolean) =>
    t(facing ? 'docRibbon.marginsFacing' : 'docRibbon.marginsHint', {
      top: inPoints(top),
      bottom: inPoints(bottom),
      left: inPoints(left),
      right: inPoints(right),
    });
  const margins = Object.entries(MARGINS).map(([k, [top, bottom, left, right]]) =>
    choice(
      `layout.margins.${k}`,
      plainName(t(`pageSetup.presets.${k}`)),
      () =>
        apply({
          marginTop: top,
          marginBottom: bottom,
          marginLeft: left,
          marginRight: right,
          mirrorMargins: k === 'mirrored',
        }),
      {
        checked: !!setup && marginsOf(setup) === k,
        description: measures(top, bottom, left, right, k === 'mirrored'),
        picture: <MarginsPicture margins={MARGINS[k]!} facing={k === 'mirrored'} />,
      },
    ),
  );
  // The margins last typed in Page Setup come first.
  const last = loadLastMargins();
  const lastMargins = last
    ? [
        choice('layout.margins.last', t('docRibbon.lastMargins'), () => apply(last), {
          description: measures(
            last.marginTop,
            last.marginBottom,
            last.marginLeft,
            last.marginRight,
            !!last.mirrorMargins,
          ),
          picture: (
            <MarginsPicture
              margins={[last.marginTop, last.marginBottom, last.marginLeft, last.marginRight]}
              facing={last.mirrorMargins}
              star
            />
          ),
        }),
      ]
    : [];
  const papers = Object.entries(PAPER).map(([k, [w, h]]) =>
    choice(
      `layout.size.${k}`,
      plainName(t(`pageSetup.papers.${k}`)),
      () => apply(landscape ? { width: h, height: w } : { width: w, height: h }),
      {
        checked: !!setup && paperOf(setup.width, setup.height) === k,
        description: paperMeasures(w / 20, h / 20, state.language),
        picture: <PaperPicture width={w} height={h} />,
      },
    ),
  );
  const orientation = (['portrait', 'landscape'] as const).map((k) =>
    choice(
      `layout.${k}`,
      t(`pageSetup.${k}`),
      // The command swaps the page's sides and turns its margins with it.
      () => {
        if (landscape !== (k === 'landscape')) exec('layout.orientation');
      },
      { checked: !!setup && landscape === (k === 'landscape') },
    ),
  );
  const columnsNow = section && columnsOf(section);
  const columns = COLUMN_PRESETS.map((p) =>
    choice(
      `layout.columns.${p}`,
      t(`docRibbon.columns.${p}`),
      () => {
        if (!setup) return;
        const spec = columnsPreset(p, setup.width - setup.marginLeft - setup.marginRight);
        const equal = p === 'one' || p === 'two' || p === 'three';
        void runFocus({
          cmd: 'setColumns',
          columns: equal ? { ...spec, widths: [] } : spec,
          scope: 'section',
        });
      },
      {
        checked: columnsNow === p,
        picture: <ColumnsPicture columns={columnsPreset(p, 9360).widths} />,
      },
    ),
  );
  const lineNumbers = (['none', 'continuous', 'newPage', 'newSection'] as const).map((k) =>
    choice(
      `layout.lineNumbers.${k}`,
      t(`docRibbon.lineNumbers.${k}`),
      () => {
        void runFocus({
          cmd: 'setLineNumbering',
          numbering: k === 'none' ? null : { countBy: 1, start: 0, distance: null, restart: k },
          scope: 'section',
        });
      },
      { checked: !!section && (section.lineNumbers ?? 'none') === k },
    ),
  );
  // Line Numbers › Suppress for Current Paragraph (§17.3.1.35): the same choice again undoes it.
  const suppress = choice(
    'layout.lineNumbers.suppress',
    t('docRibbon.lineNumbers.suppress'),
    () =>
      void (async () => {
        const now = (await c.run({ cmd: 'pageLayout' }))?.pageLayout?.suppressLineNumbers;
        await runFocus({
          cmd: 'formatParagraph',
          format: { kind: 'suppressLineNumbers', on: !now },
        });
      })(),
  );
  const hyphenation = ([false, true] as const).map((auto) =>
    choice(
      `layout.hyphenation.${auto ? 'auto' : 'none'}`,
      t(`docRibbon.hyphenation.${auto ? 'auto' : 'none'}`),
      () =>
        void (async () => {
          // Only on / off changes; the zone and the limits stay as they are.
          const now = (await c.run({ cmd: 'pageLayout' }))?.pageLayout?.hyphenation;
          if (now) await runFocus({ cmd: 'setHyphenation', hyphenation: { ...now, auto } });
        })(),
      { checked: !!section && !!section.autoHyphenation === auto },
    ),
  );
  return {
    id: 'pageSetup',
    compactNamed: true,
    compactFirst: true,
    label: t('docRibbon.groups.pageSetup'),
    launcher: {
      id: 'layout.pageSetup',
      label: t('commands.layout.pageSetup'),
      onSelect: () => exec('layout.pageSetup'),
    },
    items: [
      drop(
        'layout.marginsMenu',
        'commands.layout.margins',
        'doc.margins',
        [...lastMargins, ...margins, apart(entry('layout.margins', 'docRibbon.customMargins'))],
        { ...enabled, compactAs: 'large' },
      ),
      drop(
        'layout.orientationMenu',
        'commands.layout.orientation',
        'doc.orientation',
        [...orientation, apart(entry('layout.textDirection', 'docRibbon.textDirection'))],
        enabled,
      ),
      drop(
        'layout.sizeMenu',
        'commands.layout.size',
        'doc.pageSize',
        [...papers, apart(entry('layout.size', 'docRibbon.moreSizes'))],
        enabled,
      ),
      drop(
        'layout.columnsMenu',
        'commands.layout.columns',
        'doc.columns',
        [...columns, apart(entry('layout.columns', 'docRibbon.moreColumns'))],
        enabled,
      ),
      drop('layout.breaks', 'commands.layout.breaks', 'doc.breaks', [], {
        ...small,
        compactAs: 'narrowIcon',
        menuContent: (close) => <BreaksPanel close={close} run={(cmd) => void runFocus(cmd)} />,
      }),
      drop(
        'layout.lineNumbersMenu',
        'docRibbon.lineNumbersLabel',
        'doc.lineNumbers',
        [
          ...lineNumbers,
          suppress,
          apart(entry('layout.lineNumbers', 'docRibbon.lineNumbers.options')),
        ],
        { ...small, ...enabled, compactAs: 'narrowIcon' },
      ),
      drop(
        'layout.hyphenationMenu',
        'commands.layout.hyphenation',
        'doc.hyphenation',
        [
          ...hyphenation,
          entry('layout.manualHyphen', 'docRibbon.hyphenation.manual'),
          apart(entry('layout.hyphenation', 'docRibbon.hyphenation.options')),
        ],
        { ...small, ...enabled, compactAs: 'narrowIcon' },
      ),
    ],
  };
}

/** The Layout tab; `arrange` is the group shared with Picture Format. */
export function layoutTab(c: DocRibbonContext, arrange: RibbonGroup): RibbonTab {
  const { t, state, exec, runFocus } = c;
  const { control } = kit(c);
  return {
    id: 'layout',
    label: t('ribbon.tabs.layout'),
    groups: [
      pageSetupGroup(c),
      {
        // Indent and spacing boxes of the selected paragraphs.
        id: 'layoutParagraph',
        label: t('ribbon.groups.paragraph'),
        launcher: {
          id: 'format.paragraphDialog',
          label: t('commands.format.paragraphDialog'),
          onSelect: () => exec('format.paragraphDialog'),
        },
        items: [
          control(
            'layout.paragraph',
            t('ribbon.groups.paragraph'),
            <LayoutParagraph
              format={state.edit?.format ?? null}
              language={state.language}
              disabled={!state.doc}
              run={(format) => void runFocus({ cmd: 'formatParagraph', format })}
            />,
          ),
        ],
      },
      arrange,
    ],
  };
}

/** Wrap choices of Arrange › Wrap Text. */
export const PICTURE_WRAPS = [
  'inline',
  'square',
  'tight',
  'through',
  'topAndBottom',
  'behind',
  'inFront',
] as const;
/** Alignments of Arrange › Align (relative to the margins). */
export const PICTURE_ALIGNS = ['left', 'center', 'right', 'top', 'middle', 'bottom'] as const;

/**
 * Arrange, on Layout (`large`: the layer buttons under their 32 px icons) and on Picture Format
 * (small ones).
 */
export function arrangeGroup(c: DocRibbonContext, id: string, large: boolean): RibbonGroup {
  const { t, state } = c;
  const { apart, big, choice, named, entry, split, drop, small } = kit(c);
  const drawing = state.doc ? state.edit?.format.drawing : null;
  const enabled = { enabled: !!drawing };
  const canGroup = c.canGroup || (!!state.doc && !!state.edit?.format.groupTools);
  const layer = large ? big : named;
  return {
    id,
    label: t('ribbon.groups.arrange'),
    smallColumns: !large,
    compactNamed: true,
    items: [
      // An object in line with the text can take a place too: it becomes a floating one.
      drop(
        'picture.positionMenu',
        'docRibbon.position',
        'doc.position',
        [entry('picture.position', 'docRibbon.morePositions')],
        {
          ...enabled,
          compactAs: 'large',
          menuContent: (close) => (
            <PositionPanel
              send={(cmd) => void c.runFocus(cmd)}
              close={close}
              onMore={drawing?.floating ? () => c.exec('picture.position') : undefined}
            />
          ),
        },
      ),
      drop(
        'picture.wrapMenu',
        'docRibbon.wrapText',
        'doc.wrap',
        [
          ...PICTURE_WRAPS.map((w) =>
            entry(
              `picture.wrap.${w}`,
              w === 'through' ? 'commands.picture.through' : `docChart.wrap.${w}`,
            ),
          ),
          apart(entry('picture.wrapPoints', 'drawingPoints.wrap')),
          entry('picture.wrapOptions', 'drawingLayout.more'),
        ],
        { ...enabled, compactAs: 'large' },
      ),
      split(layer('picture.order.forward', 'commands.arrange.forward', 'doc.forward'), [
        entry('picture.order.forward', 'commands.arrange.forward', 'doc.forward'),
        entry('picture.order.front', 'commands.arrange.front', 'doc.forward'),
      ]),
      split(layer('picture.order.backward', 'commands.arrange.backward', 'doc.backward'), [
        entry('picture.order.backward', 'commands.arrange.backward', 'doc.backward'),
        entry('picture.order.back', 'commands.arrange.back', 'doc.backward'),
      ]),
      layer('layout.selectionPane', 'docRibbon.selectionPane', 'doc.selectionPane'),
      drop(
        'picture.alignMenu',
        'commands.picture.align',
        'doc.align',
        [
          ...PICTURE_ALIGNS.map((a) =>
            (a === 'top' ? apart : same)(
              entry(
                `picture.align.${a}`,
                `docR3.align${a.charAt(0).toUpperCase()}${a.slice(1)}`,
                `arrange.align.${a}`,
              ),
            ),
          ),
          apart(
            entry(
              'picture.distribute.horizontal',
              'commands.arrange.distributeH',
              'arrange.distributeH',
            ),
          ),
          entry(
            'picture.distribute.vertical',
            'commands.arrange.distributeV',
            'arrange.distributeV',
          ),
          apart(entry('picture.alignTo.page', 'drawGrid.toPage')),
          entry('picture.alignTo.margin', 'drawGrid.toMargin'),
          entry('picture.alignTo.objects', 'drawGrid.toObjects'),
          apart(entry('view.alignmentGuides', 'drawGrid.useGuides')),
          entry('view.gridlines', 'docRibbon.table.viewGridlines', 'doc.tableGrid'),
          entry('view.gridSettings', 'drawGrid.settings'),
        ],
        // Open without an object too: the alignments are grey then, the grid is not.
        { ...small, compactAs: 'narrowIcon' },
      ),
      drop(
        'arrange.groupMenu',
        'commands.arrange.group',
        'doc.group',
        [
          entry('arrange.group', 'commands.arrange.group', 'arrange.group'),
          entry('arrange.ungroup', 'commands.arrange.ungroup', 'arrange.ungroup'),
        ],
        { ...small, compactAs: 'narrowIcon', enabled: canGroup },
      ),
      drop(
        'picture.rotateMenu',
        'commands.picture.rotate',
        'doc.rotate',
        [
          entry('picture.rotate.right', 'docR3.rotateRight'),
          entry('picture.rotate.left', 'docR3.rotateLeft'),
          entry('picture.flip.vertical', 'docR3.flipVertical'),
          entry('picture.flip.horizontal', 'docR3.flipHorizontal'),
          apart(
            choice('picture.moreRotation', t('docRibbon.moreRotation'), () =>
              c.exec('picture.sizeDialog'),
            ),
          ),
        ],
        { ...small, compactAs: 'narrowIcon', enabled: !!drawing && !state.edit?.format.groupTools },
      ),
    ],
  };
}

/** What the Picture Format tab takes from the shared picture tools. */
export interface DocPictureTools {
  info: PictureToolsInfo | null;
  panels: PicturePanels;
  /** Previews of the artistic effects. */
  artistic: () => Promise<string[] | null>;
  onResize: (width: number, height: number) => void;
  /** Live preview of the galleries. */
  preview: ShowPreview;
}

/** The Picture Format tab: Adjust, Picture Styles, Accessibility, Arrange and Size. */
export function pictureTabGroups(c: DocRibbonContext, tools: DocPictureTools): RibbonGroup[] {
  const { t, state } = c;
  const { big, named, tiny, entry, drop, split, control, small } = kit(c);
  const { info, panels } = tools;
  const enabled = { enabled: !!state.doc && !!state.edit?.format.pictureTools };
  const send = (cmd: EditCommand) => void c.runFocus(cmd);
  const live = (panel: ReactNode) => <GalleryPreview show={tools.preview}>{panel}</GalleryPreview>;
  const options = [entry('picture.adjust', 'pictureTools.adjust')];
  const remove = big(
    'picture.removeBackground',
    'pictureTools.removeBackground',
    'doc.removeBackground',
  );
  return [
    {
      id: 'pictureAdjust',
      keepLarge: true,
      label: t('pictureTools.groupAdjust'),
      smallColumns: true,
      items: [
        { ...remove, enabled: remove.enabled && info?.removable !== false },
        drop('picture.corrections', 'docRibbon.corrections', 'doc.corrections', options, {
          ...enabled,
          menuContent: (close) => panels.gallery('corrections', close),
        }),
        drop('picture.color', 'docRibbon.color', 'doc.pictureColor', [], {
          ...small,
          ...enabled,
          menuContent: (close) => panels.gallery('color', close),
        }),
        drop('picture.artistic', 'docRibbon.artistic', 'doc.artistic', [], {
          ...small,
          ...enabled,
          menuContent: (close) => <ArtisticPanel load={tools.artistic} send={send} close={close} />,
        }),
        drop('picture.transparency', 'docRibbon.transparency', 'doc.transparency', [], {
          ...small,
          ...enabled,
          menuContent: (close) => panels.gallery('transparency', close),
        }),
        // Icons only, as the reference: Arrange keeps its names instead.
        tiny('picture.compress', 'docRibbon.compress', 'doc.compress'),
        tiny('picture.change', 'docRibbon.changePicture', 'doc.changePicture'),
        split(tiny('picture.reset', 'docRibbon.resetPicture', 'doc.resetPicture'), [
          entry('picture.reset', 'docRibbon.resetPicture', 'doc.resetPicture'),
          entry('picture.resetSize', 'docRibbon.resetSize'),
        ]),
        ...(info?.svg ? [named('picture.toShapes', 'pictureTools.toShapes', 'insert.shapes')] : []),
      ],
    },
    {
      id: 'pictureStyles',
      keepLarge: true,
      label: t('docRibbon.groups.pictureStyles'),
      launcher: {
        id: 'picture.adjust',
        label: t('pictureTools.adjust'),
        onSelect: () => c.exec('picture.adjust'),
        ...enabled,
      },
      smallColumns: true,
      items: [
        {
          // The first looks on the ribbon itself, the arrow opening all of them.
          ...control(
            'picture.quickStyles',
            t('pictureStyles.quick'),
            live(<QuickStylesStrip send={send} count={3} disabled={!enabled.enabled} />),
          ),
          size: 'large',
        },
        drop('picture.border', 'pictureStyles.border', 'doc.pictureBorder', [], {
          ...small,
          ...enabled,
          menuContent: (close) => live(<PictureBorderPanel send={send} close={close} />),
        }),
        drop('picture.effects', 'pictureStyles.effects', 'doc.pictureEffects', [], {
          ...small,
          ...enabled,
          menuContent: (close) => live(<PictureEffectsPanel send={send} close={close} />),
        }),
      ],
    },
    {
      id: 'pictureAccessibility',
      keepLarge: true,
      label: t('docRibbon.groups.accessibility'),
      items: [big('picture.altText', 'docRibbon.altText', 'doc.altText')],
    },
    arrangeGroup(c, 'pictureArrange', false),
    {
      id: 'pictureSize',
      label: t('pictureTools.groupSize'),
      launcher: {
        id: 'picture.sizeDialog',
        label: t('docRibbon.size.title'),
        onSelect: () => c.exec('picture.sizeDialog'),
        ...enabled,
      },
      items: [
        drop(
          'picture.crop',
          'pictureTools.crop',
          'doc.crop',
          [
            entry('picture.customCrop', 'pictureTools.customCrop'),
            entry('picture.fill', 'pictureTools.fill'),
            entry('picture.fit', 'pictureTools.fit'),
          ],
          { ...enabled, menuContent: panels.crop },
        ),
        control(
          'picture.size',
          t('pictureTools.groupSize'),
          <PictureSize
            size={state.edit?.format.drawing ?? null}
            free={state.edit?.format.drawing?.lockAspect === false}
            language={state.language}
            onResize={tools.onResize}
          />,
        ),
      ],
    },
  ];
}

/** The References tab. */
export function referencesTab(c: DocRibbonContext): RibbonTab {
  const { t, state, exec, runFocus } = c;
  const { big, named, tiny, entry, choice, split, drop, control, small } = kit(c);
  const addText = [
    choice('references.addText.none', t('addText.none'), () => {
      void runFocus({
        cmd: 'formatParagraph',
        format: { kind: 'props', format: { outlineLevel: 10 } },
      });
    }),
    ...[1, 2, 3].map((level) =>
      choice(`references.addText.${level}`, t('addText.level', { level }), () => {
        void runFocus({ cmd: 'applyStyle', id: `Heading${level}` });
      }),
    ),
  ];
  // Fields of the main text only, as the registry commands.
  const canCite = !!state.doc && !state.edit?.story;
  const steps = NOTE_STEPS.map((step) =>
    choice(`references.note.${step}`, t(`docRibbon.noteSteps.${step}`), () => c.onNoteStep(step)),
  );
  return {
    id: 'references',
    label: t('ribbon.tabs.references'),
    groups: [
      {
        id: 'toc',
        keepLarge: true,
        label: t('docRibbon.groups.toc'),
        items: [
          drop('references.insertToc', 'docRibbon.toc', 'doc.toc', [], {
            menuContent: (close) => (
              <TocGallery
                run={c.runFocus}
                close={close}
                onCommand={(id) => exec(id)}
                saved={savedIn(c)('toc', close)}
                canSave={canSaveBlock(state)}
              />
            ),
          }),
          drop('references.addText', 'docRibbon.addText', 'doc.tocAdd', addText, small),
          named('references.updateToc', 'docRibbon.updateTable', 'doc.update'),
        ],
      },
      {
        id: 'footnotes',
        keepLarge: true,
        label: t('docRibbon.groups.footnotes'),
        launcher: {
          id: 'references.noteDialog',
          label: t('commands.references.noteDialog'),
          onSelect: () => exec('references.noteDialog'),
        },
        items: [
          big('insert.footnote', 'docRibbon.insertFootnote', 'doc.footnote'),
          named('insert.endnote', 'docRibbon.insertEndnote', 'doc.endnote'),
          split(
            {
              ...choice('references.nextFootnote', t('docRibbon.noteSteps.nextFootnote'), () =>
                c.onNoteStep('nextFootnote'),
              ),
              iconName: 'doc.nextNote',
              ...small,
            },
            steps,
          ),
          named('references.notes', 'docRibbon.showNotes', 'doc.notes'),
        ],
      },
      {
        id: 'citations',
        keepLarge: true,
        label: t('docRibbon.groups.citations'),
        items: [
          drop(
            'references.citationMenu',
            'docRibbon.insertCitation',
            'doc.citation',
            [
              entry('references.newSource', 'docRibbon.newSource'),
              entry('references.newPlaceholder', 'docRibbon.newPlaceholder'),
              entry('references.insertCitation', 'docRibbon.moreCitations'),
            ],
            {
              enabled: canCite,
              menuContent: (close) => (
                <CitationPanel
                  query={c.query}
                  run={c.runCite}
                  language={state.language}
                  exec={exec}
                  close={close}
                />
              ),
            },
          ),
          named('references.manageSources', 'docRibbon.manageSources', 'doc.sources'),
          control(
            'references.citationStyle',
            t('commands.references.citationStyle'),
            <CitationStylePicker
              run={c.run}
              disabled={!state.doc || !!state.edit?.story}
              refreshKey={`${state.doc?.name ?? ''}|${state.dialog ?? ''}`}
            />,
          ),
          drop(
            'references.bibliographyMenu',
            'docRibbon.bibliography',
            'doc.bibliography',
            [entry('references.insertBibliography', 'docRibbon.bibliographyMore')],
            {
              ...small,
              enabled: canCite,
              menuContent: (close) => (
                <BibliographyPanel
                  run={c.runCite}
                  language={state.language}
                  exec={exec}
                  close={close}
                  saved={savedIn(c)('bibliography', close)}
                  canSave={canSaveBlock(state)}
                />
              ),
            },
          ),
        ],
      },
      {
        id: 'captions',
        keepLarge: true,
        label: t('ribbon.groups.captions'),
        items: [
          big('references.insertCaption', 'docRibbon.insertCaption', 'doc.caption'),
          named('references.tableOfFigures', 'docRibbon.tableOfFigures', 'doc.figures'),
          named('references.updateFigures', 'docRibbon.updateTable', 'doc.update'),
          named(
            'references.crossReference',
            'commands.references.crossReference',
            'references.crossReference',
          ),
        ],
      },
      {
        id: 'refIndex',
        keepLarge: true,
        label: t('ribbon.groups.refIndex'),
        items: [
          big('references.markEntry', 'docRibbon.markEntry', 'doc.indexMark'),
          named('references.insertIndex', 'docRibbon.insertIndex', 'doc.index'),
          named('references.updateIndex', 'docRibbon.updateIndex', 'doc.update'),
        ],
      },
      {
        id: 'authorities',
        keepLarge: true,
        label: t('docRibbon.groups.authorities'),
        items: [
          big('references.markCitation', 'docRibbon.markCitation', 'doc.authorityMark'),
          tiny('references.insertToa', 'docRibbon.insertToa', 'doc.authorities'),
          tiny('references.updateToa', 'docRibbon.updateToa', 'doc.update'),
        ],
      },
      {
        // BlueDoc's own: the reference keeps fields to the keyboard and context menus.
        id: 'fields',
        keepLarge: true,
        label: t('ribbon.groups.fields'),
        items: [
          drop('references.fieldsMenu', 'ribbon.groups.fields', 'doc.fieldUpdate', [
            entry('references.updateFields', 'docRibbon.updateFields', 'doc.fieldUpdate'),
            entry('fields.toggleCodes', 'docRibbon.fieldCodes', 'doc.fieldCodes'),
            entry('fields.lock', 'docRibbon.lockFields', 'doc.lock'),
            entry('fields.unlock', 'docRibbon.unlockFields', 'doc.unlock'),
            entry('fields.unlink', 'docRibbon.unlinkFields', 'doc.unlink'),
          ]),
        ],
      },
    ],
  };
}

/** The Review tab. */
export function reviewTab(c: DocRibbonContext): RibbonTab {
  const { t, state } = c;
  const { apart, big, named, entry, choice, split, drop, control, small } = kit(c);
  const pane = named('review.reviewingPane', 'docRibbon.reviewingPane', 'doc.reviewingPane');
  return {
    id: 'review',
    label: t('ribbon.tabs.review'),
    groups: [
      {
        id: 'proofing',
        keepLarge: true,
        label: t('ribbon.groups.proofing'),
        items: [
          split(big('review.spellingDialog', 'docRibbon.spelling', 'doc.spelling'), [
            entry('review.spellingDialog', 'commands.review.spellingDialog', 'doc.spelling'),
            entry('review.spelling', 'commands.review.spelling'),
            entry('review.grammar', 'commands.review.grammar'),
            entry('review.autoCorrect', 'commands.review.autoCorrect'),
          ]),
          named('review.thesaurus', 'commands.review.thesaurus', 'slide.thesaurus'),
          named('review.wordCount', 'commands.review.wordCount', 'doc.wordCount'),
        ],
      },
      {
        id: 'speech',
        keepLarge: true,
        label: t('ribbon.groups.speech'),
        items: [
          big('review.readAloud', 'docRibbon.readAloud', 'slide.readAloud'),
          big('edit.dictate', 'commands.edit.dictate', 'edit.dictate'),
        ],
      },
      {
        id: 'accessibility',
        keepLarge: true,
        label: t('docRibbon.groups.accessibility'),
        items: [
          split(big('review.checkDocument', 'docRibbon.checkDocument', 'slide.check'), [
            entry('review.checkDocument', 'docRibbon.checkDocument', 'slide.check'),
            entry('review.checkAdminFormat', 'commands.review.checkAdminFormat'),
            apart(entry('picture.altText', 'docRibbon.altText', 'doc.altText')),
            entry('view.navigationPane', 'docRibbon.navigationPane'),
            apart(
              choice(
                'review.liveAccessibility',
                t('docRibbon.liveAccessibility'),
                c.liveCheck.toggle,
                { checked: c.liveCheck.on },
              ),
            ),
          ]),
        ],
      },
      {
        id: 'language',
        collapseBelow: 1010,
        // Folds whole before the others lose their labels, as in desktop word processors.
        collapseFirst: true,
        label: t('ribbon.groups.language'),
        items: [
          split(big('review.translate', 'commands.review.translate', 'slide.translate'), [
            entry('review.translate', 'docRibbon.translateSelection', 'slide.translate'),
            entry('review.translateDocument', 'docRibbon.translateDocument'),
          ]),
          drop('review.languageMenu', 'docRibbon.language', 'doc.language', [
            entry('review.language', 'commands.review.language', 'doc.language'),
            // Language of the window itself.
            ...(['en-US', 'vi-VN'] as const).map((lang, i) => {
              const line = choice(
                `view.language.${lang}`,
                t(`docRibbon.displayLanguage.${lang}`),
                () => {
                  if (state.language !== lang) c.exec('view.toggleLanguage');
                },
                { checked: state.language === lang },
              );
              return i === 0 ? apart(line) : line;
            }),
          ]),
        ],
      },
      {
        id: 'comments',
        collapseFirst: true,
        label: t('ribbon.groups.comments'),
        items: [
          named('review.newComment', 'docRibbon.newComment', 'review.newComment'),
          split(named('review.deleteComment', 'docRibbon.delete', 'doc.commentDelete'), [
            entry('review.deleteComment', 'docRibbon.deleteComment', 'doc.commentDelete'),
            entry('review.deleteAllComments', 'docRibbon.deleteAllComments'),
          ]),
          named('review.previousComment', 'docRibbon.previous', 'doc.commentPrevious'),
          named('review.nextComment', 'docRibbon.next', 'doc.commentNext'),
          split(named('review.comments', 'docRibbon.showComments', 'slide.comments'), [
            entry('review.comments', 'docRibbon.showComments', 'slide.comments'),
            entry('view.collaborators', 'commands.view.collaborators', 'doc.people'),
          ]),
          named('review.resolveComment', 'docRibbon.resolve', 'doc.commentResolve'),
        ],
      },
      {
        id: 'markup',
        keepLarge: true,
        collapseBelow: 1010,
        label: t('docRibbon.groups.markup'),
        items: [
          control(
            'review.markupMode',
            t('commands.review.markupMode'),
            <MarkupModeSelect
              disabled={!state.doc}
              entries={(
                [
                  ['review.markup.simple', 'commands.review.markupSimple'],
                  ['review.markup.all', 'commands.review.markupAll'],
                  ['review.markup.none', 'commands.review.markupNone'],
                  ['review.markup.original', 'commands.review.markupOriginal'],
                ] as const
              ).map(([id, key]) => c.markupEntry(id, key))}
            />,
          ),
          drop('review.showMarkup', 'docRibbon.showMarkup', 'doc.showMarkup', [], {
            ...small,
            menuContent: () => (
              <ShowMarkupPanel
                entries={(
                  [
                    ['review.markup.insDel', 'commands.review.markupInsDel'],
                    ['review.markup.formatting', 'commands.review.markupFormatting'],
                    ['review.markup.comments', 'commands.review.markupComments'],
                    ['review.markup.balloons', 'commands.review.markupBalloons'],
                  ] as const
                ).map(([id, key]) => c.markupEntry(id, key))}
                reviewers={reviewersOf(state.review)}
                hidden={state.review?.markup?.hiddenReviewers ?? []}
                onReviewers={(hiddenReviewers) => void c.run({ cmd: 'setMarkup', hiddenReviewers })}
              />
            ),
          }),
          split(pane, [
            entry('review.reviewingPane', 'docRibbon.reviewingPaneLeft', 'doc.reviewingPane'),
            entry('review.reviewingPaneBottom', 'docRibbon.reviewingPaneBottom'),
            entry('review.pane', 'docRibbon.changePane'),
          ]),
        ],
      },
      {
        id: 'tracking',
        collapseFirst: true,
        label: t('ribbon.groups.tracking'),
        items: [
          split(big('review.trackChanges', 'docRibbon.trackChanges', 'doc.track'), [
            entry('review.trackChanges', 'docRibbon.trackChanges', 'doc.track'),
            entry('review.lockTracking', 'docRibbon.lockTracking', 'doc.lock'),
            entry('review.moveParagraphUp', 'commands.review.moveParagraphUp'),
            entry('review.moveParagraphDown', 'commands.review.moveParagraphDown'),
          ]),
          split(big('review.accept', 'commands.review.accept', 'doc.accept'), [
            entry('review.accept', 'docRibbon.acceptChange', 'doc.accept'),
            entry('review.acceptAll', 'docRibbon.acceptAll'),
          ]),
          split(big('review.reject', 'commands.review.reject', 'doc.reject'), [
            entry('review.reject', 'docRibbon.rejectChange', 'doc.reject'),
            entry('review.rejectAll', 'docRibbon.rejectAll'),
          ]),
          named('review.previous', 'docRibbon.previous', 'doc.changePrevious'),
          named('review.next', 'docRibbon.next', 'doc.changeNext'),
        ],
      },
      {
        id: 'compare',
        keepLarge: true,
        label: t('ribbon.groups.compare'),
        items: [
          drop('review.compareMenu', 'ribbon.groups.compare', 'doc.compare', [
            entry('review.compare', 'commands.review.compare', 'doc.compare'),
            entry('review.combine', 'commands.review.combine'),
            ...(['none', 'original', 'revised', 'both'] as const).map((shown, i) => {
              const line = entry(`review.sources.${shown}`, `commands.review.sources.${shown}`);
              return i === 0 ? apart(line) : line;
            }),
            apart(entry('review.versions', 'commands.review.versions', 'doc.versions')),
          ]),
        ],
      },
      {
        id: 'protect',
        keepLarge: true,
        collapseFirst: true,
        label: t('ribbon.groups.protect'),
        items: [
          drop('review.protectMenu', 'ribbon.groups.protect', 'doc.protect', [
            entry('file.protect', 'docRibbon.restrictEditing', 'doc.protect'),
            entry('review.protectForms', 'commands.review.protectForms'),
            entry('review.savePassword', 'docRibbon.savePassword'),
          ]),
        ],
      },
      {
        id: 'ai',
        keepLarge: true,
        label: t('ribbon.groups.ai'),
        items: [big('ai.pane', 'commands.ai.pane', 'slide.ai')],
      },
    ],
  };
}

/** The View tab. */
export function viewTab(c: DocRibbonContext): RibbonTab {
  const { t, windows } = c;
  const { big, named, entry, choice, split, drop, check } = kit(c);
  const untitled = t('windows.untitled');
  const open = [
    choice('window.self', `1 ${windows.title || untitled}`, none, { checked: true, enabled: true }),
    ...windows.peers.map((p, i) =>
      choice(
        `window.peer.${p.id}`,
        `${i + 2} ${p.title || untitled}`,
        () => windows.switchTo(p.id),
        {
          enabled: true,
        },
      ),
    ),
  ];
  return {
    id: 'view',
    label: t('ribbon.tabs.view'),
    groups: [
      {
        id: 'views',
        keepLarge: true,
        label: t('ribbon.groups.views'),
        items: [
          big('view.readMode', 'docRibbon.readMode', 'doc.readMode'),
          big('view.printLayout', 'docRibbon.printLayout', 'doc.printLayout'),
          big('view.webLayout', 'docRibbon.webLayout', 'doc.webLayout'),
          named('view.outline', 'commands.view.outline', 'doc.outline'),
          named('view.draft', 'commands.view.draft', 'doc.draft'),
        ],
      },
      {
        id: 'immersive',
        keepLarge: true,
        label: t('docRibbon.groups.immersive'),
        items: [big('view.focusedReader', 'docRibbon.focusedReader', 'doc.immersive')],
      },
      {
        id: 'pageMovement',
        keepLarge: true,
        label: t('docRibbon.groups.pageMovement'),
        items: [
          big(
            'view.pageMovementVertical',
            'commands.view.pageMovementVertical',
            'doc.moveVertical',
          ),
          big('view.pageMovementSide', 'docRibbon.sideToSide', 'doc.moveSide'),
        ],
      },
      {
        id: 'show',
        iconName: 'view.ruler',
        collapseBelow: 1010,
        label: t('ribbon.groups.show'),
        items: [
          check('view.ruler', 'commands.view.ruler'),
          check('view.gridlines', 'commands.view.gridlines'),
          check('view.navigationPane', 'docRibbon.navigationPane'),
        ],
      },
      {
        id: 'zoom',
        keepLarge: true,
        collapseBelow: 900,
        label: t('ribbon.groups.zoom'),
        items: [
          big('view.zoomDialog', 'ribbon.groups.zoom', 'doc.zoom'),
          big('view.zoomReset', 'commands.view.zoomReset', 'doc.zoom100'),
          named('view.onePage', 'commands.view.onePage', 'doc.onePage'),
          named('view.multiplePages', 'commands.view.multiplePages', 'doc.multiplePages'),
          named('view.fitWidth', 'commands.view.pageWidth', 'doc.pageWidth'),
        ],
      },
      {
        id: 'window',
        keepLarge: true,
        collapseBelow: 900,
        label: t('ribbon.groups.window'),
        items: [
          big('window.new', 'commands.window.new', 'slide.windowNew'),
          big('window.arrangeAll', 'commands.window.arrangeAll', 'slide.windowArrange'),
          big('window.split', 'commands.window.split', 'doc.split'),
          named('window.sideBySide', 'commands.window.sideBySide', 'slide.windowSide'),
          named('window.syncScroll', 'commands.window.syncScroll', 'slide.windowSync'),
          named('window.resetPosition', 'commands.window.resetPosition', 'doc.windowReset'),
          drop('window.switch', 'docRibbon.switchWindows', 'doc.windowSwitch', open, {
            enabled: true,
            menuContent: (close) => (
              <WindowList label={t('docRibbon.switchWindows')} windows={open} close={close} />
            ),
          }),
        ],
      },
      {
        id: 'macros',
        keepLarge: true,
        label: t('docRibbon.groups.macros'),
        items: [
          split(big('script.editor', 'docRibbon.macros', 'slide.macros'), [
            entry('script.editor', 'commands.view.scriptEditor', 'slide.macros'),
            entry('script.viewMacros', 'commands.view.viewMacros'),
            entry('script.record', 'commands.view.recordScript'),
            entry('script.convertVba', 'commands.view.convertVba'),
          ]),
        ],
      },
    ],
  };
}

/** Commands of these tabs that have no button there: `Find a command` still offers them. */
export function searchOnlyTab(c: DocRibbonContext): RibbonTab {
  const { t, item } = c;
  return {
    id: 'more',
    label: t('ribbon.tabs.view'),
    groups: [
      {
        id: 'zoom',
        label: t('ribbon.groups.zoom'),
        items: [
          item('view.zoomIn', 'commands.view.zoomIn', null),
          item('view.zoomOut', 'commands.view.zoomOut', null),
          item('view.stylesPane', 'commands.view.stylesPane', null),
        ],
      },
      {
        // They have a key, a dialog or a place in a menu only.
        id: 'font',
        label: t('ribbon.groups.font'),
        items: [
          item('format.allCaps', 'commands.format.allCaps', null),
          item('format.smallCaps', 'commands.format.smallCaps', null),
          item('format.doubleUnderline', 'commands.format.doubleUnderline', null),
          item('format.phoneticGuide', 'commands.format.phoneticGuide', null),
          item('format.combineChars', 'commands.format.combineChars', null),
          item('format.encloseChars', 'commands.format.encloseChars', null),
          item('insert.columnBreak', 'commands.insert.columnBreak', null),
        ],
      },
      {
        // On the status bar, and in File › Options.
        id: 'appearance',
        label: t('ribbon.groups.appearance'),
        items: [
          item('view.focus', 'commands.view.focus', null),
          item('view.toggleTheme', 'docRibbon.theme', null),
          item('view.density', `commands.view.densityIs.${c.density}`, null),
          item('view.toggleLanguage', 'commands.view.toggleLanguage', null),
        ],
      },
      {
        // Behind group launchers.
        id: 'dialogs',
        label: t('ribbon.tabs.layout'),
        items: [
          item('layout.pageSetup', 'commands.layout.pageSetup', null),
          item('references.convertNotes', 'commands.references.convertNotes', null),
          item('references.noteDialog', 'commands.references.noteDialog', null),
          item('references.markTocEntry', 'commands.references.markTocEntry', null),
          item('insert.field', 'commands.insert.field', null),
        ],
      },
    ],
  };
}
