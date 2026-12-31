/**
 * The small toolbar over a right-click menu of a shape: Quick Styles, Shape Fill and Shape
 * Outline with the same panels as on the Home tab.
 */
import { Icon, Popover, type RibbonItem, type RibbonTab } from '@blueoffice/ui';

const SHAPE_BAR = ['slide.quickStyles', 'format.fillMenu', 'format.lineMenu'];

/** The bar of a shape: buttons of the ribbon that open their panel. */
export function shapeBarItems(tabs: readonly RibbonTab[]): RibbonItem[] {
  const all = tabs.flatMap((tb) => tb.groups.flatMap((g) => g.items));
  return SHAPE_BAR.flatMap((id) => {
    const i = all.find((x) => x.id === id);
    const panel = i?.menuContent;
    if (!i || !panel) return [];
    return {
      ...i,
      render: (
        <Popover
          label={i.label}
          testId={`mini-${id}`}
          disabled={i.enabled === false}
          trigger={i.icon ?? <Icon name={i.iconName ?? i.id} size={16} />}
        >
          {(close) => panel(close)}
        </Popover>
      ),
    };
  });
}
