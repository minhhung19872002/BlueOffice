// BlueSlide's own full-colour ribbon icons, merged into COLOR_ICONS (color.tsx has the drawing
// rules: own geometric shapes on a 24×24 grid, a white object with a dark outline and solid
// blue / green / orange accents). Names starting with `slide.` that are not command ids are used
// through `RibbonItem.iconName`, for commands other apps also have (their look stays theirs).
import type { ReactNode } from 'react';
import type { IconDrawingProps, IconSpec } from './types';

const PAGE = 'var(--bo-ic-page)';
const INK = 'var(--bo-ic-ink)';
const BLUE = 'var(--bo-ic-blue)';
const GREEN = 'var(--bo-ic-green)';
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
  Drawing.displayName = `ColorSlide${label}`;
  return { svg: Drawing, source: 'bluestar' };
}

/** A filled shape without an outline of another colour. */
const solid = (d: string, c: string) => <path d={d} fill={c} stroke={c} />;
const line = (d: string, c: string = INK, w = 1.5) => <path d={d} stroke={c} strokeWidth={w} />;
/** The slide: a landscape sheet (x 2.5–21.5, y 5–19). */
const slide = <rect x="2.5" y="5" width="19" height="14" rx="1" fill={PAGE} />;
/** A round badge at the bottom right corner. */
const badge = (c: string, mark: string) => (
  <>
    <circle cx="18" cy="17.5" r="4.5" fill={c} stroke={c} />
    <path d={mark} stroke={PAGE} strokeWidth={1.6} />
  </>
);
const PLUS = 'M18 15.3v4.4M15.8 17.5h4.4';
/** A projection screen on a stand. */
const screen = (
  <>
    <rect x="3" y="3.5" width="18" height="12" rx="0.5" fill={PAGE} />
    <path d="M2 3.5h20M12 15.5v3M8 21l4-2.5 4 2.5" />
  </>
);
/** The moving object of an animation: a rounded tile with a star cut into it. */
const STAR = 'M12 5l2 4.4 4.8.5-3.6 3.2 1 4.7-4.2-2.4-4.2 2.4 1-4.7-3.6-3.2 4.8-.5z';
const star = (c: string) => solid(STAR, c);

const pasted = (sheet: ReactNode) => (
  <>
    <rect x="3.5" y="4" width="12" height="16.5" rx="1.5" fill={ORANGE} stroke={ORANGE} />
    <path d="M7 4V3a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v1h1v2.5H6V4z" fill={PAGE} />
    <path d="M10 9.5h10.5v12H10z" fill={PAGE} />
    {sheet}
  </>
);

export const SLIDE_COLOR_ICONS: Record<string, IconSpec> = {
  // Home
  'slide.new': own(
    'New',
    <>
      {slide}
      {line('M6 9h8M6 12.5h5', SOFT)}
      {badge(GREEN, PLUS)}
    </>,
  ),
  'slide.layout': own(
    'Layout',
    <>
      {slide}
      {solid('M5 7.5h14v2.5H5z', BLUE)}
      <path d="M5 13h6v3.5H5zM13.5 13H19v3.5h-5.5z" />
    </>,
  ),
  'slide.newMaster': own(
    'NewMaster',
    <>
      <rect x="7" y="4" width="14.5" height="11" rx="1" fill={PAGE} />
      <rect x="4" y="8" width="15" height="12" rx="1" fill={PAGE} />
      {line('M7.5 12h8M7.5 15.5h8', SOFT)}
      {solid('M6 1.5l1.1 3.4L10.5 6 7.1 7.1 6 10.5 4.9 7.1 1.5 6l3.4-1.1z', ORANGE)}
    </>,
  ),
  'slide.newLayout': own(
    'NewLayout',
    <>
      <rect x="4" y="6.5" width="17.5" height="13" rx="1" fill={PAGE} />
      {solid('M11.5 9h7v1.5h-7z', BLUE)}
      <path d="M7 13h5v4H7zM14 13h5v4h-5z" />
      {solid('M6 1.5l1.1 3.4L10.5 6 7.1 7.1 6 10.5 4.9 7.1 1.5 6l3.4-1.1z', ORANGE)}
    </>,
  ),
  'slide.masterDelete': own(
    'MasterDelete',
    <>
      {slide}
      {line('M6 9h8', SOFT)}
      {line('M14.5 14l6 6M20.5 14l-6 6', '#c42b1c', 2.2)}
    </>,
  ),
  'slide.masterRename': own(
    'MasterRename',
    <>
      {slide}
      {line('M6 9h12', SOFT)}
      {solid('M12 20.5l.8-3.2 6.7-6.7 2.4 2.4-6.7 6.7z', ORANGE)}
    </>,
  ),
  'slide.masterPreserve': own(
    'MasterPreserve',
    <>
      {slide}
      {line('M6 9h8', SOFT)}
      {solid('M15 11.5h5.5l-1 3 1.5 2h-6.5l1.5-2z', BLUE)}
      {line('M17.7 16.5v5', BLUE, 1.8)}
    </>,
  ),
  'slide.masterClose': own(
    'MasterClose',
    <>
      {solid(
        'M4.5 3.5h15a1 1 0 0 1 1 1v15a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1v-15a1 1 0 0 1 1-1z',
        ORANGE,
      )}
      {line('M8 8l8 8M16 8l-8 8', PAGE, 2.2)}
    </>,
  ),
  'slide.ph.content': own(
    'PlaceholderContent',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      <path d="M7 8.5h4v3H7zM13 8.5h4v3h-4zM7 13.5h4v3H7zM13 13.5h4v3h-4z" />
    </>,
  ),
  'slide.ph.text': own(
    'PlaceholderText',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      {line('M8 9V7.5h8V9M12 7.5v9M10.5 16.5h3', INK, 1.6)}
    </>,
  ),
  'slide.ph.picture': own(
    'PlaceholderPicture',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      {solid('M5.5 17l4.5-6 3 4 2-2.5 3.5 4.5z', GREEN)}
      <circle cx="16" cy="8.5" r="1.5" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'slide.ph.chart': own(
    'PlaceholderChart',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      {solid('M7 12h2.5v5H7z', BLUE)}
      {solid('M10.8 8h2.5v9h-2.5z', ORANGE)}
      {solid('M14.6 10h2.5v7h-2.5z', GREEN)}
    </>,
  ),
  'slide.ph.table': own(
    'PlaceholderTable',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      {solid('M6 7.5h12v3H6z', BLUE)}
      <path d="M6 10.5h12v6H6zM10 10.5v6M14 10.5v6M6 13.5h12" />
    </>,
  ),
  'slide.ph.diagram': own(
    'PlaceholderDiagram',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      {solid('M6 9h7l3 3-3 3H6l3-3z', GREEN)}
      {line('M15 9l3 3-3 3', GREEN, 1.6)}
    </>,
  ),
  'slide.ph.media': own(
    'PlaceholderMedia',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      {solid('M9.5 8v8l7-4z', BLUE)}
    </>,
  ),
  'slide.ph.onlineImage': own(
    'PlaceholderOnlineImage',
    <>
      <rect x="3" y="4.5" width="18" height="15" fill={PAGE} strokeDasharray="2 1.6" />
      <circle cx="12" cy="12" r="5" />
      {line('M7 12h10M12 7c-3 3-3 7 0 10M12 7c3 3 3 7 0 10', BLUE, 1.2)}
    </>,
  ),
  'slide.reset': own(
    'Reset',
    <>
      <rect x="6" y="5" width="15.5" height="12" rx="1" fill={PAGE} />
      {line('M10.5 9h8M13.5 12.5h5', SOFT)}
      {line('M9 21a6 6 0 1 0-5-8.8', BLUE, 2)}
      {solid('M2.5 8.5v5h5z', BLUE)}
    </>,
  ),
  'slide.section': own(
    'Section',
    <>
      {solid('M3 3.5h8l2 2-2 2H3z', ORANGE)}
      <rect x="6" y="10" width="15" height="4" fill={PAGE} />
      <rect x="6" y="16.5" width="15" height="4" fill={PAGE} />
    </>,
  ),
  // The font buttons are heavier than the line icons, so they still read when disabled.
  'slide.bold': own(
    'Bold',
    line('M8 5h4.6a3.2 3.2 0 010 6.6H8zM8 11.6h5.6a3.6 3.6 0 010 7.4H8z', INK, 3),
  ),
  'slide.italic': own('Italic', line('M14.6 5L9.4 19M11.6 5h6M6.4 19h6', INK, 2.2)),
  'slide.underline': own(
    'Underline',
    <>
      {line('M7.5 3.8v7.4a4.5 4.5 0 009 0V3.8', INK, 2.6)}
      {line('M6 20.5h12', INK, 1.8)}
    </>,
  ),
  'slide.strike': own(
    'Strike',
    <>
      {line('M16.4 7c-1.2-3-8.6-3.2-8.6 1 0 4.4 9 3 9 7.6 0 4.4-8 4.4-9.6.6', INK, 2.3)}
      {line('M3.5 12h17', INK, 1.7)}
    </>,
  ),
  'slide.shadow': own(
    'Shadow',
    <>
      {line('M18.5 8.2c-1-2-7.5-2.5-7.5 1.3s8 2.5 8 6.5-7.5 4-9 1.3', SOFT, 2.6)}
      {line('M16 6.2c-1-2-7.5-2.5-7.5 1.3s8 2.5 8 6.5-7.5 4-9 1.3', INK, 2.2)}
    </>,
  ),
  'slide.charSpacing': own(
    'CharSpacing',
    <>
      {line('M2.5 13.5L6.5 4l4 9.5M4 10.5h5M12.5 4l4 9.5 4-9.5', INK, 1.8)}
      {line('M3 19h18M5.5 16.5L3 19l2.5 2.5M18.5 16.5L21 19l-2.5 2.5', BLUE, 1.7)}
    </>,
  ),
  // Paste ▾: a clipboard board and the sheet in front of it.
  'slide.paste.theme': own('PasteTheme', pasted(solid('M12.5 17h5.5v2h-5.5z', BLUE))),
  'slide.paste.keep': own('PasteKeep', pasted(line('M12.5 19l5-5.5', ORANGE, 2.4))),
  'slide.paste.picture': own(
    'PastePicture',
    pasted(solid('M12 19.5l2.3-3 1.7 1.6 1-1 1.8 2.4z', GREEN)),
  ),
  'slide.paste.text': own(
    'PasteText',
    pasted(line('M12.5 19.5l2.8-7 2.8 7M13.6 17h3.4', INK, 1.6)),
  ),
  'review.language': own(
    'Language',
    <>
      <circle cx="9.5" cy="9.5" r="7" fill={PAGE} />
      {line('M2.5 9.5h14M9.5 2.5c-5 4.5-5 9.5 0 14M9.5 2.5c5 4.5 5 9.5 0 14', SOFT)}
      {line('M12 21.5l4.7-11 4.8 11M13.6 18h6.3', BLUE, 2)}
    </>,
  ),
  'slide.columns': own(
    'Columns',
    <>
      {line('M3 5h7M3 9.5h7M3 14h7M3 18.5h7')}
      {line('M14 5h7M14 9.5h7M14 14h7M14 18.5h7', BLUE)}
    </>,
  ),
  'slide.textDirection': own(
    'TextDirection',
    <>
      {line('M4 3.5v17M8 3.5v17')}
      {line('M12.5 11L16 3.5l3.5 7.5M13.7 8.5h4.6')}
      {line('M16 14v6.5M13.5 18l2.5 2.5 2.5-2.5', BLUE, 1.8)}
    </>,
  ),
  'slide.anchor': own(
    'Anchor',
    <>
      <rect x="3" y="3" width="18" height="18" strokeDasharray="2 1.8" fill={PAGE} />
      {line('M7 12h10')}
      {line('M12 5v4M10.3 7.5L12 9.2l1.7-1.7M12 19v-4M10.3 16.5l1.7-1.7 1.7 1.7', BLUE)}
    </>,
  ),
  'slide.arrange': own(
    'Arrange',
    <>
      {solid('M3 3h9v9H3z', ORANGE)}
      <path d="M8 8h9v9H8z" fill={PAGE} />
      {solid('M13 13h8v8h-8z', BLUE)}
    </>,
  ),
  'slide.quickStyles': own(
    'QuickStyles',
    <>
      <rect x="2.5" y="4" width="16" height="11" rx="3" fill={BLUE} stroke={BLUE} />
      {line('M7 9.5h7', PAGE, 1.8)}
      <path d="M11.5 17.5l7.2-7.2 2.5 2.5-7.2 7.2z" fill={PAGE} />
      {solid('M11.5 17.5l2.5 2.5c-1 1.6-3 1.8-4.8 1.3 1.3-.7 1-2.5 2.3-3.8z', ORANGE)}
    </>,
  ),
  'slide.fill': own(
    'Fill',
    <>
      <path d="M4 11.5L11 4.5l7 7-7 7z" fill={PAGE} />
      {solid('M5.5 12h12l-6.5 6z', BLUE)}
      {line('M4 11.5L11 4.5l7 7-7 7zM9 2.5l4 4')}
      {solid('M20.5 15.5c1 1.7 1.2 2.4 1 3a1.2 1.2 0 0 1-2 0c-.2-.6 0-1.3 1-3z', BLUE)}
    </>,
  ),
  'slide.outline': own(
    'Outline',
    <>
      {line('M12 4.5H4v15h15V12', BLUE, 2.2)}
      <path d="M10 11.5L18.5 3l2.5 2.5-8.5 8.5-3.3.8z" fill={PAGE} />
      {solid('M10 11.5l2.5 2.5-3.3.8z', ORANGE)}
    </>,
  ),
  'slide.effects': own(
    'Effects',
    <>
      {solid('M7 8h14v13H7z', SOFT)}
      <rect x="3" y="4" width="14" height="13" rx="1" fill={PAGE} />
      {solid('M10 6.5l1.2 2.8 2.8 1.2-2.8 1.2L10 14.5l-1.2-2.8L6 10.5l2.8-1.2z', ORANGE)}
    </>,
  ),
  'slide.select': own('Select', solid('M6 3l12 10.5-5.5.7-3 5.3z', BLUE)),
  // Right-click menus
  'slide.editText': own(
    'EditText',
    <>
      <rect x="2.5" y="5" width="19" height="14" rx="1" fill={PAGE} />
      {line('M6 15.5l2.8-7 2.8 7M7 13.2h3.6', BLUE, 1.7)}
      {line('M16.5 7.5v9M14.8 7.5h3.4M14.8 16.5h3.4')}
    </>,
  ),
  'slide.editPoints': own(
    'EditPoints',
    <>
      {line('M4.5 18.5L8 6l11.5 4.5L15.5 19z')}
      {solid('M6.3 4.3h3.4v3.4H6.3zM17.8 8.8h3.4v3.4h-3.4z', BLUE)}
      {solid('M2.8 16.8h3.4v3.4H2.8zM13.8 17.3h3.4v3.4h-3.4z', BLUE)}
    </>,
  ),
  'slide.sizePosition': own(
    'SizePosition',
    <>
      <rect x="9.5" y="3.5" width="11.5" height="11" rx="1" fill={PAGE} />
      {line('M5 3.5v11M3 5.5l2-2 2 2M3 12.5l2 2 2-2', BLUE, 1.6)}
      {line('M9.5 19H21M11.5 17l-2 2 2 2M19 17l2 2-2 2', ORANGE, 1.6)}
    </>,
  ),
  'slide.formatObject': own(
    'FormatObject',
    <>
      <rect x="2.5" y="3.5" width="13" height="11" rx="1" fill={SOFT} />
      {line('M20.5 5.5L13 15', INK, 2.4)}
      {solid('M12.6 14.2c-2.6.2-2.6 3.4-5.1 4.8 2.7 1.6 7 .8 7.3-2.6z', BLUE)}
    </>,
  ),
  'slide.chartTemplate': own(
    'ChartTemplate',
    <>
      {solid('M3 12h3.5v8H3z', BLUE)}
      {solid('M8 5h3.5v15H8z', ORANGE)}
      <path d="M13 11h7l1.5 1.5V20.5H13z" fill={PAGE} />
      {solid('M15 11h3.5v3H15zM15.2 17h4v3.5h-4z', GREEN)}
    </>,
  ),
  'slide.toDiagram': own(
    'ToDiagram',
    <>
      {line('M2.5 4h8M2.5 7.5h8M2.5 11h5')}
      {solid('M13 9h8v4h-8z', GREEN)}
      {solid('M13 16.5h8v4h-8z', BLUE)}
      {line('M4.5 14.5v4H9M7.2 16.5l2 2-2 2', ORANGE, 1.7)}
    </>,
  ),
  // Insert
  'slide.wordArt': own(
    'WordArt',
    <>
      {line('M6.5 20.5L15.5 4l3.5 16.5', SOFT, 4.4)}
      {line('M4.5 19L13.5 3.5 17 19M8 13.5h7.5', BLUE, 2.8)}
    </>,
  ),
  'slide.screenshot': own(
    'Screenshot',
    <>
      <rect x="2.5" y="3" width="17" height="12.5" strokeDasharray="2 1.8" fill={PAGE} />
      <path d="M7 12.5h2.2l1.2-2h4.2l1.2 2H18v8H7z" fill={INK} />
      <circle cx="12.5" cy="16.3" r="2.2" fill={PAGE} />
      {line('M21 5.5v5M18.5 8h5', GREEN, 2)}
    </>,
  ),
  'slide.screenRecording': own(
    'ScreenRecording',
    <>
      <rect x="2.5" y="3" width="17" height="12.5" strokeDasharray="2 1.8" fill={PAGE} />
      <path d="M4.5 12h9.5v7.5H4.5zM14 15l4-2.2v6L14 16.6z" fill={BLUE} stroke={BLUE} />
      <circle cx="7.2" cy="14.7" r="1" fill={PAGE} stroke={PAGE} />
      {line('M21 5.5v5M18.5 8h5', GREEN, 2)}
    </>,
  ),
  'slide.video': own(
    'Video',
    <>
      <rect x="2.5" y="4" width="19" height="16" fill={PAGE} />
      {line('M7 4v16M17 4v16')}
      {line('M4.7 7.5v0M4.7 12v0M4.7 16.5v0M19.3 7.5v0M19.3 12v0M19.3 16.5v0', INK, 2)}
      {solid('M10 9v6l4.5-3z', BLUE)}
    </>,
  ),
  'slide.audio': own(
    'Audio',
    <>
      <path d="M3 9.5h4L12.5 5v14L7 14.5H3z" fill={PAGE} />
      {line('M15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8.3 8.3 0 0 1 0 11', BLUE, 1.9)}
    </>,
  ),
  'insert.photoAlbum': own(
    'PhotoAlbum',
    <>
      <rect x="6" y="3" width="15.5" height="13" rx="1" fill={SOFT} />
      <rect x="2.5" y="7" width="15.5" height="13" rx="1" fill={PAGE} />
      {solid('M4 18.5l4-5 3 3 2-2 3.5 4z', GREEN)}
      <circle cx="13.5" cy="10.5" r="1.3" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'insert.model3d': own(
    'Model3d',
    <>
      <path d="M12 2.5l8.5 4.7v9.6L12 21.5l-8.5-4.7V7.2z" fill={PAGE} />
      {solid('M12 12l8.5-4.8v9.6L12 21.5z', BLUE)}
      {line('M3.5 7.2L12 12l8.5-4.8M12 12v9.5')}
    </>,
  ),
  'slide.zoom': own(
    'Zoom',
    <>
      {slide}
      {solid('M5 8h6v4H5z', BLUE)}
      <circle cx="15" cy="13.5" r="4" fill={PAGE} />
      {line('M18 16.5l3.5 4', ORANGE, 2.6)}
    </>,
  ),
  'insert.action': own(
    'Action',
    <>
      <rect x="2.5" y="4" width="16" height="11" rx="2" fill={PAGE} />
      {line('M6 9.5h8M11.5 7l2.5 2.5-2.5 2.5', BLUE, 1.8)}
      {solid('M13 12.5l8 3-3.5 1.5-1.5 3.5z', ORANGE)}
    </>,
  ),
  'slide.headerFooter': own(
    'HeaderFooter',
    <>
      <rect x="4" y="2.5" width="16" height="19" rx="1" fill={PAGE} />
      {solid('M6.5 5h11v3h-11zM6.5 16h11v3h-11z', ORANGE)}
      {line('M7 12h10', SOFT)}
    </>,
  ),
  'slide.date': own(
    'Date',
    <>
      <rect x="3" y="4.5" width="18" height="16" rx="1" fill={PAGE} />
      {solid('M3.5 5h17v3.5h-17z', BLUE)}
      {line('M7.5 2.5v3M16.5 2.5v3')}
      {solid('M7 12h2v2H7zM11 12h2v2h-2zM15 12h2v2h-2zM7 16h2v2H7z', INK)}
    </>,
  ),
  'slide.number': own(
    'Number',
    <>
      {slide}
      {line('M10.5 8l-1.2 8M14.7 8l-1.2 8M8 10.7h8.3M7.5 13.5h8.3', BLUE, 1.7)}
    </>,
  ),
  'slide.object': own(
    'Object',
    <>
      <rect x="8" y="3" width="13" height="11" rx="1" fill={PAGE} />
      {solid('M8.5 3.5h12v2.5h-12z', BLUE)}
      <rect x="3" y="10" width="11" height="11" rx="1" fill={PAGE} />
      {line('M3 14h11M3 17.5h11M7 10v11', GREEN)}
    </>,
  ),
  'insert.media': own(
    'Media',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1.5" fill={PAGE} />
      {solid('M3.5 5h3v14h-3zM17.5 5h3v14h-3z', SOFT)}
      {solid('M10 8.5v7l5.5-3.5z', BLUE)}
    </>,
  ),
  // Design
  'slide.themes': own(
    'Themes',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1.5" fill={PAGE} />
      {line('M5.5 13L8.5 6.5h.6l3 6.5M6.6 10.8h4.4', INK, 1.7)}
      {solid('M3.3 15.5h5.9v3.8H3.3z', BLUE)}
      {solid('M9.2 15.5h5.7v3.8H9.2z', ORANGE)}
      {solid('M14.9 15.5h5.8v3.8h-5.8z', GREEN)}
    </>,
  ),
  'slide.variants': own(
    'Variants',
    <>
      <rect x="2.5" y="4" width="13" height="10" rx="1" fill={PAGE} />
      <rect x="8.5" y="10" width="13" height="10" rx="1" fill={INK} stroke={INK} />
      {solid('M10.5 16h2.5v2h-2.5z', BLUE)}
      {solid('M14 16h2.5v2h-2.5z', ORANGE)}
      {solid('M17.5 16h2.5v2h-2.5z', GREEN)}
    </>,
  ),
  'slide.themeColors': own(
    'ThemeColors',
    <>
      {solid('M3 3h8.5v8.5H3z', BLUE)}
      {solid('M12.5 3H21v8.5h-8.5z', ORANGE)}
      {solid('M3 12.5h8.5V21H3z', GREEN)}
      {solid('M12.5 12.5H21V21h-8.5z', SOFT)}
    </>,
  ),
  'slide.themeFonts': own(
    'ThemeFonts',
    <>
      {line('M2.5 19L8 5h1l5.5 14M4.5 14h8', INK, 2)}
      <circle cx="18" cy="15.5" r="3.3" stroke={BLUE} strokeWidth={1.9} />
      {line('M21.3 12v7', BLUE, 1.9)}
    </>,
  ),
  'slide.themeEffects': own(
    'ThemeEffects',
    <>
      {solid('M5.5 9.5h11v11h-11z', SOFT)}
      <rect x="3" y="7" width="11" height="11" rx="1" fill={BLUE} stroke={BLUE} />
      <circle cx="16" cy="8" r="5" fill={ORANGE} stroke={ORANGE} />
      {line('M13.7 7.2a2.6 2.6 0 0 1 2-1.8', PAGE, 1.5)}
    </>,
  ),
  'slide.background': own(
    'Background',
    <>
      {slide}
      {solid('M3 15.5L12 5.5h9V18.5H3z', SOFT)}
      {solid('M3 18.5L16 5.5h5V18.5z', BLUE)}
      <rect x="2.5" y="5" width="19" height="14" rx="1" />
    </>,
  ),
  'design.size.standard': own(
    'Standard',
    <>
      <rect x="4" y="5" width="16" height="12.5" rx="1" fill={PAGE} />
      {line('M7 9h10M7 12h7', BLUE)}
    </>,
  ),
  'design.size.widescreen': own(
    'Widescreen',
    <>
      <rect x="2" y="6" width="20" height="11.3" rx="1" fill={PAGE} />
      {line('M5 10h14M5 13h9', BLUE)}
    </>,
  ),
  'design.slideSize': own(
    'Size',
    <>
      <rect x="7" y="8" width="14.5" height="11" rx="1" fill={PAGE} />
      {line('M7 4h14.5M9 2.3L7 4l2 1.7M19.5 2.3l2 1.7-2 1.7', BLUE)}
      {line('M3.5 8v11M1.8 10l1.7-2 1.7 2M1.8 17l1.7 2 1.7-2', BLUE)}
    </>,
  ),
  'design.ideas': own(
    'Ideas',
    <>
      {slide}
      {line('M5.5 9h6M5.5 12h4', SOFT)}
      {solid('M16 7l1.7 4.3L22 13l-4.3 1.7L16 19l-1.7-4.3L10 13l4.3-1.7z', ORANGE)}
    </>,
  ),
  // Transitions
  'transition.none': own('TransitionNone', slide),
  'transition.morph': own(
    'TransitionMorph',
    <>
      {slide}
      <circle cx="7.5" cy="12" r="2.8" fill={SOFT} stroke={SOFT} />
      {line('M11 12h2.5', BLUE)}
      {solid('M15 9.5h4.5v5H15z', BLUE)}
    </>,
  ),
  'transition.fade': own(
    'TransitionFade',
    <>
      <rect x="2.5" y="4" width="14" height="11" rx="1" fill={PAGE} />
      <rect x="7.5" y="9" width="14" height="11" rx="1" fill={BLUE} fillOpacity={0.55} />
    </>,
  ),
  'transition.push': own(
    'TransitionPush',
    <>
      {slide}
      {solid('M3.2 12.5h17.6v5.8H3.2z', BLUE)}
      {line('M12 16.5V7.5M9 10.3l3-3 3 3', ORANGE, 2)}
    </>,
  ),
  'transition.wipe': own(
    'TransitionWipe',
    <>
      {slide}
      {solid('M12.5 5.7h8.3v12.6h-8.3z', BLUE)}
      {line('M10.5 12H5.5M8 9.5L5.5 12 8 14.5', ORANGE, 2)}
    </>,
  ),
  'transition.cut': own(
    'TransitionCut',
    <>
      <rect x="7" y="8" width="14.5" height="11.5" rx="1" fill={PAGE} />
      {solid('M2.5 4.5h14.5v11h-14.5z', BLUE)}
    </>,
  ),
  'transition.randomBar': own(
    'TransitionRandomBar',
    <>
      {slide}
      {solid(
        'M4 5.7h1.6v12.6H4zM7.5 5.7h.6v12.6h-.6zM10 5.7h2.6v12.6H10zM15 5.7h.8v12.6H15z',
        BLUE,
      )}
      {solid('M17.6 5.7h2v12.6h-2z', BLUE)}
    </>,
  ),
  'transition.split': own(
    'TransitionSplit',
    <>
      {slide}
      {solid('M9.5 5.7h5v12.6h-5z', BLUE)}
      {line('M7.5 12H4.8M6 10.3L4.5 12 6 13.7M16.5 12h2.7M18 10.3l1.5 1.7-1.5 1.7', ORANGE)}
    </>,
  ),
  'transition.reveal': own(
    'TransitionReveal',
    <>
      <rect x="6" y="7" width="15.5" height="12.5" rx="1" fill={BLUE} stroke={BLUE} />
      <path d="M2.5 4h13l-2 11.5h-11z" fill={PAGE} />
    </>,
  ),
  'transition.cover': own(
    'TransitionCover',
    <>
      {slide}
      <rect x="9" y="8" width="13" height="12" rx="1" fill={BLUE} stroke={BLUE} />
      {line('M19 14h-6M15.5 11.5L13 14l2.5 2.5', PAGE, 1.8)}
    </>,
  ),
  'slide.transition': own(
    'Transition',
    <>
      {slide}
      {solid('M3.2 18.3L12 5.7h8.8v12.6z', BLUE)}
    </>,
  ),
  'slide.effectOptions': own(
    'EffectOptions',
    <>
      {slide}
      {line('M12 7.5v9M7.5 12h9', BLUE, 1.8)}
      {line('M10.5 8.8L12 7.3l1.5 1.5M10.5 15.2l1.5 1.5 1.5-1.5', BLUE)}
      {line('M8.8 10.5L7.3 12l1.5 1.5M15.2 10.5l1.5 1.5-1.5 1.5', BLUE)}
    </>,
  ),
  'transition.applyAll': own(
    'ApplyAll',
    <>
      <rect x="6.5" y="3" width="15" height="10" rx="1" fill={PAGE} />
      <rect x="2.5" y="7" width="15" height="10" rx="1" fill={PAGE} />
      {line('M9 20h9M15.5 17.5L18 20l-2.5 2.5', BLUE, 1.9)}
    </>,
  ),
  'media.play': own('MediaPlay', solid('M6.5 4v16L19 12z', GREEN)),
  'media.trim': own(
    'MediaTrim',
    <>
      {line('M3 4.5h18M6 3v3M10 3v3M14 3v3M18 3v3', INK)}
      {solid('M2.5 7.5h5L5 11zM16.5 7.5h5L19 11z', ORANGE)}
      {solid('M7 13.5h3l4-3v11l-4-3H7z', INK)}
      {line('M16.5 13a4 4 0 0 1 0 6', BLUE, 1.8)}
    </>,
  ),
  'media.bookmarks': own(
    'MediaBookmarks',
    <>
      <rect x="2.5" y="8" width="19" height="11" rx="1" fill={PAGE} />
      {line('M5 16h14')}
      {solid('M9.5 3.5h5v10L12 11.2l-2.5 2.3z', GREEN)}
    </>,
  ),
  'media.bookmarkRemove': own(
    'MediaBookmarkRemove',
    <>
      <rect x="2.5" y="8" width="19" height="11" rx="1" fill={PAGE} />
      {line('M5 16h14')}
      {solid('M7.5 3.5h5v10L10 11.2l-2.5 2.3z', INK)}
      {line('M15.5 3l5 5M20.5 3l-5 5', ORANGE, 2)}
    </>,
  ),
  'media.volume': own(
    'MediaVolume',
    <>
      {solid('M2.5 9.5h3.5l5-4.5v14l-5-4.5H2.5z', INK)}
      {solid('M14 15h1.8v4H14zM17 11.5h1.8V19H17zM20 8h1.8v11H20z', GREEN)}
    </>,
  ),
  'media.noStyle': own(
    'MediaNoStyle',
    <>
      {solid('M8 10h3.5l5-4.5v14l-5-4.5H8z', INK)}
      {line('M3 3.5v4.5h4.5M3 8c1.5-3 4-4.5 7-4', BLUE, 1.9)}
    </>,
  ),
  'media.background': own(
    'MediaBackground',
    <>
      {solid('M2.5 9.5H6l5-4.5v14l-5-4.5H2.5z', INK)}
      {line('M15.5 17.5V8.5l5-1.5v9', BLUE, 1.8)}
      {solid('M13 17.5a1.6 1.6 0 1 0 2.5 0zM18 16a1.6 1.6 0 1 0 2.5 0z', BLUE)}
    </>,
  ),
  'media.captions': own(
    'MediaCaptions',
    <>
      <rect x="2.5" y="5" width="19" height="14" rx="1.5" fill={PAGE} />
      {line('M5.5 12.5h5M13 12.5h5.5M5.5 15.8h8M16 15.8h2.5', BLUE, 1.7)}
    </>,
  ),
  'media.save': own(
    'MediaSave',
    <>
      {solid('M2.5 8H6l5-4.5v13L6 12H2.5z', INK)}
      <path d="M11 11h9l1.5 1.5v9H11z" fill={PAGE} />
      {solid('M13.5 11h5v3h-5zM13 17h6.5v4.5H13z', BLUE)}
    </>,
  ),
  'media.posterFrame': own(
    'MediaPosterFrame',
    <>
      <rect x="2.5" y="4" width="19" height="16" fill={PAGE} />
      {line('M5.5 4v16M18.5 4v16')}
      {solid('M7 17l3.5-5 2.7 3.2 1.6-1.6L17 17z', GREEN)}
    </>,
  ),
  'smartart.addAfter': own(
    'SmartAddAfter',
    <>
      <rect x="4" y="8" width="17" height="13" fill={PAGE} />
      {line('M5.5 2v7M2 5.5h7', GREEN, 2)}
    </>,
  ),
  'smartart.addBefore': own(
    'SmartAddBefore',
    <>
      <rect x="10" y="9" width="11.5" height="11" fill={BLUE} stroke={BLUE} />
      <rect x="2.5" y="9" width="6" height="11" fill={PAGE} />
      {line('M5.5 1.5v5.5M2.7 4.2h5.6', GREEN, 2)}
    </>,
  ),
  'smartart.addAbove': own(
    'SmartAddAbove',
    <>
      <rect x="6" y="14" width="13" height="7" fill={BLUE} stroke={BLUE} />
      <rect x="9" y="4" width="10" height="6" fill={PAGE} />
      {line('M4 2v6M1.2 5h5.6', GREEN, 2)}
    </>,
  ),
  'smartart.addBelow': own(
    'SmartAddBelow',
    <>
      <rect x="6" y="3" width="13" height="7" fill={BLUE} stroke={BLUE} />
      <rect x="9" y="14" width="10" height="6" fill={PAGE} />
      {line('M4 14v6M1.2 17h5.6', GREEN, 2)}
    </>,
  ),
  'smartart.addAssistant': own(
    'SmartAddAssistant',
    <>
      <rect x="9" y="2.5" width="12" height="7" fill={BLUE} stroke={BLUE} />
      {line('M15 9.5v7.5h-3')}
      <rect x="3" y="14" width="9" height="6.5" fill={PAGE} />
      {line('M4.5 5v6M1.6 8h5.8', GREEN, 2)}
    </>,
  ),
  'smartart.bullet': own(
    'SmartBullet',
    <>
      {line('M10 6h11M10 12h11M10 18h11')}
      {solid('M3 4.5h3v3H3zM3 10.5h3v3H3zM3 16.5h3v3H3z', BLUE)}
    </>,
  ),
  'smartart.textPane': own(
    'SmartTextPane',
    <>
      <rect x="2.5" y="4" width="19" height="16" fill={PAGE} />
      {solid('M2.5 4h19v3h-19z', BLUE)}
      {line('M9.5 7v13')}
      {line('M4.5 10.5h3M4.5 13.5h3M4.5 16.5h3', BLUE, 1.5)}
    </>,
  ),
  'smartart.branch': own('SmartBranch', line('M12 4v16M12 10H6M12 14h6M12 20H6', BLUE, 2)),
  'smartart.branch.standard': own(
    'SmartBranchStandard',
    line('M12 3v7M5 18v-8h14v8M12 10v8', BLUE, 2),
  ),
  'smartart.branch.both': own('SmartBranchBoth', line('M12 3v16M4 11h16M4 19h16', BLUE, 2)),
  'smartart.branch.left': own('SmartBranchLeft', line('M16 3v16M16 11H5M16 19H5', BLUE, 2)),
  'smartart.branch.right': own('SmartBranchRight', line('M8 3v16M8 11h11M8 19h11', BLUE, 2)),
  'smartart.promote': own('SmartPromote', line('M21 12H4M10 6l-6 6 6 6', BLUE, 2.2)),
  'smartart.demote': own('SmartDemote', line('M3 12h17M14 6l6 6-6 6', BLUE, 2.2)),
  'smartart.up': own('SmartUp', line('M12 21V4M6 10l6-6 6 6', BLUE, 2.2)),
  'smartart.down': own('SmartDown', line('M12 3v17M6 14l6 6 6-6', BLUE, 2.2)),
  'smartart.rtl': own(
    'SmartRtl',
    line('M3 8h17M15.5 3.5L20 8l-4.5 4.5M21 16H4M8.5 11.5L4 16l4.5 4.5', BLUE, 2),
  ),
  'smartart.colors': own(
    'SmartColors',
    <>
      <circle cx="12" cy="5.5" r="3" fill={ORANGE} stroke={ORANGE} />
      <circle cx="19" cy="11" r="3" fill={GREEN} stroke={GREEN} />
      <circle cx="16" cy="19" r="3" fill={BLUE} stroke={BLUE} />
      <circle cx="8" cy="19" r="3" fill={INK} stroke={INK} />
      <circle cx="5" cy="11" r="3" fill={PAGE} />
    </>,
  ),
  'smartart.reset': own(
    'SmartReset',
    <>
      {solid('M8 8h10l3.5 6L18 20H8l3-6z', GREEN)}
      {line('M2.5 4v5h5M2.5 9c1.5-4 5.5-6 10-5', BLUE, 2)}
    </>,
  ),
  'smartart.toShapes': own(
    'SmartToShapes',
    <>
      {solid('M3 3h11l3 4.5L14 12H3l2.5-4.5z', GREEN)}
      {line('M3 15v5h5M5.5 17.5L8 20l-2.5 2.5', BLUE, 1.9)}
      <rect x="11" y="14.5" width="5.5" height="6" fill={PAGE} />
      <circle cx="19.5" cy="17.5" r="2.8" fill={PAGE} />
    </>,
  ),
  'smartart.toText': own(
    'SmartToText',
    <>
      {solid('M3 3h11l3 4.5L14 12H3l2.5-4.5z', GREEN)}
      {line('M3 15v5h5M5.5 17.5L8 20l-2.5 2.5', BLUE, 1.9)}
      {line('M11 21l3.5-8 3.5 8M12.3 18.3h4.5', INK, 1.8)}
    </>,
  ),
  'slide.sound': own(
    'Sound',
    <>
      {solid('M3 9.5h4l5-4.5v14l-5-4.5H3z', INK)}
      {line('M15 9a4 4 0 0 1 0 6M17.5 6.5a8 8 0 0 1 0 11', BLUE, 1.8)}
    </>,
  ),
  'slide.clock': own(
    'Clock',
    <>
      <circle cx="12" cy="12" r="9" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      {line('M12 7v5l3.5 2.5')}
    </>,
  ),
  // Animations
  'anim.preview': own(
    'Preview',
    <>
      {slide}
      {solid('M9.5 8.5v7l6-3.5z', GREEN)}
    </>,
  ),
  'anim.none': own('AnimNone', <path d={STAR} fill={PAGE} strokeDasharray="2 1.8" />),
  'slide.entrance': own('Entrance', star(GREEN)),
  'slide.emphasis': own('Emphasis', star(ORANGE)),
  'slide.exit': own(
    'Exit',
    <>
      <path d={STAR} fill={SOFT} />
      {line('M6 20.5L18.5 4', ORANGE, 2)}
    </>,
  ),
  'slide.path': own(
    'Path',
    <>
      {line('M4 18c2-10 7-1 9-7s5-5 7-5', BLUE, 1.9)}
      <circle cx="4" cy="18.5" r="1.9" fill={GREEN} stroke={GREEN} />
      <circle cx="20" cy="6" r="1.9" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'anim.in.appear': own(
    'AnimAppear',
    <>
      <g transform="translate(3 3) scale(.75)">{star(GREEN)}</g>
      {line(
        'M12 1.8v2.4M4.5 4.8l1.7 1.7M19.5 4.8l-1.7 1.7M3.5 14.5l2.2-.8M20.5 14.5l-2.2-.8',
        GREEN,
      )}
      {line('M8 20.8l1-2M16 20.8l-1-2', GREEN)}
    </>,
  ),
  'anim.in.float': own(
    'AnimFloat',
    <>
      <g transform="translate(0 -3)">{star(GREEN)}</g>
      {line('M12 21.5V13M9 15.5l3-3 3 3', SOFT, 1.9)}
    </>,
  ),
  'anim.in.split': own(
    'AnimSplit',
    <>
      <path d={STAR} fill={GREEN} fillOpacity={0.35} stroke={GREEN} />
      {solid('M10.5 8.5L12 5l1.5 3.5v7L12 14.8l-1.5.7z', GREEN)}
    </>,
  ),
  'anim.in.fade': own(
    'AnimFade',
    <>
      <path d={STAR} fill={GREEN} fillOpacity={0.35} stroke={GREEN} />
      {solid('M12 5l2 4.4 4.8.5-3.6 3.2 1 4.7-4.2-2.4z', GREEN)}
    </>,
  ),
  'anim.in.flyIn': own(
    'AnimFlyIn',
    <>
      <g transform="translate(0 -3)">{star(GREEN)}</g>
      {line('M7 21v-4M12 22v-6M17 21v-4', SOFT, 1.9)}
    </>,
  ),
  'anim.in.wipe': own(
    'AnimWipe',
    <>
      {star(GREEN)}
      {line('M3 3.5v17', ORANGE, 1.9)}
    </>,
  ),
  'slide.addAnimation': own(
    'AddAnimation',
    <>
      <g transform="translate(-2 -2)">{star(ORANGE)}</g>
      {badge(GREEN, PLUS)}
    </>,
  ),
  'view.animationPane': own(
    'AnimationPane',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      {line('M12.5 4v16')}
      {solid('M14.5 7.5H20v2h-5.5z', GREEN)}
      {solid('M14.5 11.5H18v2h-3.5z', ORANGE)}
      {solid('M14.5 15.5H20v2h-5.5z', BLUE)}
    </>,
  ),
  'slide.trigger': own('Trigger', solid('M13.5 2.5L5 13.5h5.5L9 21.5l9-11.5h-6z', ORANGE)),
  'anim.moveEarlier': own('MoveEarlier', solid('M12 7l7 9H5z', BLUE)),
  'anim.moveLater': own('MoveLater', solid('M12 17l7-9H5z', BLUE)),
  // Slide show
  'show.fromStart': own(
    'FromStart',
    <>
      {screen}
      {solid('M9.5 6v7l6-3.5z', GREEN)}
    </>,
  ),
  'show.fromCurrent': own(
    'FromCurrent',
    <>
      {screen}
      {solid('M5.5 6h5v7h-5z', SOFT)}
      {solid('M13 6v7l5.5-3.5z', GREEN)}
    </>,
  ),
  'show.customShows': own(
    'CustomShows',
    <>
      {screen}
      {solid('M5.5 6h3v2.5h-3zM5.5 10.5h3V13h-3z', BLUE)}
      {line('M11 7.3h7.5M11 11.7h7.5')}
    </>,
  ),
  'show.setup': own(
    'Setup',
    <>
      {screen}
      {line('M6 7.5h12M6 11.5h12', SOFT)}
      {solid('M8 6h3v3H8zM13.5 10h3v3h-3z', BLUE)}
    </>,
  ),
  'slide.hide': own(
    'Hide',
    <>
      <rect x="2.5" y="5" width="19" height="14" rx="1" fill={PAGE} strokeDasharray="2 1.8" />
      {line('M4 20.5L20 3.5', ORANGE, 2)}
    </>,
  ),
  'show.rehearse': own(
    'Rehearse',
    <>
      {slide}
      <circle cx="16" cy="15" r="5.5" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      {line('M16 12v3l2 1.5')}
    </>,
  ),
  'show.recordFromCurrent': own(
    'Record',
    <>
      {slide}
      <circle cx="16.5" cy="15.5" r="5" fill={PAGE} stroke={ORANGE} />
      <circle cx="16.5" cy="15.5" r="2.8" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'show.presenter': own(
    'Presenter',
    <>
      <rect x="2.5" y="3.5" width="19" height="13" rx="1" fill={PAGE} />
      {solid('M5 6h8.5v6H5z', BLUE)}
      {line('M15.5 7H19M15.5 10H19M5 14.3h8.5', SOFT)}
      {line('M8 20.5h8M12 16.5v4')}
    </>,
  ),
  'show.audience': own(
    'Audience',
    <>
      <rect x="4" y="3" width="16" height="10" rx="0.5" fill={BLUE} stroke={BLUE} />
      {line('M4 21a3 3 0 0 1 6 0M14 21a3 3 0 0 1 6 0')}
      <circle cx="7" cy="16" r="1.6" fill={INK} />
      <circle cx="17" cy="16" r="1.6" fill={INK} />
    </>,
  ),
  'slide.monitor': own(
    'Monitor',
    <>
      <rect x="2.5" y="4" width="19" height="12.5" rx="1" fill={PAGE} />
      {solid('M5 6.5h14v7.5H5z', BLUE)}
      {line('M12 16.5v4M8 20.5h8')}
    </>,
  ),
  'slide.saveShow': own(
    'SaveShow',
    <>
      <path d="M8 2.5h9l4.5 4.5v14.5H8zM17 2.5V7h4.5" fill={PAGE} />
      {solid('M2.5 8h11v7h-11z', ORANGE)}
      {line('M8 15v2.5M5.5 20L8 17.5l2.5 2.5', ORANGE)}
      {solid('M6.7 9.7v3.6l3-1.8z', PAGE)}
    </>,
  ),
  'slide.exportVideo': own(
    'ExportVideo',
    <>
      <rect x="2.5" y="3" width="13" height="10" rx="1" fill={PAGE} />
      <circle cx="9" cy="8" r="2.6" fill={ORANGE} stroke={ORANGE} />
      <rect x="10" y="12.5" width="11.5" height="8.5" fill={PAGE} />
      {line('M12.7 12.5V21M18.8 12.5V21')}
      {line('M3 15.5c0 3 1.7 4 4.5 4M5.5 17l2.5 2.5L5.5 22', BLUE, 1.8)}
    </>,
  ),
  'show.remote': own(
    'Remote',
    <>
      <rect x="3" y="2.5" width="10" height="19" rx="2" fill={PAGE} />
      {solid('M6.5 8.5v6l4-3z', BLUE)}
      {line('M16 9a4.5 4.5 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11', GREEN, 1.8)}
    </>,
  ),
  'show.online': own(
    'Online',
    <>
      <circle cx="12" cy="12" r="9" fill={PAGE} />
      <path d="M3 12h18M12 3c-5 5-5 13 0 18 5-5 5-13 0-18" stroke={BLUE} />
    </>,
  ),
  'show.captions': own(
    'Captions',
    <>
      <rect x="2.5" y="4.5" width="19" height="15" rx="1.5" fill={PAGE} />
      {solid('M5.5 13.5h7v1h-7zM14.5 13.5h4v1h-4zM5.5 16.5h4v1h-4zM11.5 16.5h7v1h-7z', BLUE)}
    </>,
  ),
  // Review
  'slide.thesaurus': own(
    'Thesaurus',
    <>
      <path
        d="M12 6c-2.5-2-6-2-9-1.5v14c3-.5 6.5-.5 9 1.5 2.5-2 6-2 9-1.5v-14C18 4 14.5 4 12 6z"
        fill={PAGE}
      />
      {line('M12 6v14')}
      {line('M5.5 9h4M5.5 12.5h4M14.5 9h4M14.5 12.5h4', BLUE)}
    </>,
  ),
  'slide.check': own(
    'Check',
    <>
      <path d="M4.5 2.5H13l4 4v15H4.5z" fill={PAGE} />
      {line('M7.5 9h6M7.5 12h4', SOFT)}
      {badge(BLUE, 'M15.9 17.6l1.5 1.5 2.7-3')}
    </>,
  ),
  'slide.readAloud': own(
    'ReadAloud',
    <>
      {line('M2.5 18L7 5.5h1L12.5 18M4 14h7', INK, 1.9)}
      {line('M15 9a4 4 0 0 1 0 6M17.8 6.5a8 8 0 0 1 0 11', BLUE, 1.8)}
    </>,
  ),
  'slide.translate': own(
    'Translate',
    <>
      <rect x="2.5" y="3" width="12" height="12" rx="1" fill={BLUE} stroke={BLUE} />
      {line('M5.5 12l3-6.5 3 6.5M6.5 10h4', PAGE, 1.5)}
      <rect x="10.5" y="10" width="11" height="11" rx="1" fill={PAGE} />
      {line(
        'M13 13.5h6M16 12v1.5M18 13.5c-.5 2.5-2.5 4.5-4.5 5.2M14 13.5c.8 2.5 2.5 4.5 5 5.2',
        GREEN,
      )}
    </>,
  ),
  'slide.comments': own(
    'Comments',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      {solid('M3.2 4.7h17.6v2.5H3.2z', BLUE)}
      {line('M13.5 7.5V20')}
      {solid('M15.5 10H19v2.5h-3.5zM15.5 15H19v2.5h-3.5z', GREEN)}
    </>,
  ),
  'slide.compare': own(
    'Compare',
    <>
      <rect x="2.5" y="3.5" width="9" height="13" rx="1" fill={PAGE} />
      <rect x="12.5" y="7.5" width="9" height="13" rx="1" fill={PAGE} />
      {line('M5 7.5h4M5 10.5h4', ORANGE)}
      {line('M15 11.5h4M15 14.5h4', BLUE)}
    </>,
  ),
  'slide.ai': own(
    'Ai',
    <>
      {solid('M10 3l2.2 5.8L18 11l-5.8 2.2L10 19l-2.2-5.8L2 11l5.8-2.2z', BLUE)}
      {solid('M18.5 14.5l1 2.5 2.5 1-2.5 1-1 2.5-1-2.5-2.5-1 2.5-1z', ORANGE)}
    </>,
  ),
  // View
  'slide.viewNormal': own(
    'ViewNormal',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      {solid('M4.5 6.5h3v2.5h-3zM4.5 11h3v2.5h-3z', ORANGE)}
      {line('M9.5 4v16')}
      <rect x="12" y="7" width="7" height="6" stroke={BLUE} />
      {line('M12 16.5h7', SOFT)}
    </>,
  ),
  'slide.viewOutline': own(
    'ViewOutline',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      {line('M4.5 7.5H9M6 10.5h3M6 13.5h3M4.5 16.5H9', ORANGE)}
      {line('M11 4v16')}
      <rect x="13" y="7" width="6.5" height="6" stroke={BLUE} />
    </>,
  ),
  'slide.viewSorter': own(
    'ViewSorter',
    <>
      <path d="M3 4.5h8v6H3zM13 4.5h8v6h-8zM3 13.5h8v6H3zM13 13.5h8v6h-8z" fill={PAGE} />
      {solid('M5 6.5h4v2H5zM15 6.5h4v2h-4zM5 15.5h4v2H5zM15 15.5h4v2h-4z', ORANGE)}
    </>,
  ),
  'slide.viewNotesPage': own(
    'ViewNotesPage',
    <>
      <rect x="4.5" y="2.5" width="15" height="19" rx="1" fill={PAGE} />
      {solid('M7.5 5.5h9v6h-9z', BLUE)}
      {line('M7.5 14.5h9M7.5 17.5h6', SOFT)}
    </>,
  ),
  'slide.viewReading': own(
    'ViewReading',
    <>
      <rect x="2.5" y="4" width="19" height="13" rx="1" fill={PAGE} />
      {solid('M5 6.5h14v8H5z', BLUE)}
      {line('M7 20.5h10M9.5 19L8 20.5 9.5 22M14.5 19l1.5 1.5-1.5 1.5')}
    </>,
  ),
  'view.slideMaster': own(
    'SlideMaster',
    <>
      {slide}
      {solid('M5.5 7.5h13v3h-13z', ORANGE)}
      <path d="M5.5 13h13v3.5h-13z" stroke={BLUE} strokeDasharray="1.5 1.5" />
    </>,
  ),
  'view.handoutMaster': own(
    'HandoutMaster',
    <>
      <rect x="4.5" y="2.5" width="15" height="19" rx="1" fill={PAGE} />
      <path d="M7 5.5h4v3.5H7zM13 5.5h4v3.5h-4zM7 11h4v3.5H7zM13 11h4v3.5h-4z" stroke={BLUE} />
      {solid('M7 17.5h10v1.3H7z', ORANGE)}
    </>,
  ),
  'view.notesMaster': own(
    'NotesMaster',
    <>
      <rect x="4.5" y="2.5" width="15" height="19" rx="1" fill={PAGE} />
      <path d="M7.5 5.5h9v5.5h-9z" stroke={BLUE} />
      {solid('M7.5 14h9v1.3h-9zM7.5 17.5h6v1.3h-6z', ORANGE)}
    </>,
  ),
  'slide.notes': own(
    'Notes',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      {solid('M3.2 14h17.6v5.3H3.2z', BLUE)}
      {line('M6 16.7h12', PAGE)}
      <rect x="7" y="6.5" width="10" height="5" />
    </>,
  ),
  'view.color': own(
    'Color',
    <>
      {slide}
      {solid('M5 7.5h4.7v9H5z', ORANGE)}
      {solid('M9.7 7.5h4.6v9H9.7z', GREEN)}
      {solid('M14.3 7.5H19v9h-4.7z', BLUE)}
    </>,
  ),
  'view.grayscale': own(
    'Grayscale',
    <>
      {slide}
      {solid('M5 7.5h4.7v9H5z', '#c4c8cd')}
      {solid('M9.7 7.5h4.6v9H9.7z', '#8b9097')}
      {solid('M14.3 7.5H19v9h-4.7z', '#4c5157')}
    </>,
  ),
  'view.blackWhite': own(
    'BlackWhite',
    <>
      {slide}
      <path d="M12 7.5h7v9h-7z" fill={INK} />
      <path d="M5 7.5h7v9H5z" />
    </>,
  ),
  // Help
  'slide.help': own(
    'Help',
    <>
      <circle cx="12" cy="12" r="9.5" fill={BLUE} stroke={BLUE} />
      {line('M9 9.3a3 3 0 1 1 4.4 2.6c-1 .6-1.4 1.1-1.4 2.2M12 17.3v0', PAGE, 2.2)}
    </>,
  ),
  'slide.shortcuts': own(
    'Shortcuts',
    <>
      <rect x="2" y="6" width="20" height="12.5" rx="1.5" fill={PAGE} />
      {line('M5.5 9.5v0M9 9.5v0M12.5 9.5v0M16 9.5v0M5.5 12.5v0M9 12.5v0M12.5 12.5v0', INK, 2)}
      {solid('M15.3 11.8h3.4v1.4h-3.4z', BLUE)}
      {line('M7.5 15.7h9')}
    </>,
  ),
  'slide.training': own(
    'Training',
    <>
      <rect x="2.5" y="3" width="14" height="10" rx="0.5" fill={PAGE} />
      {line('M5 6h9M5 9h5', SOFT)}
      {solid('M14.5 10.5l8 3.7-8 3.7-8-3.7z', BLUE)}
      {solid('M10.5 17v2.7c2.3 1.7 5.7 1.7 8 0V17l-4 1.9z', BLUE)}
      {line('M21.5 14.8v4.5')}
    </>,
  ),
  'slide.whatsNew': own(
    'WhatsNew',
    <>
      {slide}
      {solid('M12 7l1.4 3.4 3.4 1.4-3.4 1.4L12 16.6l-1.4-3.4-3.4-1.4 3.4-1.4z', ORANGE)}
      {solid('M18.5 2.5l.8 1.9 1.9.8-1.9.8-.8 1.9-.8-1.9-1.9-.8 1.9-.8z', BLUE)}
    </>,
  ),
  'view.fitWindow': own(
    'FitWindow',
    <>
      <rect x="7" y="8" width="10" height="8" fill={PAGE} />
      {line('M3 7V3.5h3.5M21 7V3.5h-3.5M3 17v3.5h3.5M21 17v3.5h-3.5', BLUE, 2)}
    </>,
  ),
  'slide.windowNew': own(
    'WindowNew',
    <>
      <rect x="2.5" y="4" width="15" height="12" rx="1" fill={PAGE} />
      {solid('M3.2 4.7h13.6v2.6H3.2z', BLUE)}
      {badge(GREEN, PLUS)}
    </>,
  ),
  'slide.windowArrange': own(
    'WindowArrange',
    <>
      <path d="M3 3.5h18v7.5H3zM3 13h18v7.5H3z" fill={PAGE} />
      {solid('M3.7 4h16.6v2H3.7zM3.7 13.5h16.6v2H3.7z', BLUE)}
    </>,
  ),
  'slide.windowSide': own(
    'WindowSide',
    <>
      <path d="M3 4h8v16H3zM13 4h8v16h-8z" fill={PAGE} />
      {solid('M3.7 4.7h6.6v2H3.7zM13.7 4.7h6.6v2h-6.6z', BLUE)}
    </>,
  ),
  'slide.windowSync': own(
    'WindowSync',
    <>
      <path d="M3 4h7v16H3zM14 4h7v16h-7z" fill={PAGE} />
      {line('M6.5 8v8M5 9.5L6.5 8 8 9.5M5 14.5L6.5 16 8 14.5', BLUE)}
      {line('M17.5 8v8M16 9.5L17.5 8 19 9.5M16 14.5l1.5 1.5 1.5-1.5', BLUE)}
    </>,
  ),
  'slide.macros': own(
    'Macros',
    <>
      <rect x="2.5" y="3.5" width="17" height="14" rx="1" fill={PAGE} />
      {solid('M3.2 4.2h15.6v2.6H3.2z', BLUE)}
      {line('M6 10l2 2-2 2M10 14h4')}
      {solid('M15 14v7.5l6-3.7z', GREEN)}
    </>,
  ),
};
