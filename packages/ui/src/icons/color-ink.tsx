// The Draw tab of BlueDoc and Review › Hide Ink, merged into COLOR_ICONS (color.tsx has the
// drawing rules: own geometric shapes on a 24×24 grid, a white object with a dark outline, one or
// two solid accents). Drawn from scratch; nothing is traced or adapted from another product.
import type { ReactNode } from 'react';
import type { IconDrawingProps, IconSpec } from './types';

const PAGE = 'var(--bo-ic-page)';
const INK = 'var(--bo-ic-ink)';
const BLUE = 'var(--bo-ic-blue)';
const ORANGE = 'var(--bo-ic-orange)';
const SOFT = 'var(--bo-ic-soft)';

function own(label: string, children: ReactNode): IconSpec {
  const Drawing = ({ size = 24, strokeWidth = 1.5, ...rest }: IconDrawingProps) => (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={INK}
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      {...rest}
      className={['bo-icon-color', rest.className].filter(Boolean).join(' ')}
    >
      {children}
    </svg>
  );
  Drawing.displayName = `ColorInk${label}`;
  return { svg: Drawing, source: 'bluestar' };
}

/** A hand-drawn wave. */
const wave = (d: string, c: string = BLUE, w = 2) => (
  <path d={d} stroke={c} strokeWidth={w} fill="none" />
);
const closed = (d: string, fill: string) => <path d={d} fill={fill} />;

/** The icons, by the name the ribbon asks for. */
export const INK_COLOR_ICONS: Readonly<Record<string, IconSpec>> = {
  'ink.select': own('Select', closed('M6 3l12.5 9.5-5.8.9 3.3 6.2-2.6 1.4-3.3-6.3L6 18.8z', PAGE)),
  'ink.pen': own(
    'Pen',
    <>
      {closed('M14.5 3.5l4.5 4.5L9 18l-5.5 1L4.5 13.5z', PAGE)}
      {closed('M4 16.2L3.5 19l2.9-.5z', INK)}
      {wave('M11.5 21c2-1.6 3.2-1.6 4.6-.6s2.9.8 4.4-.6')}
    </>,
  ),
  'ink.highlighter': own(
    'Highlighter',
    <>
      {closed('M10 3h6.5v8l-1.8 3.5h-3L10 11z', PAGE)}
      {closed('M11.7 14.5h3v2l-3 1.8z', ORANGE)}
      <path d="M4 21h16" stroke={ORANGE} strokeWidth={2.6} />
    </>,
  ),
  'ink.eraserStroke': own(
    'EraserStroke',
    <>
      {closed('M3.5 14.5L12 6l6 6-6.5 6.5h-4z', PAGE)}
      {closed('M8.2 9.8L12 6l6 6-3.8 3.8z', SOFT)}
      {wave('M13.5 21c1.6-1.3 2.6-1.3 3.7-.5s2.3.6 3.6-.5')}
    </>,
  ),
  'ink.eraserPoint': own(
    'EraserPoint',
    <>
      {closed('M5.5 11L12 4.5l5 5-6.5 6.5h-2z', PAGE)}
      {closed('M9 7.5l3-3 5 5-3 3z', SOFT)}
      {wave('M3 20.5h5.5M15.5 20.5H21')}
      <circle cx="12" cy="20.5" r="1" fill={INK} stroke="none" />
    </>,
  ),
  'ink.eraserSegment': own(
    'EraserSegment',
    <>
      {closed('M5.5 11L12 4.5l5 5-6.5 6.5h-2z', PAGE)}
      {closed('M9 7.5l3-3 5 5-3 3z', SOFT)}
      {wave('M3 20.5h18')}
      <path d="M8.5 18v5M16 18v5" stroke={ORANGE} />
    </>,
  ),
  'ink.addPen': own(
    'AddPen',
    <>
      {closed('M12.5 4.5l4 4L8 17l-4.5 1 1-4.5z', PAGE)}
      {closed('M4 15.8L3.5 18l2.3-.5z', INK)}
      <path d="M17.5 13.5v7M14 17h7" stroke={BLUE} strokeWidth={2.4} />
    </>,
  ),
  'ink.ruler': own(
    'Ruler',
    <>
      {closed('M3.5 16.5l13-13 4 4-13 13z', PAGE)}
      <path d="M6.5 13.5l2 2M9 11l1.4 1.4M11.5 8.5l2 2M14 6l1.4 1.4" />
    </>,
  ),
  'ink.toMath': own(
    'ToMath',
    <>
      {wave('M3 7c1.4-3.4 3-3.4 4.2-1.2S10 7.6 11.6 4')}
      <path d="M14 5h5.5v4M17.5 7l2 2 2-2" />
      <path
        d="M5 13.5h13M8.5 13.5c0 3.4-.6 5.6-2 7M14.5 13.5v5.4c0 1.4 1.6 1.8 3 .8"
        strokeWidth={2}
      />
    </>,
  ),
  'ink.toText': own(
    'ToText',
    <>
      {wave('M3 7c1.4-3.4 3-3.4 4.2-1.2S10 7.6 11.6 4')}
      <path d="M14 5h5.5v4M17.5 7l2 2 2-2" />
      <path d="M6 21l4.5-9.5L15 21M7.7 17.6h5.6" strokeWidth={2} />
    </>,
  ),
  'ink.lasso': own(
    'Lasso',
    <>
      <path
        d="M7.5 16.2C4.6 15 3 13 3 10.6 3 6.7 7 4 12 4s9 2.7 9 6.6-4 6.6-9 6.6"
        strokeDasharray="2.6 2.4"
      />
      <circle cx="9" cy="17" r="1.8" fill={BLUE} stroke={BLUE} />
      <path d="M8 18.5c-.4 1.5-1.4 2.4-3 2.7" />
    </>,
  ),
  'ink.next': own(
    'Next',
    <>
      <path d="M3.5 5h11v10h-11z" strokeDasharray="2.2 2" />
      {wave('M5.8 11.5c1.2-2.6 2.2-2.6 3.1-.8s1.9 1.2 3-1.4')}
      <path d="M11.5 19h8.5M17 16l3 3-3 3" />
    </>,
  ),
  'ink.selectAll': own(
    'SelectAll',
    <>
      <path d="M3 3.5h18v17H3z" strokeDasharray="2.6 2.4" />
      {wave('M6 10c1.6-3 2.9-3 4.1-1s2.5 1.6 4-1.4 2.6-1.2 3.6 0')}
      {wave('M6 16.5c1.6-3 2.9-3 4.1-1s2.5 1.6 4-1.4 2.6-1.2 3.6 0', ORANGE)}
    </>,
  ),
  'ink.touch': own(
    'Touch',
    <>
      {wave('M3 7.5c1.8-3.4 3.4-3.6 5-1.4')}
      {closed(
        'M9.5 13V6.2a1.6 1.6 0 0 1 3.2 0V11l5.2 1.3c1.2.3 1.9 1.3 1.8 2.5l-.6 6.2h-7.4l-4.2-5.2c-1-1.3.6-2.9 2-1.8z',
        PAGE,
      )}
    </>,
  ),
  'ink.color': own(
    'Color',
    <>
      {closed('M12 3.5c3.4 4.2 5.5 7 5.5 10a5.5 5.5 0 0 1-11 0c0-3 2.1-5.8 5.5-10z', BLUE)}
      <path d="M12 16.3a2.8 2.8 0 0 0 2.8-2.8" stroke={PAGE} strokeWidth={1.4} />
    </>,
  ),
  'ink.toShape': own(
    'ToShape',
    <>
      {wave('M3 6.5c1.4-3.4 5-4 6.6-1.8s.4 5.6-2.4 6.1S2.4 9.4 3 6.5')}
      <path d="M12 8h7v5M16.5 10.5L19 13l2.5-2.5" />
      {closed('M3.5 14.5h9v6.5h-9z', PAGE)}
    </>,
  ),
  'ink.autoShape': own(
    'AutoShape',
    <>
      {closed('M4 9.5h10.5V20H4z', PAGE)}
      <path d="M12.5 12L18.5 6" strokeWidth={2.4} />
      <path d="M20 3v2.4M22.2 7h-2M16.4 3.2l.8 1.2M21.6 10.8l-1.2-.8" stroke={ORANGE} />
    </>,
  ),
  'ink.canvas': own(
    'Canvas',
    <>
      {closed('M3.5 5h17v14h-17z', PAGE)}
      <path d="M3.5 9V5h4M16.5 5h4v4M20.5 15v4h-4M7.5 19h-4v-4" stroke={BLUE} strokeWidth={2.4} />
      {wave('M7 13.5c1.4-3 2.7-3 3.8-1s2.6 1.8 4.2-1.6', ORANGE)}
    </>,
  ),
  'ink.replay': own(
    'Replay',
    <>
      {wave('M3 17.5c1.8-3.6 3.4-3.6 4.8-1.2s3 2 4.8-1.8')}
      {closed('M11 4l9 5-9 5z', PAGE)}
      <path d="M3 21h18" stroke={SOFT} strokeWidth={2} />
      <path d="M3 21h8" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'ink.ruler': own(
    'Ruler',
    <>
      {closed('M2.5 15.5L15.5 2.5l6 6-13 13z', PAGE)}
      <path d="M6 12l2 2M9 9l3 3M12 6l2 2" stroke={BLUE} />
      {wave('M14 21c1.6-2.6 3-2.6 4-1.2s2 1 3.4-.6', ORANGE)}
    </>,
  ),
  'ink.hide': own(
    'Hide',
    <>
      {closed('M4 3.5h16v17H4z', PAGE)}
      {wave('M7 13c1.4-3.4 2.8-3.4 4-1.2s2.8 1.8 4.4-2')}
      <path d="M5.5 19L18.5 5" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'ink.delete': own(
    'Delete',
    <>
      {wave('M3 9c1.6-4 3.2-4 4.6-1.4s3.2 2.2 5-2.2')}
      <path d="M13.5 13.5l7 7M20.5 13.5l-7 7" stroke={ORANGE} strokeWidth={2.2} />
    </>,
  ),
};
