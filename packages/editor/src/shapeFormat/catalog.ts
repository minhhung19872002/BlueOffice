import type { EditCommand } from '@blueoffice/platform';
import { SHAPE_GROUPS } from '@blueoffice/ui';
import { DOC_SHAPES } from '../ShapesMenu';

type LineEnds = 'none' | 'tail' | 'both';

/** Lines and connectors: preset geometry (§20.1.10.56), arrow heads, tile drawing. */
export const DOC_LINES: Record<string, { preset: string; ends: LineEnds; path: string }> = {
  line: { preset: 'line', ends: 'none', path: 'M4 4l16 16' },
  lineArrow: { preset: 'straightConnector1', ends: 'tail', path: 'M4 4l16 16M20 13v7h-7' },
  lineDoubleArrow: {
    preset: 'straightConnector1',
    ends: 'both',
    path: 'M4 4l16 16M20 13v7h-7M4 11V4h7',
  },
  elbow: { preset: 'bentConnector3', ends: 'none', path: 'M4 5h8v14h8' },
  elbowArrow: { preset: 'bentConnector3', ends: 'tail', path: 'M4 5h8v14h8M16 15l4 4-4 4' },
  elbowDoubleArrow: {
    preset: 'bentConnector3',
    ends: 'both',
    path: 'M4 5h8v14h8M16 15l4 4-4 4M8 1L4 5l4 4',
  },
  curve: { preset: 'curvedConnector3', ends: 'none', path: 'M4 5c8 0 8 14 16 14' },
  curveArrow: {
    preset: 'curvedConnector3',
    ends: 'tail',
    path: 'M4 5c8 0 8 14 16 14M16 15l4 4-4 4',
  },
  curveDoubleArrow: {
    preset: 'curvedConnector3',
    ends: 'both',
    path: 'M4 5c8 0 8 14 16 14M16 15l4 4-4 4M8 1L4 5l4 4',
  },
};

/** The Shapes gallery: lines, then every preset geometry by kind. */
export const DOC_SHAPE_GROUPS: readonly { id: string; shapes: readonly string[] }[] = [
  { id: 'lines', shapes: Object.keys(DOC_LINES) },
  ...SHAPE_GROUPS,
];

/** Presets wider or higher than the usual tile, in points. */
const SIZES: Record<string, [number, number]> = {
  ...Object.fromEntries(DOC_SHAPES.map((s) => [s.preset, s.size])),
  leftRightArrow: [108, 48],
  upDownArrow: [48, 108],
  leftBracket: [16, 80],
  rightBracket: [16, 80],
  leftBrace: [20, 80],
  rightBrace: [20, 80],
  mathMinus: [80, 80],
  mathPlus: [80, 80],
  mathMultiply: [80, 80],
  mathDivide: [80, 80],
};
const SQUARE =
  /^(star\d+|heart|sun|smileyFace|donut|noSmoking|plus|quadArrow|circularArrow|octagon)/;

/** Size a shape is inserted at by a plain click, points. */
export function shapeSize(id: string): [number, number] {
  if (id in DOC_LINES) return [96, 60];
  return SIZES[id] ?? (SQUARE.test(id) ? [80, 80] : [96, 72]);
}

/** What the drawing pointer inserts. */
export interface DocShapeTool {
  cmd: 'insertShape';
  preset: string;
  width: number;
  height: number;
  /** A line: any drag gives its two ends, and it is flipped to follow the drag. */
  line?: boolean;
  /** Commands on the new shape, in the same undo step. */
  then?: EditCommand[];
}

const ARROW = { kind: 'triangle' } as const;

/** Arrow heads of a line of the gallery (`null`: none). */
export const lineEnds = (id: string): EditCommand => {
  const ends = DOC_LINES[id]?.ends;
  return {
    cmd: 'shapeLineFormat',
    head: ends === 'both' ? ARROW : null,
    tail: ends && ends !== 'none' ? ARROW : null,
  };
};

/** The drawing tool of shape `id` of the gallery. */
export function shapeTool(id: string): DocShapeTool {
  const [width, height] = shapeSize(id);
  const line = DOC_LINES[id];
  if (!line) return { cmd: 'insertShape', preset: id, width, height };
  return {
    cmd: 'insertShape',
    preset: line.preset,
    width,
    height,
    line: true,
    then: line.ends === 'none' ? [] : [lineEnds(id)],
  };
}

/** Change Shape: the selected shape becomes shape `id`. */
export function changeShape(id: string): EditCommand[] {
  const line = DOC_LINES[id];
  return line
    ? [{ cmd: 'pictureShapePreset', preset: line.preset }, lineEnds(id)]
    : [{ cmd: 'pictureShapePreset', preset: id }];
}
