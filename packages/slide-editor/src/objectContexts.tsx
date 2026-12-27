/**
 * Contextual tabs of BlueSlide for the selected object (CORE-UI-008):
 *  - Equation: the selected shape holds an equation (`equation` flag of the engine);
 *  - Object: the selected frame is an embedded / linked workbook (`kind: 'object'`);
 * The tabs only gather registry commands that already exist (`arrange.*`, `edit.*`,
 * `object.*`).
 */
import type { SlideShapeInfo } from '@blueoffice/platform';
import type { RibbonContext, RibbonItem, RibbonTab } from '@blueoffice/ui';
import { BringToFront, Copy, Download, Pencil, RefreshCw, SendToBack, Trash } from 'lucide-react';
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
export function slideObjectTabs(t: T, item: Item, contexts: readonly RibbonContext[]): RibbonTab[] {
  const sm = 'small' as const;
  const tabs: RibbonTab[] = [];
  for (const c of contexts) {
    if (c === 'equation') {
      tabs.push({
        id: 'equationTools',
        context: 'equation',
        label: t('ribbon.objectTabs.equation'),
        groups: [
          {
            id: 'equationArrange',
            label: t('ribbon.objectTabs.groupArrange'),
            items: [
              item('arrange.front', t('slideEditor.bringToFront'), <BringToFront size={16} />, sm),
              item('arrange.back', t('slideEditor.sendToBack'), <SendToBack size={16} />, sm),
            ],
          },
          {
            id: 'equationEdit',
            label: t('slideEditor.groupEdit'),
            items: [
              item('equation.edit', t('equation.editTitle'), <Pencil size={18} />),
              item('edit.duplicate', t('slideEditor.duplicate'), <Copy size={16} />, sm),
              item('edit.delete', t('slideEditor.delete'), <Trash size={16} />, sm),
            ],
          },
        ],
      });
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
