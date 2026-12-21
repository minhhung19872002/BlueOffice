// BlueOffice's own full-colour ribbon icons (source "bluestar" in SOURCES.md): a white page or
// object with a dark outline and solid accents in blue, green and orange, the drawing style of
// desktop word processors' ribbons (owner's decision 2026-11-15, docs/ui/REPORT.md). Shapes are
// drawn from scratch on a 24×24 grid with plain geometric metaphors — none is traced from, or
// modelled on, another product's icon. Colours come from `--bo-ic-*` (theme.css): dark theme
// darkens the page, high contrast and forced colours draw everything in the text colour.
import type { IconDrawingProps, IconSpec } from './types';

const PAGE = 'var(--bo-ic-page)';
const INK = 'var(--bo-ic-ink)';
const BLUE = 'var(--bo-ic-blue)';
const GREEN = 'var(--bo-ic-green)';
const ORANGE = 'var(--bo-ic-orange)';
const SOFT = 'var(--bo-ic-soft)';

function frame(children: React.ReactNode, label: string) {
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
  Drawing.displayName = label;
  return Drawing;
}

const own = (svg: IconSpec['svg']): IconSpec => ({ svg, source: 'bluestar' });

/** A portrait sheet with a folded top-right corner (x 5–19, y 2.5–21.5). */
const SHEET = 'M5.5 2.5h9.5l4 4v15h-13.5z';
const FOLD = 'M15 2.5v4h4';
const sheet = (
  <>
    <path d={SHEET} fill={PAGE} />
    <path d={FOLD} />
  </>
);

export const COLOR_ICONS: Record<string, IconSpec> = {
  'insert.table': own(
    frame(
      <>
        <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
        <path d="M3 5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v3.5H3z" fill={BLUE} stroke={BLUE} />
        <path d="M3 13h18M3 16.5h18M9 8.5V20M15 8.5V20" />
        <rect x="3" y="4" width="18" height="16" rx="1" />
      </>,
      'ColorTable',
    ),
  ),
  'insert.image': own(
    frame(
      <>
        <rect x="2.5" y="4" width="19" height="16" rx="1.5" fill={PAGE} />
        <path d="M3.5 19l6-7 4.5 5 2.5-2.5 4 4.5z" fill={GREEN} stroke={GREEN} />
        <circle cx="16.5" cy="8.5" r="2" fill={ORANGE} stroke={ORANGE} />
        <rect x="2.5" y="4" width="19" height="16" rx="1.5" />
      </>,
      'ColorPicture',
    ),
  ),
  'insert.onlineVideo': own(
    frame(
      <>
        <rect x="2.5" y="4.5" width="19" height="13" rx="1.5" fill={PAGE} />
        <path d="M10 8.5v5.5l5-2.75z" fill={BLUE} stroke={BLUE} />
        <path d="M8 20.5h8M12 17.5v3" />
      </>,
      'ColorOnlineVideo',
    ),
  ),
  'insert.link': own(
    frame(
      <>
        <path d="M10 14l4-4" stroke={INK} strokeWidth={2} />
        <path d="M8.5 11.5l-2 2a3.2 3.2 0 0 0 4.5 4.5l2-2" stroke={BLUE} strokeWidth={2.4} />
        <path d="M15.5 12.5l2-2a3.2 3.2 0 0 0-4.5-4.5l-2 2" stroke={BLUE} strokeWidth={2.4} />
      </>,
      'ColorLink',
    ),
  ),
  'insert.bookmark': own(
    frame(
      <>
        {sheet}
        <path d="M8.5 2.5v9l2.25-1.75L13 11.5v-9z" fill={BLUE} stroke={BLUE} />
        <path d="M8.5 15h7M8.5 18h5" />
      </>,
      'ColorBookmark',
    ),
  ),
  'references.crossReference': own(
    frame(
      <>
        {sheet}
        <path d="M8 10h6M8 13h4" />
        <path d="M9 18h7.5M14 15.5l2.5 2.5-2.5 2.5" stroke={BLUE} strokeWidth={1.8} />
      </>,
      'ColorCrossReference',
    ),
  ),
  'review.newComment': own(
    frame(
      <>
        <path
          d="M3.5 4.5h15a1 1 0 0 1 1 1V15a1 1 0 0 1-1 1H10l-4.5 4v-4h-2a1 1 0 0 1-1-1V5.5a1 1 0 0 1 1-1z"
          fill={PAGE}
        />
        <circle cx="18" cy="16.5" r="4.5" fill={GREEN} stroke={GREEN} />
        <path d="M18 14.3v4.4M15.8 16.5h4.4" stroke={PAGE} strokeWidth={1.6} />
      </>,
      'ColorNewComment',
    ),
  ),
  'insert.textBox': own(
    frame(
      <>
        <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
        <path d="M7 8h10M12 8v9" stroke={BLUE} strokeWidth={2.2} />
        <rect x="3" y="4" width="18" height="16" rx="1" strokeDasharray="2 1.6" />
      </>,
      'ColorTextBox',
    ),
  ),
  'insert.coverPage': own(
    frame(
      <>
        {sheet}
        <path d="M5.5 7.5H19v6H5.5z" fill={BLUE} stroke={BLUE} />
        <path d="M8 17h8M8 19h5" />
      </>,
      'ColorCoverPage',
    ),
  ),
  'insert.blankPage': own(
    frame(
      <>
        {sheet}
        <circle cx="16.5" cy="17" r="4.5" fill={GREEN} stroke={GREEN} />
        <path d="M16.5 14.8v4.4M14.3 17h4.4" stroke={PAGE} strokeWidth={1.6} />
      </>,
      'ColorBlankPage',
    ),
  ),
  'insert.pageBreak': own(
    frame(
      <>
        <path d="M5.5 2.5h13v7h-13z" fill={PAGE} />
        <path d="M5.5 21.5v-7h13v7" fill={PAGE} />
        <path d="M3 12h2M7.5 12h3M13.5 12h3M19 12h2" stroke={BLUE} strokeWidth={1.8} />
      </>,
      'ColorPageBreak',
    ),
  ),
  'insert.shapes': own(
    frame(
      <>
        <rect x="10" y="10" width="11" height="10" rx="1" fill={BLUE} stroke={BLUE} />
        <circle cx="8.5" cy="8.5" r="5.5" fill={ORANGE} stroke={ORANGE} fillOpacity={0.9} />
      </>,
      'ColorShapes',
    ),
  ),
  'insert.icon': own(
    frame(
      <>
        <path
          d="M9 3l1.6 3.4 3.7.5-2.7 2.6.7 3.7L9 11.4l-3.3 1.8.7-3.7-2.7-2.6 3.7-.5z"
          fill={ORANGE}
          stroke={ORANGE}
        />
        <circle cx="16.5" cy="16.5" r="4.5" fill={BLUE} stroke={BLUE} />
        <path d="M14.8 16.6l1.2 1.2 2.4-2.6" stroke={PAGE} strokeWidth={1.5} />
      </>,
      'ColorIcons',
    ),
  ),
  'insert.smartart': own(
    frame(
      <>
        <rect x="8.5" y="2.5" width="7" height="5" rx="1" fill={BLUE} stroke={BLUE} />
        <rect x="2.5" y="15.5" width="7" height="5" rx="1" fill={GREEN} stroke={GREEN} />
        <rect x="14.5" y="15.5" width="7" height="5" rx="1" fill={GREEN} stroke={GREEN} />
        <path d="M12 7.5v4M6 15.5v-4h12v4" />
      </>,
      'ColorSmartArt',
    ),
  ),
  'insert.chart': own(
    frame(
      <>
        <path d="M5 20.5V12h3.5v8.5z" fill={BLUE} stroke={BLUE} />
        <path d="M10.5 20.5V5h3.5v15.5z" fill={GREEN} stroke={GREEN} />
        <path d="M16 20.5v-11h3.5v11z" fill={ORANGE} stroke={ORANGE} />
        <path d="M3 20.5h18" />
      </>,
      'ColorChart',
    ),
  ),
  'insert.header': own(
    frame(
      <>
        {sheet}
        <path d="M7.5 5.5h6.5v3H7.5z" fill={BLUE} stroke={BLUE} />
        <path d="M8 13h8M8 16h8M8 19h5" stroke={SOFT} />
      </>,
      'ColorHeader',
    ),
  ),
  'insert.footer': own(
    frame(
      <>
        {sheet}
        <path d="M8 6h6M8 9h8M8 12h8" stroke={SOFT} />
        <path d="M7.5 16h9v3h-9z" fill={BLUE} stroke={BLUE} />
      </>,
      'ColorFooter',
    ),
  ),
  'insert.pageNumber': own(
    frame(
      <>
        {sheet}
        <path
          d="M10 12.5l-1 7M13.5 12.5l-1 7M8 14.5h6.5M7.5 17.5h6.5"
          stroke={BLUE}
          strokeWidth={1.6}
        />
      </>,
      'ColorPageNumber',
    ),
  ),
  'insert.equation': own(
    frame(<path d="M17.5 5H6.5l6 7-6 7h11" stroke={BLUE} strokeWidth={2.2} />, 'ColorEquation'),
  ),
  'insert.symbol': own(
    frame(
      <path d="M5 19.5h4.5v-2a6.5 6.5 0 1 1 5 0v2H19" stroke={BLUE} strokeWidth={2.2} />,
      'ColorSymbol',
    ),
  ),
  'edit.paste': own(
    frame(
      <>
        <rect x="3.5" y="4" width="12" height="16.5" rx="1.5" fill={ORANGE} stroke={ORANGE} />
        <path d="M7 4V3a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v1h1v2.5H6V4z" fill={PAGE} />
        <path d="M10 9.5h7l3.5 3.5v8.5H10z" fill={PAGE} />
        <path d="M12.5 15h5.5M12.5 18h5.5" stroke={BLUE} />
      </>,
      'ColorPaste',
    ),
  ),
  'edit.cut': own(
    frame(
      <>
        <path d="M9 9.5L18.5 3M15 9.5L5.5 3" />
        <circle cx="7" cy="17" r="3.2" stroke={BLUE} strokeWidth={2} />
        <circle cx="17" cy="17" r="3.2" stroke={BLUE} strokeWidth={2} />
        <path d="M9.2 14.6L15 9.5M14.8 14.6L9 9.5" />
      </>,
      'ColorCut',
    ),
  ),
  'edit.copy': own(
    frame(
      <>
        <path d="M4 2.5h9l3 3V17H4z" fill={PAGE} />
        <path d="M8 7h9l3 3v11.5H8z" fill={PAGE} />
        <path d="M11 13h6M11 16h6M11 19h4" stroke={BLUE} />
      </>,
      'ColorCopy',
    ),
  ),
  'format.painter': own(
    frame(
      <>
        <path d="M4 3.5h13v5H4z" fill={ORANGE} stroke={ORANGE} />
        <path d="M17 6h2.5v5.5h-8V14" />
        <rect x="9.5" y="14" width="4" height="7.5" rx="1" fill={INK} />
      </>,
      'ColorFormatPainter',
    ),
  ),
  'edit.find': own(
    frame(
      <>
        <circle cx="10" cy="10" r="6.5" fill={SOFT} fillOpacity={0.45} />
        <path d="M15 15l5.5 5.5" stroke={BLUE} strokeWidth={2.6} />
      </>,
      'ColorFind',
    ),
  ),
  'edit.replace': own(
    frame(
      <>
        <path d="M3 5.5h8M3 9h6" />
        <path d="M13 15h8M13 18.5h6" />
        <path d="M14 4.5a5 5 0 0 1 5 5v2" stroke={BLUE} strokeWidth={1.8} />
        <path d="M17 9.5l2 2.5 2-2.5" stroke={BLUE} strokeWidth={1.8} />
      </>,
      'ColorReplace',
    ),
  ),
  'edit.selectAll': own(
    frame(
      <>
        <rect x="3" y="3" width="15" height="13" rx="1" strokeDasharray="2 1.8" />
        <path d="M12 10l8.5 3.2-3.7 1.3-1.3 3.7z" fill={BLUE} stroke={BLUE} />
      </>,
      'ColorSelect',
    ),
  ),
  'edit.dictate': own(
    frame(
      <>
        <rect x="9" y="2.5" width="6" height="11.5" rx="3" fill={BLUE} stroke={BLUE} />
        <path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5v4M8.5 21.5h7" />
      </>,
      'ColorDictate',
    ),
  ),
  'review.editor': own(
    frame(
      <>
        {sheet}
        <path d="M8 9h7M8 12h5" stroke={SOFT} />
        <path d="M8.5 16.5l2.5 2.5 5-5.5" stroke={GREEN} strokeWidth={2.2} />
      </>,
      'ColorEditor',
    ),
  ),
};
