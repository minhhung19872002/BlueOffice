/**
 * Contextual tabs of BlueSlide for the selected object (CORE-UI-008):
 *  - Equation: the selected shape holds an equation (`equation` flag of the engine);
 *  - Object: the selected frame is an embedded / linked workbook (`kind: 'object'`);
 * The tabs only gather registry commands that already exist (`object.*`).
 */
import type { SlideShapeInfo } from '@blueoffice/platform';
import type { RibbonContext, RibbonItem, RibbonTab } from '@blueoffice/ui';
import { Download, Pencil, RefreshCw } from 'lucide-react';
import type { ReactNode } from 'react';

type Item = (
  id: string,
  label: string,
  icon: ReactNode,
  size?: 'large' | 'small',
  checked?: boolean,
) => RibbonItem;
type T = (key: string) => string;

/** Object contexts of the selection. */
export function slideObjectContexts(
  selection: readonly Pick<SlideShapeInfo, 'kind' | 'equation'>[] | null | undefined,
): RibbonContext[] {
  const out: RibbonContext[] = [];
  const one = selection?.length === 1 ? selection[0] : undefined;
  if (one?.equation) out.push('equation');
  if (one?.kind === 'object') out.push('object');
  return out;
}

/** The contextual tabs of `contexts` (in that order). */
export function slideObjectTabs(
  t: T,
  item: Item,
  contexts: readonly RibbonContext[],
  /** The Equation tab (`equations.tsx`). */
  equation?: RibbonTab,
): RibbonTab[] {
  const sm = 'small' as const;
  const tabs: RibbonTab[] = [];
  for (const c of contexts) {
    if (c === 'equation') {
      if (equation) tabs.push(equation);
    } else if (c === 'object') {
      tabs.push({
        id: 'objectTools',
        context: 'object',
        label: t('ribbon.objectTabs.object'),
        groups: [
          {
            id: 'objectEdit',
            label: t('ribbon.objectTabs.groupObject'),
            items: [
              item('object.edit', t('commands.object.edit'), <Pencil size={18} />),
              item('object.saveCopy', t('commands.object.saveCopy'), <Download size={18} />),
            ],
          },
          {
            id: 'objectLinks',
            label: t('ribbon.objectTabs.groupLinks'),
            items: [
              item('object.updateLinks', t('commands.object.updateLinks'), <RefreshCw size={18} />),
            ],
          },
        ],
      });
    }
  }
  return tabs;
}
