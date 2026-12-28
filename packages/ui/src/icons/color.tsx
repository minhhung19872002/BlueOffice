// BlueOffice's own full-colour ribbon icons (source "bluestar" in SOURCES.md): a white page or
// object with a dark outline and solid accents in blue, green and orange, the drawing style of
// desktop word processors' ribbons (owner's decision 2026-11-15, docs/ui/REPORT.md). Shapes are
// drawn from scratch on a 24×24 grid with plain geometric metaphors — none is traced from, or
// modelled on, another product's icon. Colours come from `--bo-ic-*` (theme.css): dark theme
// darkens the page, high contrast and forced colours draw everything in the text colour.
import { DOC_COLOR_ICONS } from './color-doc';
import { FILE_COLOR_ICONS } from './color-file';
import { INK_COLOR_ICONS } from './color-ink';
import { SLIDE_COLOR_ICONS } from './color-slide';
import type { IconDrawingProps, IconSpec } from './types';

export const PAGE = 'var(--bo-ic-page)';
export const INK = 'var(--bo-ic-ink)';
export const BLUE = 'var(--bo-ic-blue)';
export const GREEN = 'var(--bo-ic-green)';
export const ORANGE = 'var(--bo-ic-orange)';
export const SOFT = 'var(--bo-ic-soft)';

export function frame(children: React.ReactNode, label: string) {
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

export const own = (svg: IconSpec['svg']): IconSpec => ({ svg, source: 'bluestar' });

/** A portrait sheet with a folded top-right corner (x 5–19, y 2.5–21.5). */
const SHEET = 'M5.5 2.5h9.5l4 4v15h-13.5z';
const FOLD = 'M15 2.5v4h4';
const sheet = (
  <>
    <path d={SHEET} fill={PAGE} />
    <path d={FOLD} />
  </>
);

/** The clipboard behind what is pasted. */
const CLIPBOARD = (
  <>
    <rect x="3.5" y="4" width="12" height="16.5" rx="1.5" fill={ORANGE} stroke={ORANGE} />
    <path d="M7 4V3a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v1h1v2.5H6V4z" fill={PAGE} />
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
  'paste.keep': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M11 14.5l5-5 3 3-5 5-3.5.5z" fill={ORANGE} />
        <path d="M9.5 21.5h11" stroke={BLUE} strokeWidth={2} />
      </>,
      'ColorPasteKeep',
    ),
  ),
  'paste.styles': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M10 9.5h10.5v12H10z" fill={PAGE} />
        <path d="M12 12.5h6.5" stroke={BLUE} strokeWidth={2.2} />
        <path d="M12 15.8h6.5M12 18.6h4.5" />
      </>,
      'ColorPasteStyles',
    ),
  ),
  'paste.merge': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M10 9.5h10.5v12H10z" fill={PAGE} />
        <path d="M12 15.5h6.5M15.8 12.5l3 3-3 3" stroke={BLUE} strokeWidth={2} />
      </>,
      'ColorPasteMerge',
    ),
  ),
  'paste.text': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M10 9.5h10.5v12H10z" fill={PAGE} />
        <path d="M12.6 18.8l2.7-6.8 2.7 6.8M13.5 16.6h3.6" />
      </>,
      'ColorPasteText',
    ),
  ),
  'paste.picture': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M10 9.5h11v12H10z" fill={PAGE} />
        <path d="M10.5 20.5l3.5-4.5 2.5 2.6 1.5-1.6 2.5 3.5z" fill={BLUE} stroke={BLUE} />
        <circle cx="17.8" cy="12.8" r="1.2" fill={ORANGE} stroke={ORANGE} />
      </>,
      'ColorPastePicture',
    ),
  ),
  'paste.values': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M9.5 9.5h11.5v12H9.5z" fill={PAGE} />
        <path d="M12.2 13.4l1.4-1v6.4" />
        <path d="M16 13.6a1.4 1.4 0 0 1 2.7.6c0 1.6-2.8 2.6-2.8 4.6h2.9" stroke={BLUE} />
      </>,
      'ColorPasteValues',
    ),
  ),
  'paste.formulas': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M9.5 9.5h11.5v12H9.5z" fill={PAGE} />
        <path d="M15.2 12.3c-1.6-.6-2.2.4-2.4 1.8l-.8 5M11.6 15h3" />
        <path d="M16 15.4l2.8 3.4M18.8 15.4L16 18.8" stroke={BLUE} />
      </>,
      'ColorPasteFormulas',
    ),
  ),
  'paste.transpose': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M9.5 9.5h11.5v12H9.5z" fill={PAGE} />
        <path d="M12 12.5h3v3h-3z" fill={BLUE} stroke={BLUE} />
        <path d="M17.5 12.5c1.6 1.4 1.6 4.8-1.6 6.3M17.9 19.2l-2.2-.3.6-2.1" />
      </>,
      'ColorPasteTranspose',
    ),
  ),
  'paste.formats': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M9.5 9.5h11.5v12H9.5z" fill={PAGE} />
        <path d="M12 12.5h6.5v2.8H12z" fill={BLUE} stroke={BLUE} />
        <path d="M15.2 15.3v4" strokeWidth={2} />
      </>,
      'ColorPasteFormats',
    ),
  ),
  'paste.link': own(
    frame(
      <>
        {CLIPBOARD}
        <path d="M9.5 9.5h11.5v12H9.5z" fill={PAGE} />
        <path
          d="M14 17.3h-1a1.8 1.8 0 0 1 0-3.6h1M16.5 13.7h1a1.8 1.8 0 0 1 0 3.6h-1M13.7 15.5h3.1"
          stroke={BLUE}
          strokeWidth={1.8}
        />
      </>,
      'ColorPasteLink',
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
  // The Editor button (spelling and grammar of the document).
  'review.spellingDialog': own(
    frame(
      <>
        {sheet}
        <path d="M8 9h7M8 12h5" stroke={SOFT} />
        <path d="M8.5 16.5l2.5 2.5 5-5.5" stroke={GREEN} strokeWidth={2.2} />
      </>,
      'ColorEditor',
    ),
  ),
  'format.growStep': own(
    frame(
      <>
        <path d="M3 19L8.5 5.5h1L15 19M5.2 14h7.6" strokeWidth={1.9} />
        <path d="M15.5 8l3-4 3 4z" fill={BLUE} stroke={BLUE} />
      </>,
      'ColorGrowFont',
    ),
  ),
  'format.shrinkStep': own(
    frame(
      <>
        <path d="M4 19l4.5-11h1L14 19M5.8 15h6.4" strokeWidth={1.9} />
        <path d="M15.5 4.5l3 4 3-4z" fill={BLUE} stroke={BLUE} />
      </>,
      'ColorShrinkFont',
    ),
  ),
  'format.clear': own(
    frame(
      <>
        <path d="M3 16L8 3.5h1L14 16M5 11.5h7" strokeWidth={1.9} />
        <path d="M10.5 17.5l6-6 5 5-4 4h-4z" fill={ORANGE} stroke={ORANGE} />
        <path d="M13.5 14.5l5 5" stroke={PAGE} />
      </>,
      'ColorClearFormat',
    ),
  ),
  'format.subscript': own(
    frame(
      <>
        <path d="M3 5l9 11M12 5L3 16" strokeWidth={1.9} />
        <path d="M16 15.5a2.2 2.2 0 1 1 4 1.3L16 21h4.5" stroke={BLUE} strokeWidth={1.9} />
      </>,
      'ColorSubscript',
    ),
  ),
  'format.superscript': own(
    frame(
      <>
        <path d="M3 8l9 11M12 8L3 19" strokeWidth={1.9} />
        <path d="M16 5a2.2 2.2 0 1 1 4 1.3l-4 4.2h4.5" stroke={BLUE} strokeWidth={1.9} />
      </>,
      'ColorSuperscript',
    ),
  ),
  'format.textEffects': own(
    frame(
      <>
        <path
          d="M4 20L10.5 4h3L20 20h-3.6l-1.5-4H9.1l-1.5 4zM10.2 13h3.6L12 8z"
          fill={PAGE}
          stroke={BLUE}
          strokeWidth={1.7}
        />
      </>,
      'ColorTextEffects',
    ),
  ),
  // Home › Styles when it is folded: a letter and the brush that gives it a style.
  'styles.gallery': own(
    frame(
      <>
        <path d="M2.5 18.5L8.6 4h1.8l3.4 8M5.2 13h6.6" stroke={BLUE} strokeWidth={2.2} />
        <path d="M21.5 6.5l-6.6 8.2" strokeWidth={2.6} />
        <path
          d="M14.2 14.6c1.7.2 2.6 1.4 2.4 3-.3 2-2.700 3-5.600 2.700 1.500-.8 1.100-1.900 1.300-3.200.2-1.400.8-2.300 1.900-2.500z"
          fill={ORANGE}
          stroke={ORANGE}
        />
      </>,
      'ColorStyles',
    ),
  ),
  'format.highlighter': own(
    frame(
      <>
        <path d="M9.5 12.5l8-9 4 3.5-8 9z" fill={PAGE} />
        <path d="M9.5 12.5l4 3.5-2.5 2.5H5.5z" fill={ORANGE} stroke={ORANGE} />
        <path d="M3 11V5M1.8 5h2.4M1.8 11h2.4" />
      </>,
      'ColorHighlighter',
    ),
  ),
  'format.fontColor': own(
    frame(
      <>
        <path d="M5 19L11.3 4h1.4L19 19M7.4 13.8h9.2" strokeWidth={2.1} />
      </>,
      'ColorFontColor',
    ),
  ),
  'format.bullets': own(
    frame(
      <>
        <path d="M9.5 5.5H21M9.5 12H21M9.5 18.5H21" />
        <path
          d="M3 4h3v3H3zM3 10.5h3v3H3zM3 17h3v3H3z"
          fill={BLUE}
          stroke={BLUE}
          strokeWidth={0.8}
        />
      </>,
      'ColorBullets',
    ),
  ),
  'format.numbering': own(
    frame(
      <>
        <path d="M10.5 5.5H21M10.5 12H21M10.5 18.5H21" />
        <path
          d="M3.5 4L5 3v5M3.2 11a1.5 1.5 0 1 1 2.6 1L3.2 14.6h3M3.3 17.3h2.6l-1.4 1.7a1.4 1.4 0 1 1-1.4 2"
          stroke={BLUE}
          strokeWidth={1.4}
        />
      </>,
      'ColorNumbering',
    ),
  ),
  'format.multilevel': own(
    frame(
      <>
        <path d="M8 5H21M12 12H21M16 19H21" />
        <path
          d="M3 3.5h3v3H3zM7 10.5h3v3H7zM11 17.5h3v3h-3z"
          fill={BLUE}
          stroke={BLUE}
          strokeWidth={0.8}
        />
      </>,
      'ColorMultilevel',
    ),
  ),
  'format.outdent': own(
    frame(
      <>
        <path d="M3 4H21M12.5 9.3H21M12.5 14.7H21M3 20H21" />
        <path d="M9.5 12H3M5.7 9.2L3 12l2.7 2.8" stroke={BLUE} strokeWidth={2} />
      </>,
      'ColorOutdent',
    ),
  ),
  'format.indent': own(
    frame(
      <>
        <path d="M3 4H21M12.5 9.3H21M12.5 14.7H21M3 20H21" />
        <path d="M3 12h6.5M6.8 9.2L9.5 12l-2.7 2.8" stroke={BLUE} strokeWidth={2} />
      </>,
      'ColorIndent',
    ),
  ),
  'format.sort': own(
    frame(
      <>
        <path d="M3.5 10.5L6.6 3h.8l3.1 7.5M4.6 8h4.8" stroke={BLUE} strokeWidth={1.7} />
        <path d="M4 14h6l-6 7h6" stroke={ORANGE} strokeWidth={1.7} />
        <path d="M17 3v17M13.8 16.8L17 20.5l3.2-3.7" />
      </>,
      'ColorSort',
    ),
  ),
  'format.spacing': own(
    frame(
      <>
        <path d="M11 5H21M11 12H21M11 19H21" />
        <path
          d="M5 4v16M2.5 6.8L5 4l2.5 2.8M2.5 17.2L5 20l2.5-2.8"
          stroke={BLUE}
          strokeWidth={1.8}
        />
      </>,
      'ColorSpacing',
    ),
  ),
  'format.shading': own(
    frame(
      <>
        <path d="M4 12.5L11.5 5l7 7-7 7z" fill={PAGE} />
        <path d="M4.6 12.5h13.4l-6.5 6.5z" fill={SOFT} stroke="none" />
        <path d="M4 12.5L11.5 5l7 7-7 7zM9.5 2.5l4 4" />
        <path
          d="M21 15.5c1.2 1.8 1.4 2.6 1.2 3.3a1.3 1.3 0 0 1-2.4 0c-.2-.7 0-1.5 1.2-3.3z"
          fill={BLUE}
          stroke={BLUE}
          strokeWidth={0.8}
        />
      </>,
      'ColorShading',
    ),
  ),
  'format.bottomBorder': own(
    frame(
      <>
        <path d="M4 4h16M4 12h16M4 4v14M12 4v14M20 4v14" stroke={SOFT} strokeDasharray="1.5 2.5" />
        <path d="M3.5 20h17" strokeWidth={2.2} />
      </>,
      'ColorBottomBorder',
    ),
  ),
  ...DOC_COLOR_ICONS,
  ...FILE_COLOR_ICONS,
  ...INK_COLOR_ICONS,
  ...SLIDE_COLOR_ICONS,
};
