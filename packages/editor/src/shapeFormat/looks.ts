import type { EditCommand } from '@blueoffice/platform';

/** Shape styles: BlueOffice's own pairs of fill, outline and text colour, by colour. */
const SHAPE_COLORS = ['404040', '2F6DB5', '3F8F5B', 'C8641B', '7A4FB0', '0E7C7B', 'B8860B'];
const SHAPE_KINDS = [
  'outline',
  'fill',
  'soft',
  'framed',
  'clear',
  'shaded',
  'raised',
  'glowing',
] as const;
export const SHAPE_STYLES = SHAPE_KINDS.flatMap((kind) =>
  SHAPE_COLORS.map((color) => ({ id: `${kind}-${color}`, kind, color })),
);
export type ShapeLook = (typeof SHAPE_STYLES)[number];

/** `hex` mixed with white (`k` > 0) or black. */
export function mix(hex: string, k: number): string {
  const to = k > 0 ? 255 : 0;
  return [0, 2, 4]
    .map((i) => {
      const v = parseInt(hex.slice(i, i + 2), 16);
      return Math.round(v + (to - v) * Math.abs(k))
        .toString(16)
        .padStart(2, '0');
    })
    .join('')
    .toUpperCase();
}

/** Fill, outline and its weight of a shape style. */
export function shapeLook({ kind, color }: ShapeLook): [string, string, number] {
  switch (kind) {
    case 'outline':
      return ['FFFFFF', color, 1];
    case 'fill':
      return [color, color, 1];
    case 'soft':
      return [mix(color, 0.75), color, 0.5];
    case 'framed':
      return [color, mix(color, -0.45), 2.25];
    case 'clear':
      return ['none', color, 1.5];
    case 'shaded':
    case 'raised':
      return [color, 'none', 0];
    case 'glowing':
      return [mix(color, 0.85), color, 1];
  }
}

/** Colour of text on a shape style. */
export const lookText = ({ kind, color }: ShapeLook): string =>
  kind === 'outline' || kind === 'clear' || kind === 'soft' || kind === 'glowing'
    ? mix(color, -0.45)
    : 'FFFFFF';

/** The commands of a shape style, one undo step; `text`: the shape holds text. */
export function lookSteps(look: ShapeLook, text: boolean): EditCommand[] {
  const [fill, line, weight] = shapeLook(look);
  const { kind, color } = look;
  const steps: EditCommand[] = [
    { cmd: 'pictureShapeFill', color: fill },
    line === 'none'
      ? { cmd: 'pictureShapeOutline', color: 'none' }
      : { cmd: 'pictureShapeOutline', color: line, weight, dash: 'solid' },
    {
      cmd: 'shapeEffect',
      kind: 'shadow',
      preset: kind === 'raised' ? 'outerBottom' : 'none',
    },
    { cmd: 'shapeEffect', kind: 'glow', preset: kind === 'glowing' ? `8:${color}` : 'none' },
  ];
  if (kind === 'shaded' || kind === 'raised')
    steps.push({ cmd: 'shapeGradient', variation: 'dark', index: 1 });
  if (text) steps.push({ cmd: 'shapeTextFill', color: lookText(look) });
  return steps;
}

/** WordArt styles of the engine (`bo_engine::doc_shapestyle::WORDART`), for their tiles. */
export const WORDART_LOOKS: {
  id: string;
  fill: string | null;
  line?: [string, number];
  shadow?: boolean;
  glow?: string;
  reflection?: boolean;
  gradient?: [string, string];
}[] = [
  { id: 'black', fill: '000000' },
  { id: 'blueShadow', fill: '4472C4', shadow: true },
  { id: 'orangeLined', fill: 'ED7D31', line: ['FFFFFF', 0.5], shadow: true },
  { id: 'whiteBlueLine', fill: 'FFFFFF', line: ['4472C4', 1], shadow: true },
  { id: 'goldBrownLine', fill: 'FFC000', line: ['C55A11', 0.75] },
  { id: 'blackReflection', fill: '000000', reflection: true },
  { id: 'whiteBlackLine', fill: 'FFFFFF', line: ['000000', 0.5], shadow: true },
  { id: 'hollowBlue', fill: null, line: ['4472C4', 1] },
  { id: 'blueGoldGlow', fill: '4472C4', glow: 'FFC000' },
  { id: 'greyReflection', fill: 'A5A5A5', shadow: true, reflection: true },
  { id: 'sunsetGradient', fill: null, gradient: ['ED7D31', 'FFC000'] },
  { id: 'seaGradient', fill: null, gradient: ['4472C4', '70AD47'], shadow: true },
];

/** Text shadows, reflections and glows of the engine (`TEXT_SHADOWS`, …). */
export const TEXT_SHADOWS = [
  ['offsetBottomRight', '2px 2px 2px'],
  ['offsetBottom', '0 3px 2px'],
  ['offsetRight', '3px 0 2px'],
  ['offsetCenter', '0 0 4px'],
  ['offsetTopLeft', '-2px -2px 2px'],
  ['perspective', '4px 5px 3px'],
] as const;
export const TEXT_REFLECTIONS = [
  ['tight', 0.25],
  ['half', 0.5],
  ['full', 0.9],
] as const;
export const TEXT_GLOWS = [
  [5, '4472C4'],
  [5, 'ED7D31'],
  [5, 'FFC000'],
  [8, '70AD47'],
  [8, '5B9BD5'],
  [11, 'A5A5A5'],
] as const;

/** Steps of the transparency menus, percent. */
export const TRANSPARENCIES = [0, 15, 30, 50, 65, 80, 95];

/** Directions of the gradient gallery (`bo_engine::doc_shapestyle::DIRECTIONS`), as CSS. */
export const GRADIENTS = [
  ['toBottomRight', 'to bottom right'],
  ['down', 'to bottom'],
  ['toBottomLeft', 'to bottom left'],
  ['right', 'to right'],
  ['center', ''],
  ['left', 'to left'],
  ['toTopRight', 'to top right'],
  ['up', 'to top'],
  ['toTopLeft', 'to top left'],
] as const;

type End = { kind: 'triangle' | 'arrow' | 'stealth' | 'oval' | 'diamond' } | null;
/** Outline › Arrows: start, end. */
export const ARROWS: [string, End, End][] = [
  ['none', null, null],
  ['end', null, { kind: 'triangle' }],
  ['start', { kind: 'triangle' }, null],
  ['both', { kind: 'triangle' }, { kind: 'triangle' }],
  ['open', null, { kind: 'arrow' }],
  ['openBoth', { kind: 'arrow' }, { kind: 'arrow' }],
  ['stealth', null, { kind: 'stealth' }],
  ['dotArrow', { kind: 'oval' }, { kind: 'triangle' }],
  ['dots', { kind: 'oval' }, { kind: 'oval' }],
  ['diamonds', { kind: 'diamond' }, { kind: 'diamond' }],
];
