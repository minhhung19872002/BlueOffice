/** The Draw tab of BlueDoc and the Ink group of its Review tab (CORE-INK-001). */
import type { RibbonGroup, RibbonItem, RibbonTab } from '@blueoffice/ui';
import { Circle, Minus } from 'lucide-react';
import { kit, type DocRibbonContext } from '../docRibbonTabs';
import { WIDTH_PRESETS } from './drawState';
import { HIGHLIGHTER_COLORS, PEN_COLORS, type DrawState } from './inkTools';

/** The Draw tab; the colours are those of the pen in hand (`draw`). */
export function docDrawTab(c: DocRibbonContext, draw: DrawState): RibbonTab {
  const { t, item } = c;
  const { big, named, entry, split } = kit(c);
  const swatches = (kind: string, colors: Record<string, string>): RibbonItem[] =>
    Object.entries(colors)
      .map(([name, hex]) =>
        item(
          `draw.${kind}.${name}`,
          `drawTools.colors.${name}`,
          <Circle size={18} fill={`#${hex}`} color={`#${hex}`} aria-hidden="true" />,
          'small',
        ),
      )
      .map((i) => ({ ...i, simplified: true }));
  return {
    id: 'draw',
    label: t('drawTools.tab'),
    groups: [
      {
        id: 'drawTools',
        label: t('drawTools.groupTools'),
        items: [
          ...[
            big('draw.select', 'drawTools.select', 'ink.select'),
            big('draw.lasso', 'docDraw.lasso', 'ink.lasso'),
            split(big('draw.eraserStroke', 'docDraw.eraser', 'ink.eraserStroke'), [
              entry('draw.eraserStroke', 'drawTools.eraserStroke', 'ink.eraserStroke'),
              entry('draw.eraserPoint', 'drawTools.eraserPoint', 'ink.eraserPoint'),
            ]),
            big('draw.pen', 'drawTools.pen', 'ink.pen'),
            big('draw.highlighter', 'drawTools.highlighter', 'ink.highlighter'),
            big('draw.touch', 'docDraw.touch', 'ink.touch'),
          ].map((i) => ({ ...i, simplified: true })),
        ],
      },
      {
        id: 'drawColors',
        label: t('drawTools.groupColor'),
        items:
          draw.tool === 'highlighter'
            ? swatches('highlight', HIGHLIGHTER_COLORS)
            : swatches('color', PEN_COLORS),
      },
      {
        id: 'drawWidths',
        label: t('drawTools.groupWidth'),
        items: WIDTH_PRESETS.map((w, i) => ({
          ...item(
            `draw.width.${w}`,
            `drawTools.width.${w}`,
            <Minus size={18} strokeWidth={1.2 + i * 1.8} aria-hidden="true" />,
            'small',
          ),
          labelled: true,
        })),
      },
      {
        id: 'drawSelection',
        label: t('docDraw.groupSelection'),
        items: [
          named('draw.nextInk', 'docDraw.nextInk', 'ink.next'),
          named('draw.selectAllInk', 'docDraw.selectAll', 'ink.selectAll'),
        ],
      },
      {
        id: 'drawConvert',
        label: t('drawTools.groupConvert'),
        items: [
          big('draw.inkToShape', 'docDraw.toShape', 'ink.toShape'),
          named('draw.autoShape', 'docDraw.autoShape', 'ink.autoShape'),
        ],
      },
      {
        id: 'drawReplay',
        label: t('drawTools.groupReplay'),
        items: [big('draw.replay', 'drawTools.replay', 'ink.replay')],
      },
      {
        id: 'drawInsert',
        label: t('docDraw.groupInsert'),
        items: [big('draw.canvas', 'docDraw.canvas', 'ink.canvas')],
      },
    ],
  };
}

/** Review › Ink. */
export function inkGroup(c: DocRibbonContext): RibbonGroup {
  const { big, entry, split } = kit(c);
  return {
    id: 'ink',
    label: c.t('docDraw.groupInk'),
    items: [
      split(big('review.hideInk', 'docDraw.hideInk', 'ink.hide'), [
        entry('review.hideInk', 'docDraw.hideInk', 'ink.hide'),
        entry('review.deleteInk', 'docDraw.deleteInk', 'ink.delete'),
      ]),
    ],
  };
}
