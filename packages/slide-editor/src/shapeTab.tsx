/**
 * Groups of the Shape Format tab after Insert Shapes: Shape Styles with fill, outline and
 * effects, WordArt Styles with those of the text, Alt Text, Arrange and Size.
 */
import type { SlidePaintColor } from '@blueoffice/platform';
import { Icon, type RibbonGroup, type RibbonItem } from '@blueoffice/ui';
import { ShapeColorMenu } from './format/ShapeColorMenu';
import { accessibilityGroup, arrangeGroup, sizeGroup, type ObjectTabOptions } from './objectTabs';
import { kit, noPalette, type RibbonContext } from './ribbonTabs';

/** A colour menu that says what "none" is; picking a colour gives a solid fill or line. */
export function colorDrop(
  c: RibbonContext,
  id: string,
  label: string,
  iconName: string,
  none: string,
  enabled: boolean,
  onPick: (color: SlidePaintColor | null) => void,
): RibbonItem {
  return kit(c).drop(id, label, iconName, [], {
    icon: <Icon name={iconName} size={16} />,
    size: 'small',
    labelled: true,
    enabled,
    menuContent: (close) => (
      <ShapeColorMenu
        load={c.palette ?? noPalette}
        none={none}
        onPick={(color) => {
          close();
          onPick(color);
        }}
      />
    ),
  });
}

export function shapeFormatGroups(
  c: RibbonContext,
  o: ObjectTabOptions,
  /** Shape Styles and WordArt Styles. */
  looks: RibbonGroup[],
  /** Shape Effects and Text Effects. */
  effects: RibbonItem[],
): RibbonGroup[] {
  const { t, run, exec, state, item } = c;
  const [styles, wordArt] = looks;
  const [shapeEffects, textEffects] = effects;
  const pane = item('format.shapePane', '', null).enabled;
  const paint = (color: SlidePaintColor | null) =>
    color ? ({ kind: 'solid', color } as const) : ({ kind: 'none' } as const);
  const out: RibbonGroup[] = [];
  if (styles)
    out.push({
      ...styles,
      smallColumns: true,
      threeRows: true,
      launcher: {
        id: 'format.objectPane',
        label: t('slideFormat.shape'),
        onSelect: () => exec('format.objectPane'),
        enabled: pane,
      },
      items: [
        ...styles.items,
        colorDrop(
          c,
          'shape.fillMenu',
          t('slideRibbon.shapeFill'),
          'slide.fill',
          t('slideEditor.noFill'),
          state.hasSelection,
          (color) => run({ cmd: 'setShapeFill', fill: paint(color) }),
        ),
        colorDrop(
          c,
          'shape.lineMenu',
          t('slideRibbon.shapeOutline'),
          'slide.outline',
          t('slideRibbon.noOutline'),
          state.hasSelection,
          (color) => run({ cmd: 'setShapeLine', line: { fill: paint(color) } }),
        ),
        ...(shapeEffects ? [{ ...shapeEffects, size: 'small' as const }] : []),
      ],
    });
  if (wordArt)
    out.push({
      ...wordArt,
      smallColumns: true,
      threeRows: true,
      launcher: {
        id: 'format.textPane',
        label: t('commands.format.textPane'),
        onSelect: () => exec('format.textPane'),
        enabled: pane && state.hasText,
      },
      items: [
        ...wordArt.items,
        colorDrop(
          c,
          'text.fillMenu',
          t('slideObject.textFill'),
          'format.fontColor',
          t('slideFormat.noFill'),
          state.hasText,
          (color) => run({ cmd: 'setTextPaint', fill: paint(color) }),
        ),
        colorDrop(
          c,
          'text.lineMenu',
          t('slideObject.textOutline'),
          'slide.outline',
          t('slideRibbon.noOutline'),
          state.hasText,
          (color) => run({ cmd: 'setTextPaint', line: { fill: paint(color) } }),
        ),
        ...(textEffects ? [{ ...textEffects, size: 'small' as const }] : []),
      ],
    });
  return [
    ...out,
    accessibilityGroup(c, 'shapeAccessibility'),
    arrangeGroup(c, 'shapeArrange', true, true),
    sizeGroup(c, 'shapeSize', o),
  ];
}
