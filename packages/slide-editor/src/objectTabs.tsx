/**
 * Picture Format, Chart Design and Format (chart) of BlueSlide: what is on the tabs of a
 * selected picture or chart, in the order of desktop presentation programs. The buttons run
 * registry commands; the panels are those of `@blueoffice/editor` and `@blueoffice/ui`.
 */
import {
  ArtisticPanel,
  smartArtDesignGroups,
  smartArtDesignLabels,
  type SmartArtToolsApi,
  ChartElementsList,
  PictureSize,
  QuickStylesPanel,
  QuickStylesStrip,
  chartDesignLabels,
  chartElementIds,
  chartElementName,
  layoutTexts,
} from '@blueoffice/editor';
import type { useTranslation } from '@blueoffice/i18n';
import type { ChartGallery, PictureCommand, SlideChartData } from '@blueoffice/platform';
import {
  ChartChoices,
  ChartStyleStrip,
  Icon,
  type PicturePanels,
  type PictureToolsInfo,
  type RibbonGroup,
  type RibbonItem,
  type RibbonTab,
} from '@blueoffice/ui';
import { chartResets, chartStyleGroups } from './chartFormat';
import { alignEntries, commandsOf, groupEntries, rotateEntries } from './arrangeMenus';
import { Flyout } from './flyout';
import { EffectsMenu } from './fxMenus';
import { PaintMenu } from './paintMenus';
import { ToDiagramPanel, styleItems } from './styleTools';
import { kit, shapesGallery, type RibbonContext } from './ribbonTabs';
import { CropMenu, PictureMenu } from './pictureMenus';
import { RecolorGallery, RecolorMore } from './pictureRecolor';
import styles from './ribbonTabs.module.css';

/** Rows as columns: each category becomes a series. */
export function transposed(d: SlideChartData): SlideChartData {
  return {
    categories: d.series.map((s) => s.name),
    series: d.categories.map((name, i) => ({
      name,
      values: d.series.map((s) => s.values[i] ?? null),
    })),
  };
}

export interface ObjectTabOptions {
  language: string;
  /** Size of the one selected object, points. */
  size: { width: number; height: number } | null;
  onResize: (width: number, height: number) => void;
}

const none = () => {};
const noPalette = () => Promise.resolve(null);

/** Only the icon, the name in the tooltip. */
const bare = (iconName: string): Partial<RibbonItem> => ({
  labelled: false,
  icon: <Icon name={iconName} size={20} />,
});

/**
 * Forward, backward, selection pane, align, group and rotate, as on every object tab; `names`:
 * the tab has room for the names of the last three.
 */
export function arrangeGroup(
  c: RibbonContext,
  id: string,
  turns: boolean,
  names = false,
): RibbonGroup {
  const { t, item, state } = c;
  const { named, drop } = kit(c);
  const at = (cmd: string, key: string): RibbonItem => item(cmd, t(`slideEditor.${key}`), null);
  const menu = (cmd: string, key: string, more: RibbonItem[]): RibbonItem => ({
    ...named(cmd, t(`slideEditor.${key}`)),
    menu: more,
  });
  const last = (iconName: string): Partial<RibbonItem> => ({
    size: 'small',
    ...(names ? { labelled: true } : bare(iconName)),
  });
  return {
    id,
    label: t('slideEditor.arrangeTab'),
    // Three rows of small buttons, though none of the group is large.
    threeRows: true,
    smallColumns: true,
    items: [
      menu('arrange.forward', 'bringForward', [
        at('arrange.forward', 'bringForward'),
        at('arrange.front', 'bringToFront'),
      ]),
      menu('arrange.backward', 'sendBackward', [
        at('arrange.backward', 'sendBackward'),
        at('arrange.back', 'sendToBack'),
      ]),
      named('view.selectionPane', t('slideEditor.selectionPane'), {
        iconName: 'doc.selectionPane',
      }),
      drop(
        'arrange.alignMenu',
        t('slideEditor.groupAlign'),
        'doc.align',
        commandsOf(c, alignEntries(c, none)),
        {
          ...last('doc.align'),
          enabled: state.hasSelection,
          menuContent: (close) => (
            <Flyout label={t('slideEditor.groupAlign')} entries={alignEntries(c, close)} />
          ),
        },
      ),
      drop(
        'arrange.groupMenu',
        t('slideEditor.groupGroup'),
        'doc.group',
        commandsOf(c, groupEntries(c, none)),
        {
          ...last('doc.group'),
          enabled: !!state.multi || !!state.isGroup || !!c.edit?.canRegroup,
          menuContent: (close) => (
            <Flyout label={t('slideEditor.groupGroup')} entries={groupEntries(c, close)} />
          ),
        },
      ),
      drop(
        'arrange.rotateMenu',
        t('slideObject.rotate'),
        'doc.rotate',
        commandsOf(c, rotateEntries(c, none)),
        {
          ...last('doc.rotate'),
          enabled: turns,
          menuContent: (close) => (
            <Flyout label={t('slideObject.rotate')} entries={rotateEntries(c, close)} />
          ),
        },
      ),
    ],
  };
}

/** Height and Width, the pane with exact values behind the launcher. */
export function sizeGroup(
  c: RibbonContext,
  id: string,
  { language, size, onResize }: ObjectTabOptions,
  before: RibbonItem[] = [],
): RibbonGroup {
  const { t, exec } = c;
  return {
    id,
    label: t('pictureTools.groupSize'),
    launcher: {
      id: 'format.sizePane',
      label: t('slideObject.sizeOptions'),
      onSelect: () => exec('format.sizePane'),
    },
    items: [
      ...before,
      kit(c).control(
        `${id}.size`,
        t('pictureTools.groupSize'),
        <PictureSize size={size} language={language} onResize={onResize} />,
      ),
    ],
  };
}

export function accessibilityGroup(c: RibbonContext, id: string): RibbonGroup {
  return {
    id,
    label: c.t('docRibbon.groups.accessibility'),
    items: [
      { ...c.item('format.altText', c.t('docRibbon.altText'), null), iconName: 'doc.altText' },
    ],
  };
}

/** The Picture Format tab. */
export function pictureTab(
  c: RibbonContext,
  o: ObjectTabOptions & {
    info: PictureToolsInfo | null;
    panels: PicturePanels;
    send: (cmd: PictureCommand) => void;
    /** It is being cropped on the slide. */
    cropping: boolean;
    /** The picture with each artistic effect (PNG, base64). */
    artistic: () => Promise<string[] | null>;
  },
): RibbonTab {
  const { t, item, exec } = c;
  const { tiny, named, drop } = kit(c);
  const { info, panels, send } = o;
  const small = { size: 'small' as const };
  const palette = c.palette ?? noPalette;
  const diagrams = styleItems(t, item).pictureDiagrams();
  const entry = (id: string, key: string) => item(id, t(key), null);
  const options = (key: string) => ({ id: 'format.shapePane', label: t(key) });
  const remove = item('picture.removeBackground', t('pictureTools.removeBackground'), null);
  return {
    id: 'pictureFormat',
    context: 'picture',
    label: t('docRibbon.pictureFormat'),
    groups: [
      {
        id: 'pictureAdjust',
        label: t('pictureTools.groupAdjust'),
        smallColumns: true,
        items: [
          {
            ...remove,
            iconName: 'doc.removeBackground',
            enabled: remove.enabled && info?.removable !== false,
          },
          drop(
            'picture.corrections',
            t('docRibbon.corrections'),
            'doc.corrections',
            [entry('picture.adjust', 'pictureTools.adjust')],
            {
              menuContent: (close) => (
                <PictureMenu c={c} close={close} rows={[options('slideMenus.correctionsOptions')]}>
                  {panels.gallery('corrections', close)}
                </PictureMenu>
              ),
            },
          ),
          drop('picture.color', t('docRibbon.color'), 'doc.pictureColor', [], {
            ...small,
            labelled: true,
            menuContent: (close) => (
              <PictureMenu
                c={c}
                close={close}
                rows={[
                  {
                    id: 'recolorMore',
                    label: t('slideMenus.moreVariations'),
                    content: () => (
                      <RecolorMore
                        load={palette}
                        onPick={(duotone) => {
                          close();
                          panels.recolor(duotone);
                        }}
                      />
                    ),
                  },
                  {
                    id: 'picture.transparentColor',
                    label: t('slideMenus.transparentColor'),
                  },
                  options('slideMenus.colorOptions'),
                ]}
              >
                <RecolorGallery
                  t={t}
                  load={palette}
                  gallery={(recolors) => panels.gallery('color', close, recolors)}
                />
              </PictureMenu>
            ),
          }),
          drop('picture.artistic', t('docRibbon.artistic'), 'doc.artistic', [], {
            ...small,
            labelled: true,
            menuContent: (close) => <ArtisticPanel load={o.artistic} send={send} close={close} />,
          }),
          drop('picture.transparency', t('docRibbon.transparency'), 'doc.transparency', [], {
            ...small,
            labelled: true,
            menuContent: (close) => panels.gallery('transparency', close),
          }),
          tiny('picture.compress', t('docRibbon.compress'), bare('doc.compress')),
          drop(
            'picture.changeMenu',
            t('docRibbon.changePicture'),
            'doc.changePicture',
            [
              { ...entry('picture.change', 'slideMenus.changeFile'), iconName: 'insert.image' },
              { ...entry('picture.changeIcon', 'slideMenus.changeIcon'), iconName: 'insert.icon' },
              {
                ...entry('picture.changeClipboard', 'slideMenus.changeClipboard'),
                iconName: 'slide.paste.picture',
              },
            ],
            small,
          ),
          {
            ...tiny('picture.reset', t('docRibbon.resetPicture'), bare('doc.resetPicture')),
            menu: [
              entry('picture.reset', 'docRibbon.resetPicture'),
              entry('picture.resetSize', 'docRibbon.resetSize'),
            ],
          },
          ...(info?.svg
            ? [named('picture.toShapes', t('pictureTools.toShapes'), { iconName: 'insert.shapes' })]
            : []),
        ],
      },
      {
        id: 'pictureStyles',
        label: t('docRibbon.groups.pictureStyles'),
        threeRows: true,
        smallColumns: true,
        launcher: {
          id: 'format.pictureStylesPane',
          label: t('slideFormat.formatPicture'),
          onSelect: () => exec('format.shapePane'),
        },
        items: [
          kit(c).control(
            'picture.quickStyles',
            t('pictureStyles.quick'),
            <QuickStylesStrip send={send} />,
            {
              menuContent: (close) => <QuickStylesPanel send={send} close={close} />,
            },
          ),
          drop('picture.border', t('pictureStyles.border'), 'doc.pictureBorder', [], {
            ...small,
            labelled: true,
            menuContent: (close) => <PaintMenu c={c} of="shape" part="line" close={close} />,
          }),
          drop('picture.effects', t('pictureStyles.effects'), 'doc.pictureEffects', [], {
            ...small,
            labelled: true,
            menuContent: (close) => <EffectsMenu c={c} of="picture" close={close} />,
          }),
          drop(
            'picture.toDiagramMenu',
            t('slideMenus.pictureLayout'),
            'slide.toDiagram',
            diagrams,
            {
              ...small,
              labelled: true,
              menuContent: (close) => (
                <ToDiagramPanel
                  t={t}
                  items={new Map(diagrams.map((i) => [i.id.split('.').at(-1) ?? '', i]))}
                  load={c.diagrams ?? (() => Promise.resolve([]))}
                  close={close}
                />
              ),
            },
          ),
        ],
      },
      accessibilityGroup(c, 'pictureAccessibility'),
      arrangeGroup(c, 'pictureArrange', true),
      sizeGroup(c, 'pictureSize', o, [
        {
          ...item('picture.cropOnSlide', t('pictureTools.crop'), null, 'large', o.cropping),
          iconName: 'doc.crop',
          menu: [entry('picture.customCrop', 'pictureTools.customCrop')],
          menuContent: (close) => <CropMenu c={c} send={send} close={close} />,
        },
      ]),
    ],
  };
}

/** SmartArt Design and Format of a selected diagram. */
export function smartArtTabs(
  c: RibbonContext,
  api: SmartArtToolsApi,
  o: ObjectTabOptions,
): RibbonTab[] {
  const { t, item, exec } = c;
  return [
    {
      id: 'smartart',
      context: 'smartArt',
      label: t('slideEditor.smartart.tab'),
      groups: smartArtDesignGroups({
        api,
        labels: smartArtDesignLabels(t).design,
        mk: (id, label, icon, size) => item(id, label, icon, size),
      }).map((g) =>
        g.id === 'smartartCreate'
          ? {
              ...g,
              launcher: {
                id: 'smartart.edit',
                label: t('slideEditor.smartart.design.edit'),
                onSelect: () => exec('smartart.edit'),
              },
            }
          : g,
      ),
    },
    {
      id: 'smartartFormat',
      context: 'smartArt',
      label: t('slideObject.format'),
      groups: [
        accessibilityGroup(c, 'smartartAccessibility'),
        arrangeGroup(c, 'smartartArrange', true),
        sizeGroup(c, 'smartartSize', o),
      ],
    },
  ];
}

export interface ChartTabOptions extends ObjectTabOptions {
  /** Translator of the shared chart controls. */
  tr: ReturnType<typeof useTranslation>['t'];
  load: () => Promise<ChartGallery | null>;
  /** The element the format pane shows. */
  element: string;
  onElement: (id: string) => void;
  paneOpen: boolean;
}

/** Chart Design and Format of a selected chart. */
export function chartTabs(c: RibbonContext, o: ChartTabOptions): RibbonTab[] {
  const { t, item, exec, edit, run } = c;
  const { named, drop, control } = kit(c);
  const labels = chartDesignLabels(o.tr);
  const elements = edit?.chart?.elements ?? null;
  const design = (spec: { style?: string; colors?: string; layout?: string }) =>
    run({ cmd: 'setChart', ...spec, texts: layoutTexts(o.tr) });
  const big = (id: string, label: string, iconName: string) => ({
    ...item(id, label, null),
    iconName,
  });
  const ids = elements ? chartElementIds(elements) : [];
  return [
    {
      id: 'chart',
      context: 'chart',
      label: t('slideObject.chartDesign'),
      groups: [
        {
          id: 'chartLayouts',
          label: t('chartDesign.groupLayouts'),
          items: [
            drop('chart.addElement', t('chartFormat.addElement'), 'sheet.chart.addElement', [], {
              enabled: !!elements,
              menuContent: (close) => (
                <ChartElementsList t={o.tr} info={elements} run={exec} close={close} />
              ),
            }),
            drop('chart.quickLayout', labels.layouts, 'sheet.chart.quickLayout', [], {
              menuContent: (close) => (
                <ChartChoices
                  kind="layouts"
                  load={o.load}
                  labels={labels}
                  close={close}
                  onPick={(layout) => design({ layout })}
                />
              ),
            }),
          ],
        },
        {
          id: 'chartStyles',
          label: t('chartDesign.groupStyles'),
          threeRows: true,
          items: [
            drop('chart.colors', labels.colors, 'sheet.chart.colors', [], {
              menuContent: (close) => (
                <ChartChoices
                  kind="colors"
                  load={o.load}
                  labels={labels}
                  close={close}
                  onPick={(colors) => design({ colors })}
                />
              ),
            }),
            control(
              'chart.styles',
              labels.styles,
              <ChartStyleStrip
                load={o.load}
                labels={labels}
                onPick={(style) => design({ style })}
              />,
            ),
          ],
        },
        {
          id: 'chartData',
          label: t('slideObject.data'),
          items: [
            big(
              'chart.switchRowColumn',
              t('slideObject.switchRowColumn'),
              'sheet.chart.switchRowColumn',
            ),
            big('chart.selectData', t('slideObject.selectData'), 'sheet.chart.selectData'),
            big('chart.edit', t('slideObject.editData'), 'sheet.chart.editData'),
            big('chart.refreshData', t('slideObject.refreshData'), 'sheet.chart.refreshData'),
          ],
        },
        {
          id: 'chartType',
          label: t('slideObject.type'),
          items: [big('chart.changeType', t('slideObject.changeType'), 'insert.chart')],
        },
      ],
    },
    {
      id: 'chartFormat',
      context: 'chart',
      label: t('slideObject.format'),
      groups: [
        {
          id: 'chartSelection',
          label: t('slideObject.currentSelection'),
          threeRows: true,
          smallColumns: true,
          items: [
            control(
              'chart.element',
              t('slideObject.chartElement'),
              <select
                className={styles.elementBox}
                aria-label={t('slideObject.chartElement')}
                data-testid="chart-element-box"
                disabled={!elements}
                value={ids.includes(o.element) ? o.element : 'chartArea'}
                onChange={(e) => o.onElement(e.target.value)}
              >
                {elements &&
                  ids.map((id) => (
                    <option key={id} value={id}>
                      {chartElementName(id, elements, o.tr)}
                    </option>
                  ))}
              </select>,
              { size: 'small' },
            ),
            named('chart.format', t('slideObject.formatSelection'), {
              iconName: 'sheet.chart.format',
              checked: o.paneOpen,
            }),
            {
              ...drop('chart.reset', t('slideObject.resetStyle'), 'slide.reset', [], {
                size: 'small',
                labelled: true,
                enabled: !!elements && chartResets(o.element),
              }),
              menu: undefined,
              menuOnly: false,
              onSelect: () => run({ cmd: 'setChart', elements: { reset: o.element } }),
            },
          ],
        },
        {
          id: 'chartShapes',
          label: t('slideObject.insertShapes'),
          items: [
            shapesGallery(c),
            // A chart keeps its frame: only shapes and pictures take another outline.
            drop('shape.changeMenu', t('slideObject.changeShape'), 'insert.shapes', [], {
              enabled: false,
            }),
          ],
        },
        ...chartStyleGroups(
          {
            t,
            elements,
            palette: c.palette,
            apply: (patch) => run({ cmd: 'setChart', elements: patch }),
          },
          o.element,
        ),
        accessibilityGroup(c, 'chartAccessibility'),
        arrangeGroup(c, 'chartArrange', false, true),
        sizeGroup(c, 'chartSize', o),
      ],
    },
  ];
}
