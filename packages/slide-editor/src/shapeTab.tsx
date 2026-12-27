/**
 * Groups of the Shape Format tab after Insert Shapes: Shape Styles with fill, outline and
 * effects, WordArt Styles with those of the text, Alt Text, Arrange and Size.
 */
import { Icon, type RibbonGroup, type RibbonItem } from '@blueoffice/ui';
import { accessibilityGroup, arrangeGroup, sizeGroup, type ObjectTabOptions } from './objectTabs';
import { PaintMenu } from './paintMenus';
import { kit, type RibbonContext } from './ribbonTabs';

/** Fill or outline of the selected shapes or of their text. */
function paintDrop(
  c: RibbonContext,
  id: string,
  label: string,
  iconName: string,
  enabled: boolean,
  of: 'shape' | 'text',
  part: 'fill' | 'line',
): RibbonItem {
  return kit(c).drop(id, label, iconName, [], {
    icon: <Icon name={iconName} size={16} />,
    size: 'small',
    labelled: true,
    enabled,
    menuContent: (close) => <PaintMenu c={c} of={of} part={part} close={close} />,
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
  const { t, exec, state, item } = c;
  const [styles, wordArt] = looks;
  const [shapeEffects, textEffects] = effects;
  const pane = item('format.shapePane', '', null).enabled;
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
        paintDrop(
          c,
          'shape.fillMenu',
          t('slideRibbon.shapeFill'),
          'slide.fill',
          state.hasSelection,
          'shape',
          'fill',
        ),
        paintDrop(
          c,
          'shape.lineMenu',
          t('slideRibbon.shapeOutline'),
          'slide.outline',
          state.hasSelection,
          'shape',
          'line',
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
        paintDrop(
          c,
          'text.fillMenu',
          t('slideObject.textFill'),
          'format.fontColor',
          state.hasText,
          'text',
          'fill',
        ),
        paintDrop(
          c,
          'text.lineMenu',
          t('slideObject.textOutline'),
          'slide.outline',
          state.hasText,
          'text',
          'line',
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
