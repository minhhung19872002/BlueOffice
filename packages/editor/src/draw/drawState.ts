/**
 * What the `draw.*` commands of BlueDoc and BlueSlide do to the state of the Draw tab
 * (CORE-INK-001), no DOM.
 */
import {
  snapAngle,
  type DrawState,
  type DrawTool,
  type HighlighterColor,
  type PenColor,
  type Ruler,
  type WidthPreset,
} from './inkTools';

export const DRAW_TOOLS: readonly DrawTool[] = [
  'select',
  'pen',
  'highlighter',
  'eraserStroke',
  'eraserPoint',
  'lasso',
];
export const WIDTH_PRESETS: readonly WidthPreset[] = ['fine', 'medium', 'bold'];

/** Sizes of the point eraser and the one that stops at crossings (`draw.<name>`). */
export const ERASERS = {
  eraserSmall: { radius: 3, mode: 'point' },
  eraserMedium: { radius: 8, mode: 'point' },
  eraserSegment: { radius: 4, mode: 'segment' },
} as const;

/** Pressed state of a command. */
export function isDrawChecked(s: DrawState, id: string): boolean {
  const [, kind, arg] = id.split('.');
  if (DRAW_TOOLS.includes(kind as DrawTool)) return s.tool === kind;
  const eraser = ERASERS[kind as keyof typeof ERASERS];
  if (eraser) return s.tool === 'eraserPoint' && s.eraser === eraser;
  if (kind === 'color') return s.penColor === arg && s.tool !== 'highlighter';
  if (kind === 'highlight') return s.highlighterColor === arg && s.tool === 'highlighter';
  if (kind === 'width') {
    return (s.tool === 'highlighter' ? s.highlighterWidth : s.penWidth) === arg;
  }
  if (kind === 'ruler') return s.ruler !== null;
  if (kind === 'autoShape') return s.autoShape;
  return false;
}

/** State after a command (pure; `page` centres a new ruler). */
export function applyDrawCommand(
  s: DrawState,
  id: string,
  page: { width: number; height: number },
): DrawState {
  const [, kind, arg] = id.split('.');
  if (DRAW_TOOLS.includes(kind as DrawTool)) {
    return { ...s, tool: kind as DrawState['tool'], eraser: undefined };
  }
  switch (kind) {
    case 'eraserSmall':
    case 'eraserMedium':
    case 'eraserSegment':
      return { ...s, tool: 'eraserPoint', eraser: ERASERS[kind] };
    case 'color':
      return { ...s, brush: undefined, penColor: arg as PenColor, tool: 'pen' };
    case 'highlight':
      return {
        ...s,
        brush: undefined,
        highlighterColor: arg as HighlighterColor,
        tool: 'highlighter',
      };
    case 'width': {
      const w = arg as WidthPreset;
      return s.tool === 'highlighter'
        ? { ...s, brush: undefined, highlighterWidth: w }
        : { ...s, brush: undefined, penWidth: w };
    }
    case 'ruler':
      return {
        ...s,
        ruler: s.ruler ? null : { x: page.width / 2, y: page.height / 2, angle: 0 },
      };
    case 'autoShape':
      // Drawing in the automatic mode needs the pen.
      return {
        ...s,
        autoShape: !s.autoShape,
        tool: !s.autoShape && s.tool !== 'pen' ? 'pen' : s.tool,
      };
    case 'rulerLeft':
    case 'rulerRight': {
      const r: Ruler = s.ruler ?? {
        x: page.width / 2,
        y: page.height / 2,
        angle: 0,
      };
      return {
        ...s,
        ruler: { ...r, angle: snapAngle(r.angle + (kind === 'rulerLeft' ? -15 : 15)) },
      };
    }
    default:
      return s;
  }
}
