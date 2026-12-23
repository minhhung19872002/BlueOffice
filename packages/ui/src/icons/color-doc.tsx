// BlueDoc's own full-colour ribbon icons for Design, Layout, References, Review and View, merged
// into COLOR_ICONS (color.tsx has the drawing rules: own geometric shapes on a 24×24 grid, a white
// sheet with a dark outline and solid blue / green / orange accents). The names are not command
// ids: ribbon items ask for them through `RibbonItem.iconName`, so the same command keeps its
// look in the other apps.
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
  Drawing.displayName = `ColorDoc${label}`;
  return { svg: Drawing, source: 'bluestar' };
}

/** A filled shape without an outline of another colour. */
const solid = (d: string, c: string) => <path d={d} fill={c} stroke={c} />;
const line = (d: string, c: string = INK, w = 1.5) => <path d={d} stroke={c} strokeWidth={w} />;
/** A white object with the dark outline. */
const paper = (d: string) => <path d={d} fill={PAGE} />;
/** The document: a portrait sheet (x 5–19, y 2.5–21.5). */
const sheet = paper('M5 2.5h14v19H5z');
/** The sheet moved left, leaving room for a mark at the bottom right corner. */
const leftSheet = paper('M3.5 2.5h13v18h-13z');
/** A round badge at the bottom right corner. */
const badge = (c: string, mark: string) => (
  <>
    <circle cx="18" cy="17.5" r="4.5" fill={c} stroke={c} />
    <path d={mark} stroke={PAGE} strokeWidth={1.6} />
  </>
);
const PLUS = 'M18 15.3v4.4M15.8 17.5h4.4';
const TICK = 'M15.9 17.6l1.5 1.5 2.7-3';
const CROSS = 'M16.3 15.8l3.4 3.4M19.7 15.8l-3.4 3.4';
/** Two arrows chasing each other: bring up to date. */
const REFRESH = 'M14.8 17.8a3.4 3.4 0 0 1 5.9-2M21.2 17.4a3.4 3.4 0 0 1-5.9 2';
const REFRESH_TIPS = 'M21 13.6v2.5h-2.5M15 21.6v-2.5h2.5';
/** A speech balloon with its tail at the bottom left. */
const balloon = paper('M3 4h18v12h-9.5L7 20.5V16H3z');
/** An open book. */
const book = (
  <>
    <path
      d="M12 6c-2.5-2-6-2-9-1.5v14c3-.5 6.5-.5 9 1.5 2.5-2 6-2 9-1.5v-14C18 4 14.5 4 12 6z"
      fill={PAGE}
    />
    <path d="M12 6v14" />
  </>
);

export const DOC_COLOR_ICONS: Record<string, IconSpec> = {
  // Design
  'doc.themes': own(
    'Themes',
    <>
      {sheet}
      {line('M8 11L11.3 4.8h.6L15.2 11M9.2 9h4.8', INK, 1.7)}
      {solid('M7.5 14.5h2.6v4H7.5z', BLUE)}
      {solid('M10.8 14.5h2.6v4h-2.6z', GREEN)}
      {solid('M14.1 14.5h2.4v4h-2.4z', ORANGE)}
    </>,
  ),
  'doc.effects': own(
    'Effects',
    <>
      <circle cx="13.5" cy="13.5" r="7" fill={SOFT} stroke={SOFT} />
      <circle cx="10.5" cy="10.5" r="7" fill={BLUE} stroke={BLUE} />
      {line('M6.8 9.5a4.2 4.2 0 0 1 3.2-3', PAGE, 1.7)}
    </>,
  ),
  'doc.setDefault': own(
    'SetDefault',
    <>
      {leftSheet}
      {line('M6.5 7h7M6.5 10.5h7M6.5 14h4', SOFT)}
      {badge(GREEN, TICK)}
    </>,
  ),
  'doc.watermark': own(
    'Watermark',
    <>
      {sheet}
      {line('M8 6.5h8M8 17.5h8', SOFT)}
      {line('M8 14.5l2-6 2 4 2-4 2 6', BLUE, 1.9)}
    </>,
  ),
  'doc.pageColor': own(
    'PageColor',
    <>
      {solid('M5 2.5h14v19H5z', SOFT)}
      <path d="M5 2.5h14v19H5z" />
      {solid('M12 7c2.6 3.4 3.8 5.3 3.8 7a3.8 3.8 0 0 1-7.6 0c0-1.7 1.2-3.6 3.8-7z', BLUE)}
    </>,
  ),
  'doc.pageBorders': own(
    'PageBorders',
    <>
      {sheet}
      <path d="M7.8 5.3h8.4v13.4H7.8z" stroke={ORANGE} strokeWidth={2} />
      {line('M10.3 9.5h3.4M10.3 12.5h3.4', SOFT)}
    </>,
  ),
  // Layout
  'doc.margins': own(
    'Margins',
    <>
      {sheet}
      {line('M8.5 2.5v19M15.5 2.5v19M5 6.5h14M5 17.5h14', BLUE, 1.3)}
    </>,
  ),
  'doc.orientation': own(
    'Orientation',
    <>
      {paper('M3 3h10v13H3z')}
      {paper('M8 12h13.5v9H8z')}
      {line('M15.5 4.5a4.5 4.5 0 0 1 4 4.5M17.7 7.3l1.8 1.9 1.7-1.9', BLUE, 1.8)}
    </>,
  ),
  'doc.pageSize': own(
    'PageSize',
    <>
      {paper('M7.5 7h13v14.5h-13z')}
      {line('M7.5 3.5h13M9.3 1.9L7.5 3.5l1.8 1.6M18.7 1.9l1.8 1.6-1.8 1.6', BLUE)}
      {line('M3.5 7v14.5M1.9 8.8L3.5 7l1.6 1.8M1.9 19.7l1.6 1.8 1.6-1.8', BLUE)}
    </>,
  ),
  'doc.columns': own(
    'Columns',
    <>
      {sheet}
      {line('M7.5 6h3.3M7.5 9h3.3M7.5 12h3.3M7.5 15h3.3M7.5 18h3.3')}
      {line('M13.2 6h3.3M13.2 9h3.3M13.2 12h3.3M13.2 15h3.3M13.2 18h3.3', BLUE)}
    </>,
  ),
  'doc.breaks': own(
    'Breaks',
    <>
      {paper('M5 2.5h14V9H5z')}
      {paper('M5 21.5V15h14v6.5')}
      {line('M2.5 12h2.5M7.5 12H11M13.5 12H17M19.5 12h2', BLUE, 1.9)}
    </>,
  ),
  'doc.lineNumbers': own(
    'LineNumbers',
    <>
      {paper('M9.5 2.5h12v19h-12z')}
      {line('M12.5 7h6M12.5 12h6M12.5 17h6', SOFT)}
      {line(
        'M3.2 5.5l1.6-1v4.7M3 11.5a1.4 1.4 0 1 1 2.4 1L3 15.2h2.9M3.2 17.5h2.4l-1.2 1.5a1.3 1.3 0 1 1-1.4 1.9',
        BLUE,
        1.3,
      )}
    </>,
  ),
  'doc.hyphenation': own(
    'Hyphenation',
    <>
      {line('M3 6.5h10M3 13h17.5M3 19.5h9')}
      {line('M16 6.5h5', BLUE, 2.6)}
    </>,
  ),
  'doc.textDirection': own(
    'TextDirection',
    <>
      {sheet}
      {line('M9 5.5v13M12 5.5v13')}
      {line('M15.5 5.5v12M13.8 16l1.7 2 1.7-2', BLUE, 1.7)}
    </>,
  ),
  'doc.indentLeft': own(
    'IndentLeft',
    <>
      {line('M11 5h10M11 9.7h10M11 14.3h10M11 19h10')}
      {line('M2.5 12h5.5M5.5 9.2L8.2 12l-2.7 2.8', BLUE, 2)}
    </>,
  ),
  'doc.indentRight': own(
    'IndentRight',
    <>
      {line('M3 5h10M3 9.7h10M3 14.3h10M3 19h10')}
      {line('M21.5 12H16M18.5 9.2L15.8 12l2.7 2.8', BLUE, 2)}
    </>,
  ),
  'doc.spaceBefore': own(
    'SpaceBefore',
    <>
      {line('M11 11h10M11 15h10M11 19h10')}
      {line('M11 4h10', SOFT)}
      {line('M5.5 4v9M3 6.6L5.5 4 8 6.6M3 10.4L5.5 13 8 10.4', BLUE, 1.8)}
    </>,
  ),
  'doc.spaceAfter': own(
    'SpaceAfter',
    <>
      {line('M11 5h10M11 9h10M11 13h10')}
      {line('M11 20h10', SOFT)}
      {line('M5.5 11v9M3 13.6L5.5 11 8 13.6M3 17.4L5.5 20 8 17.4', BLUE, 1.8)}
    </>,
  ),
  'doc.position': own(
    'Position',
    <>
      {sheet}
      {line('M7.5 5.5h9M7.5 18.5h9M7.5 15.8h9', SOFT)}
      {solid('M8.8 8.2h6.4v4.8H8.8z', BLUE)}
    </>,
  ),
  'doc.wrap': own(
    'Wrap',
    <>
      {line('M3 4h18M3 20h18M3 9.3h3.5M3 14.7h3.5M17.5 9.3H21M17.5 14.7H21')}
      {solid('M9 8h6v8H9z', BLUE)}
    </>,
  ),
  'doc.forward': own(
    'Forward',
    <>
      {paper('M10 10h11v11H10z')}
      {solid('M3 3h12v12H3z', ORANGE)}
    </>,
  ),
  'doc.backward': own(
    'Backward',
    <>
      {solid('M9 9h12v12H9z', ORANGE)}
      {paper('M3 3h11v11H3z')}
    </>,
  ),
  'doc.selectionPane': own(
    'SelectionPane',
    <>
      {paper('M2.5 3.5h19v17h-19z')}
      {line('M12 3.5v17')}
      {solid('M5 7h4.5v4H5zM5 13.5h4.5v4H5z', ORANGE)}
      {line('M14.5 9h4.5M14.5 15.5h4.5', BLUE, 2)}
    </>,
  ),
  'doc.align': own(
    'Align',
    <>
      {line('M3.5 2.5v19', BLUE, 2)}
      {paper('M6.5 5h13v5h-13z')}
      {solid('M6.5 14h8v5h-8z', ORANGE)}
    </>,
  ),
  'doc.group': own(
    'Group',
    <>
      <path d="M3.5 3.5h17v17h-17z" stroke={BLUE} strokeDasharray="2.4 2" />
      {paper('M6.5 6.5h7v7h-7z')}
      {solid('M11 11h6.5v6.5H11z', ORANGE)}
    </>,
  ),
  'doc.rotate': own(
    'Rotate',
    <>
      {paper('M3 20.5h9v-13z')}
      {solid('M14 20.5h7l-7-10z', ORANGE)}
      {line('M9.5 4.5a5.5 5.5 0 0 1 8 1.5M17.8 3v3.2h-3.2', BLUE, 1.7)}
    </>,
  ),
  // References
  'doc.toc': own(
    'Toc',
    <>
      {sheet}
      {line('M7.5 6h5M7.5 9.5h5M7.5 13h5M7.5 16.5h5')}
      {line('M15 6h1.5M15 9.5h1.5M15 13h1.5M15 16.5h1.5', BLUE, 2)}
    </>,
  ),
  'doc.tocAdd': own(
    'TocAdd',
    <>
      {leftSheet}
      {line('M6 6.5h8M7.5 10h6.5M7.5 13.5h4')}
      {badge(GREEN, PLUS)}
    </>,
  ),
  'doc.update': own(
    'Update',
    <>
      {leftSheet}
      {line('M6 6.5h8M6 10h8M6 13.5h4')}
      <circle cx="18" cy="17.5" r="5" fill={PAGE} stroke={PAGE} />
      {line(REFRESH, ORANGE, 1.7)}
      {line(REFRESH_TIPS, ORANGE, 1.4)}
    </>,
  ),
  'doc.footnote': own(
    'Footnote',
    <>
      {line('M2.5 18L7.5 5h1.2l5 13M4.5 13.5h7.2', INK, 2)}
      {line('M17 6.5l2.2-1.7V12', BLUE, 2)}
      {line('M16 18h6', SOFT, 2)}
    </>,
  ),
  'doc.endnote': own(
    'Endnote',
    <>
      {paper('M8 2.5h11.5v14H8z')}
      {paper('M4.5 6.5H16v15H4.5z')}
      {line('M7 10h6.5', SOFT)}
      {solid('M7 14.5h6.5v4H7z', BLUE)}
    </>,
  ),
  'doc.nextNote': own(
    'NextNote',
    <>
      {line('M2.5 13L6.3 3.5h.9L11 13M4 10h5.5', INK, 1.8)}
      {line('M14.5 4.5l1.8-1.3V9', INK, 1.6)}
      {line('M4 18.5h15.5M16.3 15.3l3.2 3.2-3.2 3.2', BLUE, 2)}
    </>,
  ),
  'doc.notes': own(
    'Notes',
    <>
      {sheet}
      {line('M7.5 6h9M7.5 9h9', SOFT)}
      {line('M7.5 12.5h4')}
      {solid('M7.5 15h9v3.8h-9z', BLUE)}
    </>,
  ),
  'doc.citation': own(
    'Citation',
    <>
      {sheet}
      {solid('M8 7.5h3v3.2L9.5 13H8.3l.7-2.3H8zM13 7.5h3v3.2L14.5 13h-1.2l.7-2.3h-1z', BLUE)}
      {line('M8 16.5h8', SOFT)}
    </>,
  ),
  'doc.sources': own(
    'Sources',
    <>
      {paper('M3.5 14h17v6.5h-17z')}
      {paper('M5 8.5h14V14H5z')}
      {paper('M6.5 3.5h11v5h-11z')}
      {line('M9.5 6h5M9.5 11.3h5M9.5 17.3h5', BLUE, 1.8)}
    </>,
  ),
  'doc.citeStyle': own(
    'CiteStyle',
    <>
      {book}
      {line('M5.5 9h4M5.5 12.5h4', SOFT)}
      {line('M14.2 13.5L16.3 8h.6l2 5.5M15 11.8h3.2', BLUE, 1.5)}
    </>,
  ),
  'doc.bibliography': own(
    'Bibliography',
    <>
      {solid('M3 4h4.5v16.5H3z', BLUE)}
      {solid('M8.5 6.5h4v14h-4z', GREEN)}
      {paper('M14.3 6.3l4-1.1 3.2 14.1-4 1.1z')}
      {line('M15.8 9.5l3-.8', ORANGE, 1.8)}
    </>,
  ),
  'doc.caption': own(
    'Caption',
    <>
      {paper('M3 3h18v18H3z')}
      {solid('M6 13l3.5-4.5 3 3.5 1.8-1.8L18 13z', GREEN)}
      <circle cx="15.5" cy="7.3" r="1.4" fill={ORANGE} stroke={ORANGE} />
      {line('M6 17h8', BLUE, 2.2)}
    </>,
  ),
  'doc.figures': own(
    'Figures',
    <>
      {sheet}
      {solid('M7.5 5.5h3v3h-3zM7.5 10.5h3v3h-3zM7.5 15.5h3v3h-3z', GREEN)}
      {line('M13 7h3.5M13 12h3.5M13 17h3.5')}
    </>,
  ),
  'doc.indexMark': own(
    'IndexMark',
    <>
      {sheet}
      {line('M8 6.5h8M8 17.5h8', SOFT)}
      {solid('M7.5 10h9v4h-9z', ORANGE)}
    </>,
  ),
  'doc.index': own(
    'Index',
    <>
      {sheet}
      {line('M8 10l1.7-4.5h.6L12 10M8.7 8.4h2.6', BLUE, 1.4)}
      {line('M14 6.5h2.5M14 9.5h2.5')}
      {line('M8 13.5h8.5M8 16h8.5M8 18.5h5', SOFT)}
    </>,
  ),
  'doc.authorityMark': own(
    'AuthorityMark',
    <>
      {line('M12 3.5v16M7.5 20.5h9M4.5 6.5h15', INK, 1.7)}
      {solid('M1.8 13.5h6.4a3.2 3.2 0 0 1-6.4 0z', ORANGE)}
      {solid('M15.8 13.5h6.4a3.2 3.2 0 0 1-6.4 0z', ORANGE)}
      {line('M5 6.5l-3 7M5 6.5l3 7M19 6.5l-3 7M19 6.5l3 7', INK, 1.1)}
    </>,
  ),
  'doc.authorities': own(
    'Authorities',
    <>
      {sheet}
      {line('M12 5v6M8.5 6h7M10 11.5h4', ORANGE, 1.5)}
      {line('M7.5 14.5h9M7.5 17.5h9')}
    </>,
  ),
  'doc.fieldUpdate': own(
    'FieldUpdate',
    <>
      {line('M6.5 4C4 4 5.8 11 3.5 11c2.3 0 .5 7 3 7M14 4c2.5 0 .7 7 3 7', INK, 1.8)}
      {line('M8.5 8.5h3.5M8.5 12.5h3.5', BLUE, 1.8)}
      {line(REFRESH, ORANGE, 1.7)}
      {line(REFRESH_TIPS, ORANGE, 1.4)}
    </>,
  ),
  'doc.fieldCodes': own(
    'FieldCodes',
    <>
      {line('M8 4C5 4 7 12 3.5 12 7 12 5 20 8 20M16 4c3 0 1 8 4.5 8-3.5 0-1.5 8-4.5 8', INK, 1.8)}
      {line('M10 9.5h4M10 14.5h4', BLUE, 2)}
    </>,
  ),
  'doc.lock': own(
    'Lock',
    <>
      {line('M7.5 11V7.5a4.5 4.5 0 0 1 9 0V11', INK, 1.8)}
      {solid('M5 11h14v9.5H5z', ORANGE)}
      {line('M12 14.5v2.5', PAGE, 1.8)}
    </>,
  ),
  'doc.unlock': own(
    'Unlock',
    <>
      {line('M7.5 11V7a4.5 4.5 0 0 1 8.8-1.3', INK, 1.8)}
      {solid('M5 11h14v9.5H5z', GREEN)}
      {line('M12 14.5v2.5', PAGE, 1.8)}
    </>,
  ),
  'doc.unlink': own(
    'Unlink',
    <>
      {line(
        'M9 15.5l-1.5 1.5a3.3 3.3 0 0 1-4.7-4.7l3-3M15 8.5L16.5 7a3.3 3.3 0 0 1 4.7 4.7l-3 3',
        BLUE,
        2.2,
      )}
      {line('M5 4l14 16', ORANGE, 1.9)}
    </>,
  ),
  // Review
  'doc.spelling': own(
    'Spelling',
    <>
      {line(
        'M2.5 11L6 3h.8l3.5 8M3.8 8.5H9M13 3v8M13 3h2.7a2 2 0 0 1 0 4H13h3.2a2 2 0 0 1 0 4H13',
        INK,
        1.7,
      )}
      {line('M6.5 17l3.5 3.5L18.5 13', BLUE, 2.8)}
    </>,
  ),
  'doc.wordCount': own(
    'WordCount',
    <>
      {paper('M2.5 4h19v16h-19z')}
      {line('M5.5 8h13', SOFT, 1.8)}
      {line(
        'M5.8 12.6l1.4-1v5M10.2 12.8a1.5 1.5 0 1 1 2.6 1l-2.6 2.8h3M15.8 11.7h2.6l-1.3 1.7a1.5 1.5 0 1 1-1.5 2.3',
        BLUE,
        1.4,
      )}
    </>,
  ),
  'doc.language': own(
    'Language',
    <>
      <circle cx="9.5" cy="9.5" r="7" fill={PAGE} />
      {line('M2.5 9.5h14M9.5 2.5c-4 4-4 10 0 14 4-4 4-10 0-14', BLUE)}
      {badge(GREEN, TICK)}
    </>,
  ),
  'doc.commentDelete': own(
    'CommentDelete',
    <>
      {balloon}
      {badge(ORANGE, CROSS)}
    </>,
  ),
  'doc.commentPrevious': own(
    'CommentPrevious',
    <>
      {balloon}
      {line('M16 10H8.5M11.5 7l-3 3 3 3', BLUE, 2)}
    </>,
  ),
  'doc.commentNext': own(
    'CommentNext',
    <>
      {balloon}
      {line('M8 10h7.5M12.5 7l3 3-3 3', BLUE, 2)}
    </>,
  ),
  'doc.commentResolve': own(
    'CommentResolve',
    <>
      {balloon}
      {line('M8.5 10l2.5 2.5 4.5-5', GREEN, 2.2)}
    </>,
  ),
  'doc.markupMode': own(
    'MarkupMode',
    <>
      {sheet}
      {line('M8 6.5h5M8 10h8', SOFT)}
      {line('M8 13.7h8', ORANGE, 2)}
      {line('M8 17.5h6', BLUE, 2)}
    </>,
  ),
  'doc.showMarkup': own(
    'ShowMarkup',
    <>
      {sheet}
      {line('M7.5 7.5l1 1 1.8-2.2M7.5 12.5l1 1 1.8-2.2M7.5 17.5l1 1 1.8-2.2', BLUE)}
      {line('M12.5 7.5h4M12.5 12.5h4M12.5 17.5h4')}
    </>,
  ),
  'doc.reviewingPane': own(
    'ReviewingPane',
    <>
      {paper('M2.5 3.5h19v17h-19z')}
      {solid('M3.2 4.2h6.3v15.6H3.2z', SOFT)}
      {line('M9.5 3.5v17')}
      {line('M5 8h2.5M5 11.5h2.5M5 15h2.5', ORANGE, 1.7)}
      {line('M12.5 8h6M12.5 11.5h6M12.5 15h4', BLUE)}
    </>,
  ),
  'doc.track': own(
    'Track',
    <>
      {sheet}
      {line('M8 6.5h7M8 10h4')}
      {line('M8 14h3', ORANGE, 2)}
      <path d="M12 16.5l6.5-6.5 2.5 2.5-6.5 6.5-3.2.7z" fill={PAGE} />
      {solid('M16.8 11.7L18.5 10l2.5 2.5-1.7 1.7z', BLUE)}
    </>,
  ),
  'doc.accept': own(
    'Accept',
    <>
      {leftSheet}
      {line('M6 6.5h8M6 10h8M6 13.5h4', SOFT)}
      {badge(GREEN, TICK)}
    </>,
  ),
  'doc.reject': own(
    'Reject',
    <>
      {leftSheet}
      {line('M6 6.5h8M6 10h8M6 13.5h4', SOFT)}
      {badge(ORANGE, CROSS)}
    </>,
  ),
  'doc.changePrevious': own(
    'ChangePrevious',
    <>
      {paper('M8 2.5h13v19H8z')}
      {line('M16 7.5h2.5M16 16.5h2.5', SOFT)}
      {line('M15.5 12H3.5M7 8.5L3.5 12 7 15.5', BLUE, 2)}
    </>,
  ),
  'doc.changeNext': own(
    'ChangeNext',
    <>
      {paper('M3 2.5h13v19H3z')}
      {line('M5.5 7.5H8M5.5 16.5H8', SOFT)}
      {line('M8.5 12h12M17 8.5l3.5 3.5-3.5 3.5', BLUE, 2)}
    </>,
  ),
  'doc.compare': own(
    'Compare',
    <>
      {paper('M3 2.5h11v15H3z')}
      {paper('M10 6.5h11v15H10z')}
      {line('M5.5 6.5h5M5.5 9.5h2.5', ORANGE, 1.8)}
      {line('M12.5 11h6M12.5 14h6M12.5 17h4', BLUE, 1.8)}
    </>,
  ),
  'doc.protect': own(
    'Protect',
    <>
      {leftSheet}
      {line('M6 6.5h8M6 10h5', SOFT)}
      {line('M15 15v-1.8a2.7 2.7 0 0 1 5.4 0V15', INK, 1.6)}
      {solid('M13.5 15h8.5v6.5h-8.5z', ORANGE)}
    </>,
  ),
  'doc.versions': own(
    'Versions',
    <>
      {leftSheet}
      {line('M6 6.5h8M6 10h4', SOFT)}
      <circle cx="16.5" cy="16" r="5.5" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      {line('M16.5 13v3l2 1.5')}
    </>,
  ),
  // View
  'doc.readMode': own(
    'ReadMode',
    <>
      {book}
      {solid('M5 8h4.5v4H5z', BLUE)}
      {line('M5 15h4.5M14.5 9H19M14.5 12H19M14.5 15H19', SOFT)}
    </>,
  ),
  'doc.printLayout': own(
    'PrintLayout',
    <>
      {sheet}
      {line('M8 6.5h8M8 9.5h8M8 12.5h8M8 15.5h8', BLUE)}
    </>,
  ),
  'doc.webLayout': own(
    'WebLayout',
    <>
      {paper('M2.5 3.5h15v14h-15z')}
      {solid('M3.2 4.2h13.6v2.3H3.2z', BLUE)}
      {line('M5.5 9.5h6M5.5 12.5h4', SOFT)}
      <circle cx="16.5" cy="16" r="5.5" fill={PAGE} stroke={GREEN} strokeWidth={1.6} />
      {line('M11 16h11M16.5 10.5c-3 3-3 8 0 11 3-3 3-8 0-11', GREEN, 1.2)}
    </>,
  ),
  'doc.outline': own(
    'Outline',
    <>
      {paper('M3 4h18v16H3z')}
      {solid('M5.5 7h2v2h-2zM8.5 11h2v2h-2zM8.5 15h2v2h-2z', BLUE)}
      {line('M10 8h8M13 12h5M13 16h5')}
    </>,
  ),
  'doc.draft': own(
    'Draft',
    <>
      {paper('M3 4h18v16H3z')}
      {line('M6 8h12M6 12h12M6 16h7')}
    </>,
  ),
  'doc.focus': own(
    'Focus',
    <>
      {line('M3 8V3.5h4.5M21 8V3.5h-4.5M3 16v4.5h4.5M21 16v4.5h-4.5', BLUE, 2)}
      {paper('M8 7h8v10H8z')}
      {line('M10 10.5h4M10 13.5h4', SOFT)}
    </>,
  ),
  'doc.immersive': own(
    'Immersive',
    <>
      {book}
      {line('M5.5 9h4M5.5 12.5h4', SOFT)}
      {line('M15 14l2.2-6h.6l2.2 6M15.9 12h3.2', ORANGE, 1.6)}
    </>,
  ),
  'doc.moveVertical': own(
    'MoveVertical',
    <>
      {paper('M8.5 2.5h12v8.5h-12z')}
      {paper('M8.5 13h12v8.5h-12z')}
      {line('M4 4.5v15M1.8 7L4 4.5 6.2 7M1.8 17L4 19.5 6.2 17', BLUE, 1.8)}
    </>,
  ),
  'doc.moveSide': own(
    'MoveSide',
    <>
      {paper('M3 2.5h8v12H3z')}
      {paper('M13 2.5h8v12h-8z')}
      {line('M4 19h16M6.5 16.8L4 19l2.5 2.2M17.5 16.8L20 19l-2.5 2.2', BLUE, 1.8)}
    </>,
  ),
  'doc.zoom': own(
    'Zoom',
    <>
      <circle cx="10" cy="10" r="6.5" fill={PAGE} strokeWidth={1.8} />
      {line('M10 7.5v5M7.5 10h5', BLUE, 1.7)}
      {line('M15 15l5.5 5.5', ORANGE, 2.8)}
    </>,
  ),
  'doc.zoom100': own(
    'Zoom100',
    <>
      {sheet}
      {solid('M2.5 9h19v7h-19z', BLUE)}
      {line(
        'M5.5 11.2l1.5-1v4.6M9.7 12.5a1.5 2.2 0 1 0 3 0 1.5 2.2 0 1 0-3 0M15.2 12.5a1.5 2.2 0 1 0 3 0 1.5 2.2 0 1 0-3 0',
        PAGE,
        1.3,
      )}
    </>,
  ),
  'doc.onePage': own(
    'OnePage',
    <>
      {paper('M6 3h12v18H6z')}
      {line('M9 7.5h6M9 11h6M9 14.5h6', BLUE)}
    </>,
  ),
  'doc.multiplePages': own(
    'MultiplePages',
    <>
      {paper('M2.5 5h8.5v14H2.5z')}
      {paper('M13 5h8.5v14H13z')}
      {line('M5 9h3.5M5 12h3.5M5 15h3.5M15.5 9H19M15.5 12H19M15.5 15H19', BLUE)}
    </>,
  ),
  'doc.pageWidth': own(
    'PageWidth',
    <>
      {paper('M7 3h10v18H7z')}
      {line('M5 12H1.8M3.5 9.8L1.5 12l2 2.2M19 12h3.2M20.5 9.8l2 2.2-2 2.2', BLUE, 1.8)}
      {line('M9.5 8h5M9.5 12h5M9.5 16h5', SOFT)}
    </>,
  ),
  'doc.split': own(
    'Split',
    <>
      {paper('M3 3.5h18v17H3z')}
      {solid('M3 10.5h18v3H3z', BLUE)}
      {line('M6 7h9M6 17h9', SOFT)}
    </>,
  ),
  'doc.windowReset': own(
    'WindowReset',
    <>
      {paper('M3 4h8v10H3zM13 4h8v10h-8z')}
      {solid('M3.7 4.7h6.6v2H3.7zM13.7 4.7h6.6v2h-6.6z', BLUE)}
      {line('M7 19.5h10M9 17.5l-2 2 2 2M15 17.5l2 2-2 2', ORANGE, 1.7)}
    </>,
  ),
  'doc.windowSwitch': own(
    'WindowSwitch',
    <>
      {paper('M2.5 3.5h12v9.5h-12z')}
      {solid('M3.2 4.2h10.6v2.3H3.2z', SOFT)}
      {paper('M9 10h12.5v10.5H9z')}
      {solid('M9.7 10.7h11.1v2.6H9.7z', BLUE)}
    </>,
  ),
  'doc.people': own(
    'People',
    <>
      <circle cx="8.5" cy="8" r="3.5" fill={BLUE} stroke={BLUE} />
      {solid('M2.5 20a6 6 0 0 1 12 0z', BLUE)}
      <circle cx="17" cy="10" r="2.8" fill={GREEN} stroke={GREEN} />
      {solid('M16.5 20h5.5a5 5 0 0 0-7-4.5 8 8 0 0 1 1.5 4.5z', GREEN)}
    </>,
  ),
  'doc.theme': own(
    'Theme',
    <>
      <circle cx="12" cy="12" r="8.5" fill={PAGE} />
      {solid('M12 3.5a8.5 8.5 0 0 1 0 17z', BLUE)}
    </>,
  ),
  'doc.density': own(
    'Density',
    <>
      {line('M10 5h11M10 12h11M10 19h11')}
      {line('M5 4v16M2.5 6.7L5 4l2.5 2.7M2.5 17.3L5 20l2.5-2.7', ORANGE, 1.8)}
    </>,
  ),
  'doc.uiLanguage': own(
    'UiLanguage',
    <>
      <circle cx="12" cy="12" r="9" fill={PAGE} />
      {line('M3 12h18M12 3c-5 5-5 13 0 18 5-5 5-13 0-18', BLUE)}
    </>,
  ),
  // Picture Format
  'doc.quickStyles': own(
    'QuickStyles',
    <>
      {paper('M2.5 4h15v14h-15z')}
      {solid('M4.5 16l4-5.5 3 3.5 1.5-1.5 2.5 3.5z', GREEN)}
      <circle cx="13.5" cy="7.8" r="1.5" fill={ORANGE} stroke={ORANGE} />
      {line('M20.5 9.5l-5 7.5', BLUE, 2.6)}
      {solid('M14.8 17.5c-1.8 0-2 2-3.8 2.700 2.200 1.300 5 .6 5.200-1.700z', INK)}
    </>,
  ),
  'doc.removeBackground': own(
    'RemoveBackground',
    <>
      <path d="M2.5 3.5h19v17h-19z" fill={PAGE} strokeDasharray="2.4 2" stroke={BLUE} />
      <circle cx="12" cy="9" r="3" fill={ORANGE} stroke={ORANGE} />
      {solid('M6.5 18.5c0-3.5 2.3-5 5.5-5s5.5 1.5 5.5 5z', GREEN)}
    </>,
  ),
  'doc.corrections': own(
    'Corrections',
    <>
      {paper('M6 6h12v12H6z')}
      {solid('M12 6h6v12h-6z', ORANGE)}
      {line('M12 1.8v1.7M12 20.5v1.7M1.8 12h1.7M20.5 12h1.7', ORANGE)}
      {line('M3.5 3.5l1 1M20.5 3.5l-1 1M3.5 20.5l1-1M20.5 20.5l-1-1', ORANGE)}
    </>,
  ),
  'doc.pictureColor': own(
    'PictureColor',
    <>
      {paper('M2.5 4h19v16h-19z')}
      {solid('M5 6.5h4v11H5z', BLUE)}
      {solid('M10 6.5h4v11h-4z', GREEN)}
      {solid('M15 6.5h4v11h-4z', ORANGE)}
    </>,
  ),
  'doc.artistic': own(
    'Artistic',
    <>
      {paper('M2.5 3.5h15v13h-15z')}
      {line('M5 13.5c1.5-4 3-4 4 0s2.5 1 3-2 1.5-3 3-1', GREEN, 2)}
      {line('M20.5 6.5l-5 9', ORANGE, 2.6)}
      {solid('M14.8 16c-2 0-1.8 2.5-3.8 3.5 2.5 1 5 .2 5-2.5z', INK)}
    </>,
  ),
  'doc.transparency': own(
    'Transparency',
    <>
      {paper('M3 3.5h18v17H3z')}
      {solid('M3.5 4h5.5v5.5H3.5zM9 9.5h5.5V15H9zM3.5 15H9v5H3.5z', SOFT)}
      {solid('M14.5 4h6v16h-6z', BLUE)}
    </>,
  ),
  'doc.compress': own(
    'Compress',
    <>
      {paper('M7 7.5h10v9H7z')}
      {solid('M8.5 15l2.5-3.5 2 2 1-1 1.5 2.5z', GREEN)}
      {line('M2.5 2.5l3 3M5.8 3v2.8H3M21.5 2.5l-3 3M18.2 3v2.8H21', BLUE)}
      {line('M2.5 21.5l3-3M5.8 21v-2.8H3M21.5 21.5l-3-3M18.2 21v-2.8H21', BLUE)}
    </>,
  ),
  'doc.changePicture': own(
    'ChangePicture',
    <>
      {paper('M2.5 3h14v11h-14z')}
      {solid('M4.5 12l3-4 2.5 2.5 1.2-1.2 3 2.7z', GREEN)}
      {line('M20 9v7.5h-8M14.5 14l-2.7 2.5 2.7 2.5', BLUE, 1.8)}
    </>,
  ),
  'doc.resetPicture': own(
    'ResetPicture',
    <>
      {paper('M2.5 3h14v11h-14z')}
      {solid('M4.5 12l3-4 2.5 2.5 1.2-1.2 3 2.7z', GREEN)}
      {line('M12.5 17a4.5 4.5 0 1 0 1.5-3.2', BLUE, 1.8)}
      {line('M13.5 10.8v3.2h3.2', BLUE, 1.8)}
    </>,
  ),
  'doc.crop': own(
    'Crop',
    <>
      {solid('M8 8h8v8H8z', SOFT)}
      {line('M6.5 1.8v15.7h15.7', INK, 2.2)}
      {line('M1.8 6.5h15.7v15.7', BLUE, 2.2)}
    </>,
  ),
  'doc.pictureHeight': own(
    'PictureHeight',
    <>
      {paper('M10 4h11v16H10z')}
      {line('M4.5 4.5v15M2 7l2.5-2.7L7 7M2 17l2.5 2.7L7 17', BLUE)}
    </>,
  ),
  'doc.pictureWidth': own(
    'PictureWidth',
    <>
      {paper('M4 3h16v11H4z')}
      {line('M4.5 19.5h15M7 17l-2.7 2.5L7 22M17 17l2.7 2.5L17 22', BLUE)}
    </>,
  ),
  'doc.drawTable': own(
    'DrawTable',
    <>
      {paper('M2.5 4h15v13h-15z')}
      {line('M2.5 8.5h15M2.5 12.8h15M10 4v13', SOFT)}
      {line('M20.5 10.5l-6.5 8', ORANGE, 3)}
      {line('M13.5 19.2l-.8 2 2-.9', INK)}
    </>,
  ),
  'doc.quickTables': own(
    'QuickTables',
    <>
      {paper('M2.5 3.5h15v14h-15z')}
      {solid('M3 4h14v3.5H3z', BLUE)}
      {line('M2.5 12.5h15M8 7.5v10M12.7 7.5v10', SOFT)}
      {solid('M19 9.5l-4.5 6.5h3l-1.5 5.5 5.5-7.5h-3.3z', ORANGE)}
    </>,
  ),
  'doc.quickParts': own(
    'QuickParts',
    <>
      {sheet}
      {solid('M7.5 5.5h4v4h-4z', BLUE)}
      {solid('M12.7 5.5h4v4h-4z', GREEN)}
      {solid('M7.5 10.7h4v4h-4z', ORANGE)}
      {line('M7.5 18h9', SOFT)}
    </>,
  ),
  'doc.wordArt': own(
    'WordArt',
    <>
      {line('M4 19L10.5 4.5 17 19M6.5 14h8', BLUE, 2.8)}
      {line('M20.5 4v5M18 6.5h5', ORANGE, 1.8)}
    </>,
  ),
  'doc.dropCap': own(
    'DropCap',
    <>
      {paper('M2.5 3h19v18h-19z')}
      {line('M5 12.5L8.2 5.5l3.2 7M6.2 10.2h4', BLUE, 1.8)}
      {line('M14 6h5M14 9h5M14 12h5M5 15.5h14M5 18.3h14', SOFT)}
    </>,
  ),
  'doc.signature': own(
    'Signature',
    <>
      {paper('M2.5 4h19v16h-19z')}
      {line('M5 13c2-6 4-6 3.5-1.5S11 13 12 10.5s2 2.5 4.5.5', BLUE, 1.8)}
      {line('M5 16.5h14', ORANGE)}
    </>,
  ),
  'doc.dateTime': own(
    'DateTime',
    <>
      {paper('M2.5 4.5h15v14h-15z')}
      {solid('M3 5h14v3.5H3z', BLUE)}
      {line('M6 2.5v3M14 2.5v3')}
      {line('M5.5 11.5h2M9 11.5h2M5.5 15h2', SOFT)}
      <circle cx="17.5" cy="17" r="4.7" fill={PAGE} stroke={ORANGE} />
      {line('M17.5 14.5V17l1.8 1.2', INK)}
    </>,
  ),
  'doc.object': own(
    'Object',
    <>
      {sheet}
      {solid('M8 9h12.5v10H8z', PAGE)}
      <path d="M8 9h12.5v10H8z" stroke={GREEN} />
      {solid('M8 9h12.5v2.8H8z', GREEN)}
      {line('M14 12v7M8 15.3h12.5', GREEN, 1)}
    </>,
  ),
  'doc.pictureBorder': own(
    'PictureBorder',
    <>
      {solid('M3 18.5h18v3H3z', BLUE)}
      {paper('M6 15.5l1-4L16.5 2l3 3L10 14.5z')}
      {line('M14 4.5l3 3', BLUE)}
    </>,
  ),
  'doc.pictureEffects': own(
    'PictureEffects',
    <>
      {solid('M7 7h15v14H7z', SOFT)}
      {paper('M3 3h15v14H3z')}
      {solid('M5 15l4-5.5 3 3.5 1.5-1.5L16 15z', GREEN)}
      <circle cx="13.5" cy="7" r="1.5" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'doc.altText': own(
    'AltText',
    <>
      {paper('M2.5 3h16v12h-16z')}
      {solid('M4.5 13l4-5.5 3 3.5 1.5-1.5 3 3.5z', GREEN)}
      <circle cx="14" cy="6.5" r="1.4" fill={ORANGE} stroke={ORANGE} />
      {paper('M8.5 13.5h13v7.5h-13z')}
      {line('M11 16h8M11 18.5h5', BLUE)}
    </>,
  ),
};
