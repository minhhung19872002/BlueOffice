// Full-colour icons of the BlueSheet ribbon, in the drawing style of `color.tsx`: own shapes on
// a 24×24 grid from plain geometric metaphors, none traced from another product's icon. Ids the
// other apps show too are drawn under a `sheet.` name, so their ribbons keep their icons.
import type { ReactNode } from 'react';
import { BLUE, frame, GREEN, INK, ORANGE, own, PAGE, SOFT } from './color';
import type { IconSpec } from './types';

const icon = (label: string, drawing: ReactNode): IconSpec => own(frame(drawing, label));

/** A small worksheet: outline, one column line and two row lines. */
const cells = (
  <>
    <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
    <path d="M3 9.3h18M3 14.7h18M9 4v16M15 4v16" stroke={SOFT} />
    <rect x="3" y="4" width="18" height="16" rx="1" />
  </>
);
/** The worksheet kept to the top left, room for a badge at the bottom right. */
const cellsBadge = (
  <>
    <rect x="2.5" y="3" width="16" height="14" rx="1" fill={PAGE} />
    <path d="M2.5 7.7h16M2.5 12.3h16M7.8 3v14M13.2 3v14" stroke={SOFT} />
    <rect x="2.5" y="3" width="16" height="14" rx="1" />
  </>
);
/** A small report: a header row and a label column in colour. */
const report = (
  <>
    <rect x="2.5" y="3" width="16" height="14" rx="1" fill={PAGE} />
    <path d="M2.5 3h16v4H7.5v10h-5z" fill={BLUE} stroke={BLUE} fillOpacity={0.85} />
    <path d="M7.5 12h11M13 7v10" stroke={SOFT} />
    <rect x="2.5" y="3" width="16" height="14" rx="1" />
  </>
);
/** Text lines of a report, the `strong` ones as totals. */
const lines = (strong: number[]) =>
  [4.5, 8.5, 12.5, 16.5, 20].map((y, i) => (
    <path
      key={y}
      d={strong.includes(i) ? `M4 ${y}h16` : `M7 ${y}h13`}
      stroke={strong.includes(i) ? BLUE : SOFT}
      strokeWidth={strong.includes(i) ? 2.4 : 1.6}
    />
  ));
const page = <path d="M5.5 2.5H15l4 4v15H5.5zM15 2.5v4h4" fill={PAGE} />;
/** Axes of the chart icons. */
const axes = <path d="M3.5 3.5v17h17" />;
const funnel = 'M3.5 4h13l-5 6v7l-3-1.8V10z';
const bubble =
  'M4 4h15a1 1 0 0 1 1 1v9.5a1 1 0 0 1-1 1h-8L6.5 20v-4.5H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z';
const windowAt = (x: number, y: number, w: number, h: number) => (
  <>
    <rect x={x} y={y} width={w} height={h} rx="1" fill={PAGE} />
    <path d={`M${x} ${y + 1}h${w}v2.2h-${w}z`} fill={BLUE} stroke={BLUE} />
    <rect x={x} y={y} width={w} height={h} rx="1" />
  </>
);
const cross = (x: number, y: number) => (
  <path d={`M${x} ${y}l5 5M${x + 5} ${y}l-5 5`} stroke={ORANGE} strokeWidth={2.2} />
);
const padlock = (
  <>
    <path d="M15.2 15v-1.8a2.3 2.3 0 0 1 4.6 0V15" />
    <rect x="13.5" y="15" width="8" height="6.5" rx="1" fill={ORANGE} stroke={ORANGE} />
  </>
);
/** A function book: a coloured cover, a page edge and a sign in the page colour. */
const book = (color: string, sign: ReactNode) => (
  <>
    <path d="M4.5 3h14a1 1 0 0 1 1 1v16.5h-15z" fill={color} stroke={color} />
    <path d="M7.5 3v17.5" stroke={PAGE} strokeWidth={1.2} />
    <g stroke={PAGE} strokeWidth={1.7}>
      {sign}
    </g>
  </>
);

export const SHEET_COLOR_ICONS: Record<string, IconSpec> = {
  // ---------------------------------------------------------------- Home
  'format.fontGrow': icon(
    'ColorSheetGrowFont',
    <>
      <path d="M3 19L8.5 5.5h1L15 19M5.2 14h7.6" strokeWidth={1.9} />
      <path d="M15.5 8l3-4 3 4z" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'format.fontShrink': icon(
    'ColorSheetShrinkFont',
    <>
      <path d="M4 19l4.5-11h1L14 19M5.8 15h6.4" strokeWidth={1.9} />
      <path d="M15.5 4.5l3 4 3-4z" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'format.bordersLast': icon(
    'ColorSheetBorders',
    <>
      <path d="M4 4h16M4 12h16M4 4v14M12 4v14M20 4v14" stroke={SOFT} strokeDasharray="1.5 2.5" />
      <path d="M3.5 20h17" strokeWidth={2.2} />
    </>,
  ),
  'format.fillColorLast': icon(
    'ColorSheetFill',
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
  ),
  'format.alignTop': icon(
    'ColorSheetAlignTop',
    <>
      <path d="M3 3.5h18" stroke={BLUE} strokeWidth={2} />
      <path d="M5 8h14M7.5 12h9" />
    </>,
  ),
  'format.alignMiddle': icon(
    'ColorSheetAlignMiddle',
    <>
      <path d="M3 12h18" stroke={BLUE} strokeWidth={2} />
      <path d="M6 7.5h12M6 16.5h12" />
    </>,
  ),
  'format.alignBottom': icon(
    'ColorSheetAlignBottom',
    <>
      <path d="M3 20.5h18" stroke={BLUE} strokeWidth={2} />
      <path d="M5 16h14M7.5 12h9" />
    </>,
  ),
  'format.orientation': icon(
    'ColorSheetOrientation',
    <>
      <path d="M4 15.5L9.5 4.5l1 .2L14 17M6 12h6.3" transform="rotate(-20 9 11)" />
      <path d="M9 21.5L21 9.5M16.5 9.5H21V14" stroke={BLUE} strokeWidth={1.8} />
    </>,
  ),
  'format.indentDec': icon(
    'ColorSheetOutdent',
    <>
      <path d="M3 4H21M12.5 9.3H21M12.5 14.7H21M3 20H21" />
      <path d="M9.5 12H3M5.7 9.2L3 12l2.7 2.8" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'format.indentInc': icon(
    'ColorSheetIndent',
    <>
      <path d="M3 4H21M12.5 9.3H21M12.5 14.7H21M3 20H21" />
      <path d="M3 12h6.5M6.8 9.2L9.5 12l-2.7 2.8" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'format.wrap': icon(
    'ColorSheetWrap',
    <>
      <path d="M3 5h18M3 19h7" />
      <path
        d="M3 12h14.5a3.5 3.5 0 0 1 0 7H14M16.3 16.5L13.8 19l2.5 2.5"
        stroke={BLUE}
        strokeWidth={1.8}
      />
    </>,
  ),
  'format.mergeCenter': icon(
    'ColorSheetMerge',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path d="M3 8.5h18M3 15.5h18M12 4v4.5M12 15.5V20" />
      <path d="M5.5 12h13M7.5 10l-2 2 2 2M16.5 10l2 2-2 2" stroke={BLUE} strokeWidth={1.7} />
    </>,
  ),
  'format.currency': icon(
    'ColorSheetCurrency',
    <>
      <rect x="2.5" y="5" width="19" height="11.5" rx="1.2" fill={PAGE} />
      <circle cx="12" cy="10.75" r="3" fill={GREEN} stroke={GREEN} />
      <path d="M5.5 8v0M18.5 13.5v0" strokeWidth={2} />
      <path d="M4.5 19.5h15" stroke={GREEN} strokeWidth={1.8} />
    </>,
  ),
  'format.percent': icon(
    'ColorSheetPercent',
    <>
      <path d="M18.5 4.5L5.5 19.5" strokeWidth={2} />
      <circle cx="6.8" cy="7.3" r="3" strokeWidth={2} />
      <circle cx="17.2" cy="16.7" r="3" strokeWidth={2} />
    </>,
  ),
  'format.comma': icon(
    'ColorSheetComma',
    <path
      d="M12 5.5a3.3 3.3 0 1 0 1.3 6.3c-.2 2.6-1.4 4.5-3.6 6.2 4-1.3 6.3-4.6 6.3-8.7a3.9 3.9 0 0 0-4-3.8z"
      fill={INK}
      strokeWidth={1}
    />,
  ),
  'format.decimalInc': icon(
    'ColorSheetMoreDecimals',
    <>
      <path d="M11 4H3.5M6 1.8L3.5 4 6 6.2" stroke={BLUE} strokeWidth={1.8} />
      <rect x="15.5" y="2.5" width="5" height="7.5" rx="2.5" />
      <rect x="8.5" y="13.5" width="5" height="7.5" rx="2.5" />
      <rect x="16" y="13.5" width="5" height="7.5" rx="2.5" />
      <path d="M13 9.8v0M5.5 20.8v0" strokeWidth={2.4} />
    </>,
  ),
  'format.decimalDec': icon(
    'ColorSheetFewerDecimals',
    <>
      <rect x="8.5" y="2.5" width="5" height="7.5" rx="2.5" />
      <rect x="16" y="2.5" width="5" height="7.5" rx="2.5" />
      <rect x="16" y="13.5" width="5" height="7.5" rx="2.5" />
      <path d="M5.5 9.8v0M13.3 20.8v0" strokeWidth={2.4} />
      <path d="M3 17h7.5M8 14.8l2.5 2.2L8 19.2" stroke={BLUE} strokeWidth={1.8} />
    </>,
  ),
  'format.conditionalMenu': icon(
    'ColorConditionalFormat',
    <>
      {cells}
      <path d="M4 5h4.2v3.6H4z" fill={ORANGE} stroke={ORANGE} />
      <path d="M4 10h9.5v4H4z" fill={BLUE} stroke={BLUE} />
      <path d="M4 15.4h6.5V19H4z" fill={GREEN} stroke={GREEN} />
      <rect x="3" y="4" width="18" height="16" rx="1" />
    </>,
  ),
  'sheet.formatTable': icon(
    'ColorFormatTable',
    <>
      {cellsBadge}
      <path d="M2.5 4a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v3.5h-16z" fill={BLUE} stroke={BLUE} />
      <path d="M21 10.5l-6 6" strokeWidth={2.2} />
      <path
        d="M15.3 15.5l2 2c-.8 2.6-2.8 3.8-6 3.7 1.3-1 1.3-2 1.5-3.2a2.3 2.3 0 0 1 2.5-2.5z"
        fill={ORANGE}
        stroke={ORANGE}
      />
    </>,
  ),
  'format.cellStyles': icon(
    'ColorCellStyles',
    <>
      <rect x="3" y="4" width="8" height="7" rx="1" fill={GREEN} stroke={GREEN} />
      <rect x="13" y="4" width="8" height="7" rx="1" fill={ORANGE} stroke={ORANGE} />
      <rect x="3" y="13" width="8" height="7" rx="1" fill={PAGE} />
      <rect x="13" y="13" width="8" height="7" rx="1" fill={BLUE} stroke={BLUE} />
      <path d="M5.5 16.5h3" />
    </>,
  ),
  'cells.insert': icon(
    'ColorInsertCells',
    <>
      <rect x="3" y="3" width="18" height="5" rx=".8" fill={PAGE} />
      <rect x="10" y="9.5" width="11" height="5" rx=".8" fill={BLUE} stroke={BLUE} />
      <rect x="3" y="16" width="18" height="5" rx=".8" fill={PAGE} />
      <path d="M12 3v5M12 16v5" />
      <path d="M7.5 12H2.8M5 9.8L2.8 12 5 14.2" stroke={GREEN} strokeWidth={1.9} />
    </>,
  ),
  'cells.delete': icon(
    'ColorDeleteCells',
    <>
      <rect x="3" y="3" width="18" height="5" rx=".8" fill={PAGE} />
      <rect x="3" y="9.5" width="10" height="5" rx=".8" fill={SOFT} />
      <rect x="3" y="16" width="18" height="5" rx=".8" fill={PAGE} />
      <path d="M12 3v5M12 16v5" />
      {cross(15.5, 9.5)}
    </>,
  ),
  'cells.formatMenu': icon(
    'ColorFormatCells',
    <>
      <rect x="3" y="8" width="18" height="13" rx="1" fill={PAGE} />
      <path d="M8.5 12h7v4.5h-7z" fill={BLUE} stroke={BLUE} />
      <path d="M3 12h18M3 16.5h18M8.5 8v13M15.5 8v13" />
      <path d="M8.5 2.5v4M15.5 2.5v4M8.5 4.5h7" stroke={ORANGE} strokeWidth={1.7} />
    </>,
  ),
  'formula.autoSum': icon('ColorAutoSum', <path d="M18 7V4H6l7 8-7 8h12v-3" strokeWidth={2.2} />),
  'edit.fillMenu': icon(
    'ColorFillCells',
    <>
      <rect x="3.5" y="3" width="17" height="18" rx="1" fill={PAGE} />
      <path d="M3.5 4a1 1 0 0 1 1-1h15a1 1 0 0 1 1 1v3h-17z" fill={BLUE} stroke={BLUE} />
      <path d="M12 9.5v8M8.8 14.5l3.2 3.2 3.2-3.2" stroke={BLUE} strokeWidth={2.2} />
    </>,
  ),
  'edit.clearMenu': icon(
    'ColorClear',
    <>
      <path d="M12.5 4l7.5 7.5-8 8H7.5L3.5 15.5z" fill={ORANGE} stroke={ORANGE} />
      <path d="M8 8.5l7.5 7.5" stroke={PAGE} strokeWidth={1.7} />
      <path d="M12 21h9" />
    </>,
  ),
  'data.sortFilterMenu': icon(
    'ColorSortFilter',
    <>
      <path d="M2.8 9.5L5.5 3h.8L9 9.5M3.8 7.3H8" stroke={BLUE} strokeWidth={1.7} />
      <path d="M3 14h5.5L3 21h5.5" stroke={ORANGE} strokeWidth={1.7} />
      <path d="M11.5 7H22l-4 5v6.5l-2.5-1.5v-5z" fill={INK} />
    </>,
  ),
  'edit.findMenu': icon(
    'ColorFindSelect',
    <>
      <circle cx="13.5" cy="9.5" r="6" fill={PAGE} stroke={BLUE} strokeWidth={2.2} />
      <path d="M9 14.2L3.5 20" strokeWidth={2.8} />
    </>,
  ),
  // -------------------------------------------------------------- Insert
  'insert.pivot': icon(
    'ColorPivot',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path d="M3 5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v3.5H3z" fill={SOFT} />
      <path d="M3 8.5h5V20H4a1 1 0 0 1-1-1z" fill={BLUE} stroke={BLUE} />
      <path
        d="M11.5 16.5h3.5a2.5 2.5 0 0 0 2.5-2.5v-2.5M15.5 13.3l2-2 2 2M13.3 14.5l-2 2 2 2"
        stroke={ORANGE}
        strokeWidth={1.7}
      />
      <rect x="3" y="4" width="18" height="16" rx="1" />
    </>,
  ),
  'insert.pivotRecommended': icon(
    'ColorRecommendedPivots',
    <>
      <rect x="2.5" y="7" width="15" height="13" rx="1" fill={PAGE} />
      <path d="M2.5 8a1 1 0 0 1 1-1h13a1 1 0 0 1 1 1v2.5h-15z" fill={SOFT} />
      <path d="M2.5 10.5h4.5V20H3.5a1 1 0 0 1-1-1z" fill={BLUE} stroke={BLUE} />
      <path d="M10 14h4.5M10 17h4.5" />
      <rect x="2.5" y="7" width="15" height="13" rx="1" />
      <path
        d="M18.5 2l1.3 2.9 2.9 1.1-2.9 1.2-1.3 2.8-1.2-2.8L14.5 6l2.8-1.1z"
        fill={ORANGE}
        stroke={ORANGE}
        strokeWidth={1}
      />
    </>,
  ),
  'insert.pictureInCell': icon(
    'ColorPictureInCell',
    <>
      {cells}
      <rect x="6.5" y="7" width="11" height="10" rx=".8" fill={PAGE} />
      <path d="M7.5 16l3-4 2.3 2.5 1.2-1.2 2.5 2.7z" fill={GREEN} stroke={GREEN} />
      <circle cx="14.5" cy="9.8" r="1.1" fill={ORANGE} stroke={ORANGE} />
      <rect x="6.5" y="7" width="11" height="10" rx=".8" />
    </>,
  ),
  'insert.checkbox': icon(
    'ColorCheckbox',
    <>
      <rect x="4" y="4" width="16" height="16" rx="2.5" fill={BLUE} stroke={BLUE} />
      <path d="M8 12.3l2.8 2.8L16.3 9" stroke={PAGE} strokeWidth={2.3} />
    </>,
  ),
  'insert.chartRecommended': icon(
    'ColorRecommendedCharts',
    <>
      <path d="M3.5 20V12H7v8zM9 20V7h3.5v13z" fill={BLUE} stroke={BLUE} />
      <path d="M14.5 20v-3.5H18V20z" fill={GREEN} stroke={GREEN} />
      <path d="M2.5 20.5h18" />
      <path
        d="M17.5 2.5l1.5 3.3 3.3 1.2-3.3 1.3-1.5 3.2-1.4-3.2L13 7l3.1-1.2z"
        fill={ORANGE}
        stroke={ORANGE}
        strokeWidth={1}
      />
    </>,
  ),
  'insert.chartColumnMenu': icon(
    'ColorColumnChart',
    <>
      {axes}
      <path d="M6.5 18v-6.5h3V18z" fill={ORANGE} stroke={ORANGE} />
      <path d="M11 18V5.5h3V18z" fill={BLUE} stroke={BLUE} />
      <path d="M15.5 18V9h3v9z" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'insert.chartLineMenu': icon(
    'ColorLineChart',
    <>
      {axes}
      <path d="M6 15.5l4-5 3.5 3 6-8" stroke={BLUE} strokeWidth={2} />
      <path d="M6 9l4 6 4-1.5 5.5 3" stroke={ORANGE} strokeWidth={1.7} />
    </>,
  ),
  'insert.chartPieMenu': icon(
    'ColorPieChart',
    <>
      <circle cx="11.5" cy="12.5" r="8.5" fill={BLUE} stroke={BLUE} />
      <path d="M11.5 12.5V4a8.5 8.5 0 0 1 8.5 8.5z" fill={ORANGE} stroke={PAGE} />
      <path d="M11.5 12.5l-6 6A8.5 8.5 0 0 1 3 12.5z" fill={GREEN} stroke={PAGE} />
    </>,
  ),
  'insert.chartHierarchyMenu': icon(
    'ColorHierarchyChart',
    <>
      <rect x="3" y="4" width="9.5" height="16" rx=".8" fill={BLUE} stroke={BLUE} />
      <rect x="14.5" y="4" width="6.5" height="8.5" rx=".8" fill={ORANGE} stroke={ORANGE} />
      <rect x="14.5" y="14.5" width="6.5" height="5.5" rx=".8" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'insert.chartStatisticMenu': icon(
    'ColorStatisticChart',
    <>
      <path
        d="M3.5 20v-4H7v4zM7.8 20v-9h3.5v9zM12.2 20V5h3.5v15zM16.5 20v-7H20v7z"
        fill={BLUE}
        stroke={BLUE}
        strokeWidth={1}
      />
      <path d="M2.5 20.5h19" />
    </>,
  ),
  'insert.chartScatterMenu': icon(
    'ColorScatterChart',
    <>
      {axes}
      <g stroke="none">
        <circle cx="8" cy="15" r="1.8" fill={BLUE} />
        <circle cx="11.5" cy="9.5" r="1.8" fill={BLUE} />
        <circle cx="17.5" cy="6" r="1.8" fill={BLUE} />
        <circle cx="13.5" cy="15.5" r="1.8" fill={ORANGE} />
        <circle cx="18" cy="12" r="1.8" fill={ORANGE} />
      </g>
    </>,
  ),
  'insert.chartOtherMenu': icon(
    'ColorWaterfallChart',
    <>
      <path d="M3.5 20v-7H7v7zM16.5 20V8H20v12z" fill={BLUE} stroke={BLUE} />
      <path d="M8 13V6.5h3.5V13z" fill={GREEN} stroke={GREEN} />
      <path d="M12.3 6.5H15.5v5h-3.2z" fill={ORANGE} stroke={ORANGE} />
      <path d="M2.5 20.5h19" />
    </>,
  ),
  'insert.chartComboMenu': icon(
    'ColorComboChart',
    <>
      <path d="M4 20v-6h3.5v6zM10 20V10h3.5v10zM16 20v-8h3.5v8z" fill={BLUE} stroke={BLUE} />
      <path d="M4 9l6-4.5 5 3 5-4" stroke={ORANGE} strokeWidth={2} />
      <path d="M2.5 20.5h19" />
    </>,
  ),
  'insert.chartMap': icon(
    'ColorMapChart',
    <>
      <path d="M3 6l6-2.5 6 2.5 6-2.5V18l-6 2.5L9 18l-6 2.5z" fill={PAGE} />
      <path d="M9 3.5L15 6v14.5L9 18z" fill={GREEN} stroke={GREEN} />
      <path d="M3 6l6-2.5 6 2.5 6-2.5V18l-6 2.5L9 18l-6 2.5z" />
      <circle cx="18" cy="9" r="1.8" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'pivot.chart': icon(
    'ColorPivotChart',
    <>
      <path d="M3.5 18V11H7v7zM9 18V4h3.5v14z" fill={BLUE} stroke={BLUE} />
      <path d="M2.5 18.5h9" />
      <rect x="11" y="10.5" width="11" height="10.5" rx="1" fill={PAGE} />
      <path d="M11 11.5a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v2H11z" fill={ORANGE} stroke={ORANGE} />
      <path d="M14.5 13.5V21M11 17h11" />
      <rect x="11" y="10.5" width="11" height="10.5" rx="1" />
    </>,
  ),
  'insert.sparklines': icon(
    'ColorSparkLine',
    <>
      <path d="M2.5 4.5h19M2.5 19.5h19" stroke={SOFT} />
      <path d="M3 15l4-6 4 5 4-7 3 4 3-2.5" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'insert.sparklinesColumn': icon(
    'ColorSparkColumn',
    <>
      <path d="M2.5 4.5h19M2.5 19.5h19" stroke={SOFT} />
      <path
        d="M4 17v-4h2.5v4zM8.5 17V8.5H11V17zM13 17v-6h2.5v6zM17.5 17V7H20v10z"
        fill={BLUE}
        stroke={BLUE}
        strokeWidth={1}
      />
    </>,
  ),
  'insert.sparklinesWinLoss': icon(
    'ColorSparkWinLoss',
    <>
      <path d="M2.5 4h19M2.5 20h19" stroke={SOFT} />
      <path
        d="M4 11V6.5h2.5V11zM8.5 11V6.5H11V11zM17.5 11V6.5H20V11z"
        fill={BLUE}
        stroke={BLUE}
        strokeWidth={1}
      />
      <path d="M13 17.5V13h2.5v4.5z" fill={ORANGE} stroke={ORANGE} strokeWidth={1} />
    </>,
  ),
  'insert.slicer': icon(
    'ColorSlicer',
    <>
      <rect x="3" y="3" width="15" height="18" rx="1" fill={PAGE} />
      <path d="M5.5 6h10M5.5 14h5M5.5 18h5" stroke={SOFT} strokeWidth={2} />
      <path d="M5.5 10h10" stroke={BLUE} strokeWidth={2.6} />
      <path d="M11.5 12.5h10l-3.7 4.3v4.7l-2.5-1.5v-3.2z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'insert.timeline': icon(
    'ColorTimeline',
    <>
      <rect x="2.5" y="5" width="19" height="10" rx="1" fill={PAGE} />
      <path d="M5.5 8h6" stroke={SOFT} strokeWidth={1.8} />
      <path d="M5.5 12h13" stroke={SOFT} strokeWidth={2.6} />
      <path d="M9 12h5" stroke={BLUE} strokeWidth={3} />
      <path d="M12.5 14.5h9l-3.3 3.5v3.8l-2.3-1.3V18z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  // --------------------------------------------------------- Page Layout
  'page.themes': icon(
    'ColorSheetThemes',
    <>
      <rect x="3" y="3" width="18" height="18" rx="1" fill={PAGE} />
      <path d="M7 13.5L10.7 5h.8l3.7 8.5M8.3 10.5H14" strokeWidth={1.7} />
      <path d="M5.5 17h3v2h-3z" fill={BLUE} stroke={BLUE} />
      <path d="M10.5 17h3v2h-3z" fill={ORANGE} stroke={ORANGE} />
      <path d="M15.5 17h3v2h-3z" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'page.margins': icon(
    'ColorSheetMargins',
    <>
      <rect x="4.5" y="2.5" width="15" height="19" fill={PAGE} />
      <path d="M8 2.5v19M16 2.5v19M4.5 6.5h15M4.5 17.5h15" stroke={BLUE} />
      <rect x="4.5" y="2.5" width="15" height="19" />
    </>,
  ),
  'page.orientation': icon(
    'ColorSheetOrientationPage',
    <>
      <path d="M3.5 2.5h8l2.5 2.5v11H3.5z" fill={PAGE} />
      <path d="M8.5 11.5h11l2 2v8h-13z" fill={PAGE} />
      <path d="M17 3.5a4.5 4.5 0 0 1 3 4M18 6l2.2 1.8L21.8 5.5" stroke={BLUE} strokeWidth={1.7} />
    </>,
  ),
  'page.size': icon(
    'ColorSheetPageSize',
    <>
      <path d="M8 7h9l3.5 3.5v11H8z" fill={PAGE} />
      <path
        d="M8 3.5h12.5M10 1.8L8 3.5l2 1.7M18.5 1.8l2 1.7-2 1.7M4 7v14.5M2.3 9L4 7l1.7 2M2.3 19.5l1.7 2 1.7-2"
        stroke={BLUE}
      />
    </>,
  ),
  // Rows of Scale to Fit: a page with the measured side marked, and a page inside a larger one.
  'sheet.page.fitWidth': icon(
    'ColorSheetFitWidth',
    <>
      <path d="M6 9.5h12v12H6z" fill={PAGE} />
      <path
        d="M3 5h18M5.5 2.5L3 5l2.5 2.5M18.5 2.5L21 5l-2.5 2.5"
        stroke={BLUE}
        strokeWidth={1.8}
      />
    </>,
  ),
  'sheet.page.fitHeight': icon(
    'ColorSheetFitHeight',
    <>
      <path d="M9.5 6h12v12h-12z" fill={PAGE} />
      <path d="M5 3v18M2.5 5.5L5 3l2.5 2.5M2.5 18.5L5 21l2.5-2.5" stroke={BLUE} strokeWidth={1.8} />
    </>,
  ),
  'sheet.page.scale': icon(
    'ColorSheetPageScale',
    <>
      <path d="M3 3h18v18H3z" fill={PAGE} />
      <path d="M3 12h9v9H3z" fill={BLUE} stroke={BLUE} />
      <path d="M13.5 10.5L18 6M14.5 6H18v3.5" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'page.printArea': icon(
    'ColorPrintArea',
    <>
      {cellsBadge}
      <path d="M7.8 7.7h5.4v4.6H7.8z" fill={BLUE} stroke={BLUE} />
      <path d="M13 13.5h6v3h-6z" fill={PAGE} />
      <rect x="11" y="16" width="10.5" height="4" rx=".8" fill={INK} />
      <path d="M13 18.8h6.5v3H13z" fill={PAGE} />
    </>,
  ),
  'page.breaks': icon(
    'ColorSheetBreaks',
    <>
      <path d="M5.5 2.5h13v7h-13z" fill={PAGE} />
      <path d="M5.5 21.5v-7h13v7" fill={PAGE} />
      <path d="M3 12h2M7.5 12h3M13.5 12h3M19 12h2" stroke={BLUE} strokeWidth={1.8} />
    </>,
  ),
  'page.printTitles': icon(
    'ColorPrintTitles',
    <>
      {cells}
      <path d="M3 5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v4.3H3z" fill={ORANGE} stroke={ORANGE} />
      <path d="M3 9.3h6V20H4a1 1 0 0 1-1-1z" fill={BLUE} stroke={BLUE} />
      <rect x="3" y="4" width="18" height="16" rx="1" />
    </>,
  ),
  'sheet.arrange.forward': icon(
    'ColorSheetForward',
    <>
      <rect x="2.5" y="2.5" width="11" height="11" fill={PAGE} />
      <rect x="7" y="7" width="11" height="11" fill={BLUE} stroke={BLUE} />
      <path d="M21 21V11.5M18.8 13.7L21 11.5l2.2 2.2" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'sheet.arrange.front': icon(
    'ColorSheetFront',
    <>
      <rect x="2.5" y="2.5" width="8.5" height="8.5" fill={PAGE} />
      <rect x="13" y="13" width="8.5" height="8.5" fill={PAGE} />
      <rect x="6.5" y="6.5" width="11" height="11" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'sheet.arrange.backward': icon(
    'ColorSheetBackward',
    <>
      <rect x="7" y="7" width="11" height="11" fill={BLUE} stroke={BLUE} />
      <rect x="2.5" y="2.5" width="11" height="11" fill={PAGE} />
      <path d="M21 11.5V21M18.8 18.8L21 21l2.2-2.2" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'sheet.arrange.back': icon(
    'ColorSheetBack',
    <>
      <rect x="6.5" y="6.5" width="11" height="11" fill={BLUE} stroke={BLUE} />
      <rect x="2.5" y="2.5" width="8.5" height="8.5" fill={PAGE} />
      <rect x="13" y="13" width="8.5" height="8.5" fill={PAGE} />
    </>,
  ),
  // ------------------------------------------------------------ Formulas
  'formula.insertFunction': icon(
    'ColorInsertFunction',
    <>
      <path d="M13 4.5c-2.5-1.2-4 .3-4.5 3.2L6.5 19c-.4 2-1.6 2.5-3.2 1.8M5 10h7" strokeWidth={2} />
      <path d="M13.5 12.5l6.5 8M20 12.5l-6.5 8" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'formula.catRecent': icon(
    'ColorFnRecent',
    book(BLUE, <path d="M13.5 7.5a4.3 4.3 0 1 0 .1 0M13.5 9.5v2.5l1.7 1" />),
  ),
  'formula.catFinancial': icon(
    'ColorFnFinancial',
    book(GREEN, <path d="M10 15.5v-2.5M13.5 15.5V10M17 15.5V7.5" strokeWidth={2.2} />),
  ),
  'formula.catLogical': icon('ColorFnLogical', book(INK, <path d="M10.2 12l2.5 2.5 4.3-5.5" />)),
  'formula.catText': icon('ColorFnText', book(ORANGE, <path d="M10.3 8h6.4M13.5 8v8" />)),
  'formula.catDate': icon(
    'ColorFnDate',
    book(ORANGE, <path d="M10 8h7v8h-7zM10 10.5h7M12 6.5V8M15 6.5V8" strokeWidth={1.4} />),
  ),
  'formula.catLookup': icon(
    'ColorFnLookup',
    book(BLUE, <path d="M12.5 8a2.8 2.8 0 1 0 .1 0M14.7 13l2.5 2.7" />),
  ),
  'formula.catMath': icon(
    'ColorFnMath',
    book(GREEN, <path d="M10 16L17 8M11.5 8v3.5M9.8 9.7h3.5M14 14.7h3.5" />),
  ),
  'formula.catMore': icon(
    'ColorFnMore',
    book(ORANGE, <path d="M10.3 12v0M13.5 12v0M16.7 12v0" strokeWidth={2.6} />),
  ),
  'formulas.nameManager': icon(
    'ColorNameManager',
    <>
      <path d="M4 3.5h12v15H4z" fill={PAGE} />
      <path d="M6.5 7h7M6.5 10h7" stroke={SOFT} />
      <path d="M9 13h6l5.5 4.3L15 21.5H9z" fill={BLUE} stroke={BLUE} />
      <path d="M11.5 17.3v0" stroke={PAGE} strokeWidth={2.4} />
    </>,
  ),
  'formulas.defineName': icon(
    'ColorDefineName',
    <>
      <path d="M3 6.5h10.5L21 12l-7.5 5.5H3z" fill={BLUE} stroke={BLUE} />
      <path d="M6.5 12v0" stroke={PAGE} strokeWidth={2.8} />
    </>,
  ),
  'formulas.useInFormula': icon(
    'ColorUseInFormula',
    <>
      <path d="M10 3.5C7.5 3 7 5 6.7 7L4.8 18.5C4.5 20.3 3.8 21 2.5 20.6M3.5 10h6" />
      <path d="M11 11.5h6l4.5 4.2-4.5 4.3h-6z" fill={BLUE} stroke={BLUE} />
      <path d="M13.8 15.7v0" stroke={PAGE} strokeWidth={2.4} />
    </>,
  ),
  'formulas.createFromSelection': icon(
    'ColorNamesFromSelection',
    <>
      {cellsBadge}
      <path d="M2.5 4a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v3.7h-16z" fill={ORANGE} stroke={ORANGE} />
      <path d="M11 14h5.5l5 3.8-5 3.7H11z" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'formulas.tracePrecedents': icon(
    'ColorTracePrecedents',
    <>
      <rect x="2.5" y="3" width="6" height="5" rx=".8" fill={PAGE} />
      <rect x="2.5" y="16" width="6" height="5" rx=".8" fill={PAGE} />
      <rect x="15" y="9.5" width="6.5" height="5" rx=".8" fill={BLUE} stroke={BLUE} />
      <path d="M8.5 6l5 4.5M8.5 18l5-4.5M13.5 7.5v3h-3M13.5 16.5v-3h-3" stroke={BLUE} />
    </>,
  ),
  'formulas.traceDependents': icon(
    'ColorTraceDependents',
    <>
      <rect x="2.5" y="9.5" width="6.5" height="5" rx=".8" fill={BLUE} stroke={BLUE} />
      <rect x="15.5" y="3" width="6" height="5" rx=".8" fill={PAGE} />
      <rect x="15.5" y="16" width="6" height="5" rx=".8" fill={PAGE} />
      <path d="M9.5 11l5-5M9.5 13l5 5M11.5 5.8h3v3M11.5 18.2h3v-3" stroke={BLUE} />
    </>,
  ),
  'formulas.removeArrows': icon(
    'ColorRemoveArrows',
    <>
      <path d="M3 5h13M12.5 2l3.5 3-3.5 3M3 12h7" stroke={BLUE} strokeWidth={1.9} />
      {cross(13, 13.5)}
    </>,
  ),
  'view.showFormulas': icon(
    'ColorShowFormulas',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      <path d="M5.5 10h4.5M5.5 14h4.5" stroke={BLUE} strokeWidth={2} />
      <path d="M13 9l5.5 6.5M18.5 9L13 15.5" strokeWidth={1.8} />
    </>,
  ),
  'formulas.errorCheck': icon(
    'ColorErrorCheck',
    <>
      <path d="M12.5 8l8.5 13H4z" fill={ORANGE} stroke={ORANGE} />
      <path d="M12.5 13v3.5M12.5 18.8v0" stroke={PAGE} strokeWidth={1.9} />
      <path d="M2.5 6l2.8 3L10.5 2.5" stroke={GREEN} strokeWidth={2.2} />
    </>,
  ),
  'formulas.evaluate': icon(
    'ColorEvaluate',
    <>
      <circle cx="12" cy="12" r="9" fill={PAGE} />
      <path d="M7.5 9.8h9M7.5 14.2h5" strokeWidth={1.9} />
      <path d="M14.5 12.5l4 2.3-4 2.3z" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'formulas.watch': icon(
    'ColorWatch',
    <>
      <rect x="3" y="2.5" width="18" height="12" rx="1" fill={PAGE} />
      <path d="M3 3.5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v2.3H3z" fill={SOFT} />
      <path d="M6 10h12" stroke={SOFT} />
      <path
        d="M3.5 17c4.5-5.5 12.5-5.5 17 0-4.5 5.5-12.5 5.5-17 0z"
        fill={PAGE}
        stroke={BLUE}
        strokeWidth={1.7}
      />
      <circle cx="12" cy="17" r="2.2" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'formulas.calcOptions': icon(
    'ColorCalcOptions',
    <>
      <rect x="5" y="2.5" width="14" height="19" rx="1.5" fill={PAGE} />
      <path d="M7.5 5.5h9v3.5h-9z" fill={BLUE} stroke={BLUE} />
      <path
        d="M8.3 12.5v0M12 12.5v0M15.7 12.5v0M8.3 15.5v0M12 15.5v0M8.3 18.5v0M12 18.5v0"
        strokeWidth={2.2}
      />
      <path d="M15.7 15.5v3" stroke={ORANGE} strokeWidth={2.2} />
    </>,
  ),
  'formulas.calcNow': icon(
    'ColorCalcNow',
    <>
      <rect x="3.5" y="2.5" width="12" height="17" rx="1.2" fill={PAGE} />
      <path d="M6 5.5h7v2.5H6z" fill={BLUE} stroke={BLUE} />
      <path d="M6.5 11.5v0M9.5 11.5v0M12.5 11.5v0M6.5 15v0M9.5 15v0" strokeWidth={2} />
      <path d="M13.5 12.5l7 4.5-7 4.5z" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'formulas.calcSheet': icon(
    'ColorCalcSheet',
    <>
      {cellsBadge}
      <path d="M13.5 12.5l7 4.5-7 4.5z" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'formulas.calcFull': icon(
    'ColorCalcFull',
    <>
      <rect x="7" y="6" width="10" height="12" rx="1" fill={PAGE} />
      <path d="M9.5 9.5h5M9.5 12h5M9.5 14.5h3" stroke={BLUE} />
      <path
        d="M4 9a9 9 0 0 1 14.5-4.5M18.8 1.8v3h-3M20 15A9 9 0 0 1 5.5 19.5M5.2 22.2v-3h3"
        stroke={GREEN}
        strokeWidth={1.7}
      />
    </>,
  ),
  // ---------------------------------------------------------------- Data
  'data.getData': icon(
    'ColorGetData',
    <>
      <path d="M3 5.5v11C3 18.5 6 20 9.5 20s6.5-1.5 6.5-3.5v-11" fill={SOFT} />
      <ellipse cx="9.5" cy="5.5" rx="6.5" ry="2.8" fill={PAGE} />
      <path d="M3 11c0 2 3 3.3 6.5 3.3S16 13 16 11" />
      <path d="M17.5 11v9M13.8 16.8l3.7 3.7 3.7-3.7" stroke={BLUE} strokeWidth={2.3} />
    </>,
  ),
  'data.fromCsv': icon(
    'ColorFromText',
    <>
      {page}
      <path d="M8 10h7M8 13h7" stroke={SOFT} strokeWidth={1.8} />
      <path d="M8.5 17.5v0M12 17.5v0M15.5 17.5v0" stroke={BLUE} strokeWidth={2.6} />
    </>,
  ),
  'data.fromWeb': icon(
    'ColorFromWeb',
    <>
      <circle cx="12" cy="12" r="9" fill={PAGE} stroke={BLUE} strokeWidth={1.7} />
      <path d="M3 12h18M12 3c-5.5 5-5.5 13 0 18M12 3c5.5 5 5.5 13 0 18" stroke={BLUE} />
    </>,
  ),
  'data.fromWorkbook': icon(
    'ColorFromWorkbook',
    <>
      {page}
      <path d="M8 10h8v8H8z" fill={GREEN} stroke={GREEN} />
      <path d="M8 14h8M12 10v8" stroke={PAGE} strokeWidth={1.3} />
    </>,
  ),
  'data.fromJson': icon(
    'ColorFromJson',
    <>
      {page}
      <path
        d="M10.5 10c-2 0-1.3 3.5-2.8 4 1.5.5.8 4 2.8 4M14 10c2 0 1.3 3.5 2.8 4-1.5.5-.8 4-2.8 4"
        stroke={BLUE}
        strokeWidth={1.6}
      />
    </>,
  ),
  'data.fromXml': icon(
    'ColorFromXml',
    <>
      {page}
      <path d="M10 11l-2.5 3 2.5 3M14.5 11l2.5 3-2.5 3" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'data.fromFolder': icon(
    'ColorFromFolder',
    <path
      d="M2.5 6a1 1 0 0 1 1-1H9l2 2.5h9.5a1 1 0 0 1 1 1V18a1 1 0 0 1-1 1h-17a1 1 0 0 1-1-1z"
      fill={ORANGE}
      stroke={ORANGE}
    />,
  ),
  'data.refreshAll': icon(
    'ColorRefreshAll',
    <>
      <path d="M4 2.5h8l3 3v11H4z" fill={PAGE} />
      <path d="M6.5 8h5M6.5 11h4" stroke={SOFT} />
      <circle cx="15.5" cy="15.5" r="6.5" fill={PAGE} stroke="none" />
      <path
        d="M10.5 14.5a5.2 5.2 0 0 1 9-2M20 9.5v3.2h-3.2M20.5 16.5a5.2 5.2 0 0 1-9 2M11 21.5v-3.2h3.2"
        stroke={GREEN}
        strokeWidth={2}
      />
    </>,
  ),
  'data.queries': icon(
    'ColorQueries',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1" fill={PAGE} />
      <path d="M14 4h6.5a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H14z" fill={BLUE} stroke={BLUE} />
      <path d="M16.3 8.5h3M16.3 12h3M16.3 15.5h3" stroke={PAGE} />
      <path d="M5.5 9h5.5M5.5 13h5.5" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'data.editLinks': icon(
    'ColorWorkbookLinks',
    <>
      {cellsBadge}
      <path
        d="M14 18.5l-1 1a2.3 2.3 0 0 1-3.2-3.2l2-2a2.3 2.3 0 0 1 3.3 0M16 15.5l1-1a2.3 2.3 0 0 1 3.2 3.2l-2 2a2.3 2.3 0 0 1-3.3 0"
        stroke={BLUE}
        strokeWidth={2}
      />
    </>,
  ),
  'data.sortAsc': icon(
    'ColorSortAscending',
    <>
      <path d="M3 10.5L6.3 3h.8l3.3 7.5M4.3 8H9" stroke={BLUE} strokeWidth={1.7} />
      <path d="M3.5 14H10l-6.5 7H10" stroke={ORANGE} strokeWidth={1.7} />
      <path d="M17 3v17M13.8 16.8L17 20.5l3.2-3.7" />
    </>,
  ),
  'data.sortDesc': icon(
    'ColorSortDescending',
    <>
      <path d="M3.5 3H10l-6.5 7H10" stroke={ORANGE} strokeWidth={1.7} />
      <path d="M3 21l3.3-7.5h.8l3.3 7.5M4.3 18.5H9" stroke={BLUE} strokeWidth={1.7} />
      <path d="M17 3v17M13.8 16.8L17 20.5l3.2-3.7" />
    </>,
  ),
  'data.sort': icon(
    'ColorCustomSort',
    <>
      <rect x="3" y="3.5" width="18" height="17" rx="1" fill={PAGE} />
      <path d="M6 8h11" stroke={BLUE} strokeWidth={2.4} />
      <path d="M6 12h7.5" stroke={GREEN} strokeWidth={2.4} />
      <path d="M6 16h4" stroke={ORANGE} strokeWidth={2.4} />
      <path d="M17 11.5v5.5M15 15.2l2 2 2-2" />
    </>,
  ),
  'data.filter': icon(
    'ColorFilter',
    <path d="M3 4h18l-7 8.5V21l-4-2.5v-6z" fill={BLUE} stroke={BLUE} />,
  ),
  'data.showAllData': icon(
    'ColorClearFilter',
    <>
      <path d={funnel} fill={SOFT} />
      {cross(15.5, 14.5)}
    </>,
  ),
  'data.advancedFilter': icon(
    'ColorAdvancedFilter',
    <>
      <path d={funnel} fill={BLUE} stroke={BLUE} />
      <path d="M13.5 14h8M13.5 17.5h8M13.5 21h5" strokeWidth={1.7} />
    </>,
  ),
  'data.textToColumns': icon(
    'ColorTextToColumns',
    <>
      <rect x="2.5" y="7" width="6.5" height="10" rx=".8" fill={PAGE} />
      <path d="M4.5 10h2.5M4.5 13.5h2.5" />
      <path d="M10.2 12h2.6M11.5 10.5l1.5 1.5-1.5 1.5" stroke={BLUE} />
      <rect x="14.5" y="4" width="7" height="16" rx=".8" fill={PAGE} />
      <path d="M14.5 5a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v3h-7z" fill={BLUE} stroke={BLUE} />
      <path d="M18 8v12M14.5 12h7M14.5 16h7" />
    </>,
  ),
  'data.flashFill': icon(
    'ColorFlashFill',
    <>
      {cellsBadge}
      <path d="M2.5 7.7h5.3V17H3.5a1 1 0 0 1-1-1z" fill={BLUE} stroke={BLUE} />
      <path d="M17.5 9.5l-5 7h3.8l-1.3 5.5 5.5-7.5h-3.7z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'data.removeDuplicates': icon(
    'ColorRemoveDuplicates',
    <>
      <rect x="3" y="3" width="10" height="4.5" rx=".6" fill={BLUE} stroke={BLUE} />
      <rect x="3" y="9.5" width="10" height="4.5" rx=".6" fill={PAGE} strokeDasharray="2 1.7" />
      <rect x="3" y="16" width="10" height="4.5" rx=".6" fill={GREEN} stroke={GREEN} />
      {cross(16, 9.3)}
    </>,
  ),
  'data.validation': icon(
    'ColorValidation',
    <>
      <rect x="2.5" y="4" width="15" height="6" rx=".8" fill={PAGE} />
      <rect x="2.5" y="13" width="15" height="6" rx=".8" fill={PAGE} />
      <path d="M5 7h6M5 16h4" stroke={SOFT} strokeWidth={1.8} />
      <path d="M12 7l3 3.2 6.5-7.2" stroke={GREEN} strokeWidth={2.3} />
      <path d="M15.5 14.5l5 5M20.5 14.5l-5 5" stroke={ORANGE} strokeWidth={2.3} />
    </>,
  ),
  'data.consolidate': icon(
    'ColorConsolidate',
    <>
      <rect x="2.5" y="3" width="7" height="5" rx=".6" fill={PAGE} />
      <rect x="2.5" y="9.5" width="7" height="5" rx=".6" fill={PAGE} />
      <rect x="2.5" y="16" width="7" height="5" rx=".6" fill={PAGE} />
      <path d="M11 12h3M12.7 10l2 2-2 2" stroke={BLUE} strokeWidth={1.7} />
      <rect x="16" y="8.5" width="5.5" height="7" rx=".6" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'data.modelMenu': icon(
    'ColorDataModel',
    <>
      <path d="M12 2.5l8.5 4.7v9.6L12 21.5l-8.5-4.7V7.2z" fill={GREEN} stroke={GREEN} />
      <path d="M3.5 7.2L12 12l8.5-4.8M12 12v9.5" stroke={PAGE} strokeWidth={1.5} />
    </>,
  ),
  'data.whatIf': icon(
    'ColorWhatIf',
    <>
      {cellsBadge}
      <path d="M2.5 4a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v3.7h-16z" fill={BLUE} stroke={BLUE} />
      <circle cx="16" cy="16" r="6" fill={PAGE} stroke={ORANGE} strokeWidth={1.7} />
      <path
        d="M14.2 14.5a1.9 1.9 0 1 1 2.7 1.7c-.6.3-.9.6-.9 1.3M16 19.3v0"
        stroke={ORANGE}
        strokeWidth={1.7}
      />
    </>,
  ),
  'data.group': icon(
    'ColorOutlineGroup',
    <>
      <rect x="10" y="3.5" width="11" height="17" rx="1" fill={PAGE} />
      <path d="M10 8h11v8H10z" fill={BLUE} stroke={BLUE} />
      <path d="M10 12h11" stroke={PAGE} />
      <path d="M7 6H4v12h3M2.5 12h3" stroke={GREEN} strokeWidth={1.7} />
    </>,
  ),
  'data.ungroup': icon(
    'ColorOutlineUngroup',
    <>
      <rect x="10" y="3.5" width="11" height="17" rx="1" fill={PAGE} />
      <path d="M10 8h11v8H10z" fill={SOFT} />
      <path d="M10 12h11" />
      <path d="M2.5 9.5l5 5M7.5 9.5l-5 5" stroke={ORANGE} strokeWidth={2.1} />
    </>,
  ),
  'data.subtotal': icon(
    'ColorSubtotal',
    <>
      {cellsBadge}
      <path d="M2.5 12.3h16V16a1 1 0 0 1-1 1h-14a1 1 0 0 1-1-1z" fill={SOFT} />
      <circle cx="17" cy="16.5" r="5.3" fill={BLUE} stroke={BLUE} />
      <path d="M19 14.7v-1h-4l2.2 2.8-2.2 2.8h4v-1" stroke={PAGE} strokeWidth={1.4} />
    </>,
  ),
  'data.showDetail': icon(
    'ColorShowDetail',
    <>
      <path d="M12 5h9.5M12 12h9.5M12 19h9.5" />
      <rect x="2.5" y="8.5" width="7" height="7" rx=".8" fill={PAGE} />
      <path d="M6 10.3v3.4M4.3 12h3.4" stroke={GREEN} strokeWidth={1.8} />
    </>,
  ),
  'data.hideDetail': icon(
    'ColorHideDetail',
    <>
      <path d="M12 5h9.5M12 12h9.5M12 19h9.5" />
      <rect x="2.5" y="8.5" width="7" height="7" rx=".8" fill={PAGE} />
      <path d="M4.3 12h3.4" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'data.analysis': icon(
    'ColorDataAnalysis',
    <>
      <path d="M3.5 3v17.5H21" />
      <path d="M5.5 18c3.5 0 4-11 7-11s3.5 11 7 11z" fill={BLUE} stroke={BLUE} fillOpacity={0.85} />
    </>,
  ),
  'data.solver': icon(
    'ColorSolver',
    <>
      <circle cx="11.5" cy="12.5" r="8.5" fill={PAGE} />
      <circle cx="11.5" cy="12.5" r="4.5" stroke={BLUE} strokeWidth={1.8} />
      <path d="M11.5 12.5l8-8M16.5 4v3.5H20" stroke={ORANGE} strokeWidth={1.9} />
    </>,
  ),
  // -------------------------------------------------------------- Review
  'sheet.review.thesaurus': icon(
    'ColorThesaurus',
    <>
      <path
        d="M12 5.5C9.5 3.8 6 3.5 2.5 4.2v14.3C6 17.8 9.5 18 12 20c2.5-2 6-2.2 9.5-1.5V4.2C18 3.5 14.5 3.8 12 5.5z"
        fill={PAGE}
      />
      <path d="M12 5.5V20" />
      <path d="M5 8.5c1.5-.2 3 0 4.5.6M5 12c1.5-.2 3 0 4.5.6" stroke={BLUE} strokeWidth={1.7} />
      <path
        d="M14.5 9.1c1.5-.6 3-.8 4.5-.6M14.5 12.6c1.5-.6 3-.8 4.5-.6"
        stroke={ORANGE}
        strokeWidth={1.7}
      />
    </>,
  ),
  'sheet.review.workbookStats': icon(
    'ColorWorkbookStats',
    <>
      {page}
      <path d="M8 7h4M8 10h3" stroke={SOFT} strokeWidth={1.7} />
      <path d="M10 20.5v-5M14 20.5V11M18 20.5v-7" stroke={BLUE} strokeWidth={2.4} />
      <path d="M8 21.5h13" stroke={ORANGE} strokeWidth={1.7} />
    </>,
  ),
  'sheet.review.checkDocument': icon(
    'ColorCheckWorkbook',
    <>
      {page}
      <path d="M8 9.5h5M8 12.5h4" stroke={SOFT} strokeWidth={1.7} />
      <circle cx="16" cy="16.5" r="5" fill={BLUE} stroke={BLUE} />
      <path d="M13.7 16.6l1.7 1.7 3-3.4" stroke={PAGE} strokeWidth={1.7} />
    </>,
  ),
  'sheet.review.translate': icon(
    'ColorTranslate',
    <>
      <path d="M3 3.5h10v10H8L5 16v-2.5H3z" fill={BLUE} stroke={BLUE} />
      <path d="M5.5 11L8 5.5 10.5 11M6.5 9.2h3" stroke={PAGE} strokeWidth={1.4} />
      <path d="M11 10.5h10v9h-2V22l-3-2.5h-5z" fill={PAGE} />
      <path
        d="M13.5 13.5h5M16 12v1.5M18 13.5c-.5 2-2 3.3-4.3 4M14.3 13.5c.6 2 2 3.3 4 4"
        stroke={GREEN}
        strokeWidth={1.3}
      />
    </>,
  ),
  'sheet.review.versions': icon(
    'ColorShowChanges',
    <>
      {cellsBadge}
      <path d="M7.8 7.7h5.4v4.6H7.8z" fill={GREEN} stroke={GREEN} />
      <circle cx="16.5" cy="16.5" r="5" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      <path d="M16.5 13.8v2.9l2 1.2" stroke={BLUE} strokeWidth={1.6} />
    </>,
  ),
  'sheet.review.comments': icon(
    'ColorShowComments',
    <>
      <path d={bubble} fill={PAGE} />
      <path d="M6.5 8h10M6.5 11.5h6.5" stroke={BLUE} strokeWidth={1.8} />
    </>,
  ),
  'review.protectSheet': icon(
    'ColorProtectSheet',
    <>
      {cellsBadge}
      {padlock}
    </>,
  ),
  'sheet.review.protectWorkbook': icon(
    'ColorProtectWorkbook',
    <>
      <path d="M6.5 2.5h14v11h-14z" fill={PAGE} />
      <path d="M2.5 6.5h14v11h-14z" fill={PAGE} />
      <path d="M2.5 6.5h14v3h-14z" fill={GREEN} stroke={GREEN} />
      {padlock}
    </>,
  ),
  'sheet.review.unshareWorkbook': icon(
    'ColorUnshareWorkbook',
    <>
      <path d="M6.5 2.5h14v11h-14z" fill={PAGE} />
      <path d="M2.5 6.5h14v10h-14z" fill={PAGE} />
      <path d="M2.5 6.5h14v3h-14z" fill={GREEN} stroke={GREEN} />
      <path
        d="M12.5 19.5h-6M8.5 17l-2.5 2.5 2.5 2.5M15.5 19.5h6M19.5 17l2.5 2.5-2.5 2.5"
        stroke={BLUE}
        strokeWidth={1.8}
      />
    </>,
  ),
  'sheet.review.showNote': icon(
    'ColorShowNote',
    <>
      <path d="M3.5 4h17v12L16 20.5H3.5z" fill="#ffe9a3" stroke={ORANGE} strokeDasharray="3 2" />
      <path d="M6.5 8.5h11M6.5 12h7" strokeWidth={1.8} />
    </>,
  ),
  'sheet.review.showAllNotes': icon(
    'ColorShowAllNotes',
    <>
      <path d="M8 3h13v11h-4V7H8z" fill="#ffe9a3" stroke={ORANGE} />
      <path d="M3 7h14v10l-4 4H3z" fill="#ffe9a3" stroke={ORANGE} />
      <path d="M6 11h8M6 14.5h5" strokeWidth={1.8} />
    </>,
  ),
  'sheet.review.allowEditRanges': icon(
    'ColorEditRanges',
    <>
      {cellsBadge}
      <path d="M9 21l1.2-4.2L18.5 8.5l3 3-8.3 8.3z" fill={BLUE} stroke={BLUE} />
      <path d="M9 21l1.2-4.2 3 3z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.format.lockCell': icon(
    'ColorLockCell',
    <>
      <rect
        x="2.5"
        y="5"
        width="16"
        height="9"
        rx=".8"
        fill={PAGE}
        stroke={GREEN}
        strokeWidth={1.9}
      />
      {padlock}
    </>,
  ),
  'sheet.review.savePassword': icon(
    'ColorPassword',
    <>
      <circle cx="7.5" cy="14.5" r="5" fill={ORANGE} stroke={ORANGE} />
      <circle cx="6.5" cy="15.5" r="1.3" fill={PAGE} stroke={PAGE} />
      <path d="M11.5 11L20 3.5M16.5 6.5l2.5 2.7" strokeWidth={2.3} />
    </>,
  ),
  'sheet.file.protect': icon(
    'ColorProtectFile',
    <>
      {page}
      <path d="M8 9.5h6M8 12.5h3" stroke={SOFT} strokeWidth={1.7} />
      {padlock}
    </>,
  ),
  'sheet.review.readAloud': icon(
    'ColorReadAloud',
    <>
      <path d="M3 9h4l5.5-4.5v15L7 15H3z" fill={BLUE} stroke={BLUE} />
      <path d="M15.5 9c1.5 1.7 1.5 4.3 0 6M18.5 6.5c3 3 3 8 0 11" strokeWidth={1.8} />
    </>,
  ),
  'sheet.ai.pane': icon(
    'ColorSheetAi',
    <>
      <path d="M10 4l2 5.5 5.5 2-5.5 2L10 19l-2-5.5-5.5-2 5.5-2z" fill={BLUE} stroke={BLUE} />
      <path
        d="M18.5 3l.9 2.3 2.3.9-2.3.9-.9 2.3-.9-2.3-2.3-.9 2.3-.9zM18.5 15.5l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z"
        fill={ORANGE}
        stroke={ORANGE}
        strokeWidth={1}
      />
    </>,
  ),
  // ---------------------------------------------------------------- View
  'sheet.view.normal': icon('ColorNormalView', cells),
  'view.pageBreakPreview': icon(
    'ColorPageBreakPreview',
    <>
      {cells}
      <path d="M12 2.5v19M2 12h20" stroke={BLUE} strokeWidth={1.9} strokeDasharray="3 2" />
    </>,
  ),
  'view.pageLayout': icon(
    'ColorPageLayoutView',
    <>
      {page}
      <path d="M8 9.5h8.5v8.5H8z" fill={PAGE} />
      <path d="M8 9.5h8.5v2.8H8z" fill={BLUE} stroke={BLUE} />
      <path d="M12.2 12.3V18M8 15.2h8.5M8 9.5h8.5V18H8z" />
    </>,
  ),
  'view.customViews': icon(
    'ColorCustomViews',
    <>
      {windowAt(3, 4, 18, 16)}
      <path d="M13 9.5h5v8.5l-2.5-2-2.5 2z" fill={ORANGE} stroke={ORANGE} />
      <path d="M6 11h4M6 14h4" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'view.tempViews': icon(
    'ColorTempViews',
    <>
      {cellsBadge}
      <path
        d="M9 16.5c3-4 9.5-4 12.5 0-3 4-9.5 4-12.5 0z"
        fill={PAGE}
        stroke={BLUE}
        strokeWidth={1.7}
      />
      <circle cx="15.2" cy="16.5" r="1.7" fill={BLUE} stroke={BLUE} />
    </>,
  ),
  'view.ownView': icon(
    'ColorOwnView',
    <>
      {cellsBadge}
      <circle cx="15.2" cy="12.4" r="2.7" fill={PAGE} stroke={BLUE} strokeWidth={1.7} />
      <path d="M10 20.5c0-6 10.4-6 10.4 0z" fill={BLUE} stroke={BLUE} strokeWidth={1.4} />
    </>,
  ),
  'view.outlineSymbols': icon(
    'ColorOutlineSymbols',
    <>
      <rect x="11" y="3.5" width="10" height="17" rx="1" fill={PAGE} />
      <path d="M11 9h10M11 15h10" stroke={SOFT} />
      <rect x="2.5" y="3.5" width="5" height="5" rx=".6" fill={PAGE} />
      <path d="M5 8.5V19h3M3.8 6h2.4" stroke={BLUE} strokeWidth={1.5} />
    </>,
  ),
  'sheet.view.zoom': icon(
    'ColorZoom',
    <>
      <circle cx="10" cy="10" r="6.5" fill={PAGE} />
      <path d="M7.2 9.2a3.6 3.6 0 0 1 2.6-2.4" stroke={BLUE} strokeWidth={1.6} />
      <path d="M15 15l5.5 5.5" stroke={BLUE} strokeWidth={2.6} />
    </>,
  ),
  'view.showFormulaBar': icon(
    'ColorFormulaBar',
    <>
      <rect x="2.5" y="7" width="19" height="10" rx="1" fill={PAGE} />
      <path d="M8.5 7v10" stroke={SOFT} />
      <path d="M4.3 10l2.4 4M6.7 10l-2.4 4" stroke={BLUE} strokeWidth={1.6} />
      <path d="M11 12h7" />
    </>,
  ),
  'view.zoom100': icon(
    'ColorZoomActual',
    <>
      {page}
      <path d="M8 13.5l1.5-1v5.5" stroke={BLUE} strokeWidth={1.6} />
      <circle cx="12.8" cy="15.3" r="1.6" stroke={BLUE} strokeWidth={1.4} />
      <circle cx="16.5" cy="15.3" r="1.3" stroke={BLUE} strokeWidth={1.4} />
    </>,
  ),
  'sheet.view.zoomIn': icon(
    'ColorZoomIn',
    <>
      <circle cx="10" cy="10" r="6.5" fill={PAGE} />
      <path d="M10 7v6M7 10h6" stroke={GREEN} strokeWidth={1.9} />
      <path d="M15 15l5.5 5.5" stroke={BLUE} strokeWidth={2.6} />
    </>,
  ),
  'sheet.view.zoomOut': icon(
    'ColorZoomOut',
    <>
      <circle cx="10" cy="10" r="6.5" fill={PAGE} />
      <path d="M7 10h6" stroke={ORANGE} strokeWidth={1.9} />
      <path d="M15 15l5.5 5.5" stroke={BLUE} strokeWidth={2.6} />
    </>,
  ),
  'sheet.window.new': icon(
    'ColorNewWindow',
    <>
      {windowAt(2.5, 3.5, 13, 10)}
      {windowAt(8.5, 10.5, 13, 10)}
    </>,
  ),
  'sheet.window.arrangeAll': icon(
    'ColorArrangeAll',
    <>
      {windowAt(3, 2.5, 18, 8.5)}
      {windowAt(3, 13, 18, 8.5)}
    </>,
  ),
  'view.freezeMenu': icon(
    'ColorFreezePanes',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path
        d="M3 5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v4.3H9V20H4a1 1 0 0 1-1-1z"
        fill={BLUE}
        stroke={BLUE}
        fillOpacity={0.85}
      />
      <path d="M3 9.3h18M3 14.7h18M9 4v16M15 4v16" stroke={SOFT} />
      <path d="M9 20V9.3h12" strokeWidth={2} />
      <rect x="3" y="4" width="18" height="16" rx="1" />
    </>,
  ),
  'sheet.window.split': icon(
    'ColorSplitWindow',
    <>
      <rect x="3" y="3.5" width="18" height="17" rx="1" fill={PAGE} />
      <path d="M3 12h18M12 3.5v17" stroke={BLUE} strokeWidth={2.2} />
    </>,
  ),
  'sheet.window.hide': icon(
    'ColorHideWindow',
    <>
      <path d="M3 9v11h18V9" fill="none" stroke={BLUE} strokeWidth={1.4} strokeDasharray="2 1.7" />
      <path d="M3 6h18" stroke={BLUE} strokeWidth={4} />
    </>,
  ),
  'sheet.window.unhide': icon('ColorUnhideWindow', windowAt(3, 4, 18, 16)),
  'sheet.window.sideBySide': icon(
    'ColorSideBySide',
    <>
      {windowAt(2.5, 4, 8.5, 16)}
      {windowAt(13, 4, 8.5, 16)}
    </>,
  ),
  'sheet.window.switch': icon(
    'ColorSwitchWindows',
    <>
      {windowAt(2.5, 3, 12, 9)}
      {windowAt(9.5, 12, 12, 9)}
      <path d="M17.5 4.5v4.5M15.6 7.2l1.9 1.9 1.9-1.9" stroke={GREEN} strokeWidth={1.7} />
      <path d="M6 20v-4.5M4.1 17.3L6 15.4l1.9 1.9" stroke={GREEN} strokeWidth={1.7} />
    </>,
  ),
  'sheet.window.syncScroll': icon(
    'ColorSyncScroll',
    <>
      <path d="M2.5 4h7v16h-7zM14.5 4h7v16h-7z" fill={PAGE} />
      <path d="M12 6v12M10.3 8L12 6l1.7 2M10.3 16l1.7 2 1.7-2" stroke={BLUE} strokeWidth={1.6} />
    </>,
  ),
  'sheet.window.resetPosition': icon(
    'ColorResetPosition',
    <>
      <path d="M2.5 4h7v16h-7zM14.5 4h7v16h-7z" fill={PAGE} />
      <path
        d="M4 12h3.5M6 10.3L7.7 12 6 13.7M20 12h-3.5M18 10.3L16.3 12l1.7 1.7"
        stroke={GREEN}
        strokeWidth={1.6}
      />
    </>,
  ),
  'sheet.script.viewMacros': icon(
    'ColorMacros',
    <>
      <path d="M4 2.5h13v19H4z" fill={PAGE} />
      <path d="M7 7h7M7 10.5h5" stroke={SOFT} strokeWidth={1.8} />
      <path d="M12.5 12.5l8.5 4.8-8.5 4.7z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.script.editor': icon(
    'ColorScriptEditor',
    <>
      <rect x="2.5" y="4" width="19" height="16" rx="1.5" fill={PAGE} />
      <path d="M6 9l3 3-3 3" stroke={BLUE} strokeWidth={2} />
      <path d="M11.5 15.5H17" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'sheet.script.record': icon(
    'ColorRecordActions',
    <>
      <circle cx="12" cy="12" r="9" fill={PAGE} />
      <circle cx="12" cy="12" r="4.8" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.script.convertVba': icon(
    'ColorConvertMacro',
    <>
      <path d="M3 2.5h8v9H3z" fill={PAGE} />
      <path d="M13 12.5h8v9h-8z" fill={BLUE} stroke={BLUE} />
      <path d="M14.5 5.5c2.5 0 3 1.3 3 3.5M15.5 7.5l2 2 2-2" stroke={ORANGE} strokeWidth={1.7} />
      <path d="M5.3 6h3.5M5.3 8.5h2" />
    </>,
  ),
  'formControl.format': icon(
    'ColorFormatControl',
    <>
      <rect x="3" y="4" width="12" height="12" rx="1.5" fill={PAGE} />
      <path d="M6 10l2.5 2.5L12.5 7" stroke={BLUE} strokeWidth={2} />
      <path d="M12 20.5l1-3.5 6.5-6.5 2.5 2.5-6.5 6.5z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'formControl.delete': icon(
    'ColorDeleteControl',
    <>
      <rect x="3" y="4" width="12" height="12" rx="1.5" fill={PAGE} />
      <path d="M6 10l2.5 2.5L12.5 7" stroke={BLUE} strokeWidth={2} />
      {cross(15.5, 15.5)}
    </>,
  ),
  // ---------------------------------------------------------------- Round 2: page, data, review
  'page.themeColors': icon(
    'ColorThemeColors',
    <>
      <rect x="3" y="3" width="8" height="8" rx="1" fill={BLUE} stroke={BLUE} />
      <rect x="13" y="3" width="8" height="8" rx="1" fill={ORANGE} stroke={ORANGE} />
      <rect x="3" y="13" width="8" height="8" rx="1" fill={GREEN} stroke={GREEN} />
      <rect x="13" y="13" width="8" height="8" rx="1" fill={PAGE} />
    </>,
  ),
  'page.themeFonts': icon(
    'ColorThemeFonts',
    <>
      <path d="M2.5 19.5L8 4.5h1l5.5 15M4.6 14h7.8" strokeWidth={1.9} />
      <circle cx="18" cy="16.4" r="3" stroke={BLUE} strokeWidth={1.8} />
      <path d="M21.2 13v6.8" stroke={BLUE} strokeWidth={1.8} />
    </>,
  ),
  'page.themeEffects': icon(
    'ColorThemeEffects',
    <>
      <rect x="7" y="7" width="14" height="14" rx="2" fill={SOFT} stroke="none" />
      <circle cx="10.5" cy="10.5" r="8" fill={BLUE} stroke={BLUE} />
      <path d="M6 9.5a5 5 0 0 1 4-3.8" stroke={PAGE} strokeWidth={1.8} />
    </>,
  ),
  'page.background': icon(
    'ColorSheetBackground',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path d="M3 17l5-6 4.5 5 3-3L21 18v2H3z" fill={GREEN} stroke={GREEN} />
      <circle cx="16" cy="8.5" r="2" fill={ORANGE} stroke={ORANGE} />
      <path d="M3 9.3h18M9 4v16M15 4v16" stroke={SOFT} />
      <rect x="3" y="4" width="18" height="16" rx="1" />
    </>,
  ),
  'view.gridlines': icon(
    'ColorGridlines',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path d="M3 9.3h18M3 14.7h18M9 4v16M15 4v16" stroke={BLUE} strokeWidth={1.6} />
    </>,
  ),
  'view.headings': icon(
    'ColorHeadings',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path d="M3 4h18v4.5H8.5V20H3z" fill={BLUE} stroke={BLUE} />
      <path d="M12.8 4v4.5M17 4v4.5M3 12.3h5.5M3 16.2h5.5" stroke={PAGE} />
      <rect x="3" y="4" width="18" height="16" rx="1" />
    </>,
  ),
  'view.zoomSelection': icon(
    'ColorZoomSelection',
    <>
      <rect
        x="2.5"
        y="3"
        width="13"
        height="11"
        fill={PAGE}
        stroke={GREEN}
        strokeDasharray="2.5 2"
      />
      <circle cx="13" cy="12.5" r="5.5" fill={PAGE} />
      <path d="M10.3 11h5.4v3h-5.4z" fill={GREEN} stroke={GREEN} />
      <path d="M17.2 16.7l4.3 4.3" stroke={BLUE} strokeWidth={2.6} />
    </>,
  ),
  'sheet.insert.link': icon(
    'ColorSheetLink',
    <>
      <path d="M10 7.5H7a4.5 4.5 0 0 0 0 9h3" stroke={BLUE} strokeWidth={2.4} />
      <path d="M14 7.5h3a4.5 4.5 0 0 1 0 9h-3" stroke={BLUE} strokeWidth={2.4} />
      <path d="M8.5 12h7" strokeWidth={2.2} />
    </>,
  ),
  'sheet.insert.headerFooter': icon(
    'ColorSheetHeaderFooter',
    <>
      <path d="M4.5 2.5h15v19h-15z" fill={PAGE} />
      <path d="M7 5h10v3H7zM7 16h10v3H7z" fill={ORANGE} stroke={ORANGE} />
      <path d="M7 11h10M7 13.3h7" stroke={SOFT} />
    </>,
  ),
  'sheet.review.newComment': icon(
    'ColorNewComment',
    <>
      <path d={bubble} fill={PAGE} />
      <path d="M11.5 6.5v7M8 10h7" stroke={GREEN} strokeWidth={2.2} />
    </>,
  ),
  'sheet.review.newNote': icon(
    'ColorNote',
    <>
      <path d="M3.5 4h17v12l-4.5 4.5H3.5z" fill="#ffe9a3" stroke={ORANGE} />
      <path d="M20.5 16H16v4.5" stroke={ORANGE} />
      <path d="M6.5 8.5h11M6.5 12h7" strokeWidth={1.8} />
    </>,
  ),
  'sheet.review.deleteComment': icon(
    'ColorDeleteComment',
    <>
      <path d={bubble} fill={PAGE} />
      {cross(15.5, 15.5)}
    </>,
  ),
  'sheet.review.prevComment': icon(
    'ColorPrevComment',
    <>
      <path d={bubble} fill={PAGE} />
      <path d="M15 10H8M10.8 7L8 10l2.8 3" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'sheet.review.nextComment': icon(
    'ColorNextComment',
    <>
      <path d={bubble} fill={PAGE} />
      <path d="M8 10h7M12.2 7l2.8 3-2.8 3" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'data.fromTable': icon(
    'ColorFromTable',
    <>
      <rect x="2.5" y="3" width="16" height="14" rx="1" fill={PAGE} />
      <path d="M2.5 3h16v4.7h-16z" fill={BLUE} stroke={BLUE} />
      <path d="M2.5 12.3h16M7.8 7.7V17M13.2 7.7V17" stroke={SOFT} />
      <rect x="2.5" y="3" width="16" height="14" rx="1" />
      <path d="M12.5 19h8M17.8 16.2l3 2.8-3 2.8" stroke={GREEN} strokeWidth={2} />
    </>,
  ),
  'data.recentSources': icon(
    'ColorRecentSources',
    <>
      {page}
      <circle cx="15.5" cy="16" r="5.5" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      <path d="M15.5 13v3.2l2.3 1.4" stroke={BLUE} strokeWidth={1.7} />
    </>,
  ),
  'data.connections': icon(
    'ColorConnections',
    <>
      <ellipse cx="9" cy="5" rx="6" ry="2.3" fill={PAGE} />
      <path d="M3 5v10c0 1.3 2.7 2.3 6 2.3s6-1 6-2.3V5" fill={PAGE} />
      <path d="M3 10c0 1.3 2.7 2.3 6 2.3s6-1 6-2.3" />
      <ellipse cx="9" cy="5" rx="6" ry="2.3" fill={ORANGE} stroke={ORANGE} />
      <path d="M12 19h4.5v-3M16.5 19v2.5M14 13.5h5v2.7h-5z" stroke={BLUE} strokeWidth={1.7} />
    </>,
  ),
  'data.properties': icon(
    'ColorDataProperties',
    <>
      <rect x="3" y="3.5" width="18" height="17" rx="1" fill={PAGE} />
      <path d="M6.5 8h3M6.5 12h3M6.5 16h3" stroke={BLUE} strokeWidth={1.8} />
      <path d="M12 8h6M12 12h6M12 16h6" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'data.reapply': icon(
    'ColorReapply',
    <>
      <path d={funnel} fill={PAGE} />
      <path d="M20.5 15.5a4.3 4.3 0 1 0 .3 3.2" stroke={GREEN} strokeWidth={2} />
      <path d="M21.3 12.5v3.4h-3.4" stroke={GREEN} strokeWidth={2} />
    </>,
  ),
  'data.forecastSheet': icon(
    'ColorForecastSheet',
    <>
      {axes}
      <path d="M5.5 16.5l3.5-4 3 2 2.5-4" stroke={BLUE} strokeWidth={2} />
      <path
        d="M14.5 10.5L21 4.5M14.5 10.5l6.5-1M14.5 10.5l6.5 3.8"
        stroke={ORANGE}
        strokeWidth={1.7}
        strokeDasharray="2.6 1.8"
      />
    </>,
  ),
  // ---------------------------------------------------------------- PivotTable, table, chart tabs
  'sheet.pivot.options': icon(
    'ColorPivotOptions',
    <>
      {report}
      <circle cx="17" cy="17" r="3.4" fill={PAGE} stroke={ORANGE} strokeWidth={2.4} />
      <path d="M17 11.8v1.6M17 20.6v1.6M11.8 17h1.6M20.6 17h1.6" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.fieldSettings': icon(
    'ColorPivotField',
    <>
      <rect x="3" y="4" width="18" height="6.5" rx="1" fill={BLUE} stroke={BLUE} />
      <path d="M6 7.2h8" stroke={PAGE} strokeWidth={1.8} />
      <path d="M3 14.5h8M3 18.5h6" stroke={SOFT} strokeWidth={1.8} />
      <circle cx="17" cy="17" r="3.4" fill={PAGE} stroke={ORANGE} strokeWidth={2.4} />
      <path d="M17 11.8v1.6M17 20.6v1.6M11.8 17h1.6M20.6 17h1.6" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.showDetails': icon(
    'ColorPivotDetails',
    <>
      {report}
      <path d="M12.5 17.5h8M16.5 13.5v8" stroke={GREEN} strokeWidth={2.4} />
    </>,
  ),
  'sheet.pivot.expandField': icon(
    'ColorPivotExpand',
    <>
      <rect x="3" y="4" width="8" height="8" rx="1.5" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      <path d="M5 8h4M7 6v4" stroke={GREEN} strokeWidth={1.8} />
      <path d="M14 8h7M14 14h7M14 19h7" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.collapseField': icon(
    'ColorPivotCollapse',
    <>
      <rect x="3" y="4" width="8" height="8" rx="1.5" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      <path d="M5 8h4" stroke={ORANGE} strokeWidth={1.8} />
      <path d="M14 8h7" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.groupField': icon(
    'ColorPivotGroupField',
    <>
      <rect x="8.5" y="3" width="12.5" height="5" rx="1" fill={ORANGE} stroke={ORANGE} />
      <path d="M8.5 12h12.5M8.5 16h12.5M8.5 20h12.5" stroke={SOFT} strokeWidth={1.8} />
      <path d="M6.5 5.5h-3v14h3" strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.clearMenu': icon(
    'ColorPivotClear',
    <>
      {report}
      <path d="M11.5 18.5l5.5-6 4.5 4-4 4.5h-4z" fill={ORANGE} stroke={ORANGE} />
      <path d="M11 21.5h10" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.selectMenu': icon(
    'ColorPivotSelect',
    <>
      {report}
      <path d="M12.5 10.5l8.5 6-4 .8-1.8 3.9z" fill={PAGE} stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.drillButtons': icon(
    'ColorPivotButtons',
    <>
      <rect x="3" y="3.5" width="7" height="7" rx="1" fill={PAGE} stroke={BLUE} strokeWidth={1.8} />
      <rect
        x="3"
        y="13.5"
        width="7"
        height="7"
        rx="1"
        fill={PAGE}
        stroke={BLUE}
        strokeWidth={1.8}
      />
      <path d="M4.8 7h3.4M6.5 5.3v3.4" stroke={GREEN} strokeWidth={1.6} />
      <path d="M4.8 17h3.4" stroke={ORANGE} strokeWidth={1.6} />
      <path d="M13 7h8M13 17h8" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.fieldHeaders': icon(
    'ColorPivotHeaders',
    <>
      <rect x="3" y="4" width="18" height="16" rx="1" fill={PAGE} />
      <path d="M3 4h18v5H3z" fill={BLUE} stroke={BLUE} />
      <path d="M15.5 5.6h3.6l-1.8 2.2z" fill={PAGE} stroke={PAGE} strokeWidth={0.8} />
      <path d="M6.5 13h11M6.5 16.5h7" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.tableDesign.unlink': icon(
    'ColorTableUnlink',
    <>
      <rect x="2.5" y="3" width="13" height="12" rx="1" fill={PAGE} />
      <path d="M2.5 3h13v3.5h-13z" fill={BLUE} stroke={BLUE} />
      <path d="M2.5 10.7h13M9 6.5V15" stroke={SOFT} />
      <path d="M13 18.5h-1.5a2 2 0 0 1 0-4M18 14.5h1.5a2 2 0 0 1 0 4" strokeWidth={1.8} />
      <path d="M17.8 11.5l-3.6 10" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.groupSelection': icon(
    'ColorPivotGroup',
    <>
      <rect x="8.5" y="3" width="12.5" height="5" rx="1" fill={BLUE} stroke={BLUE} />
      <rect x="8.5" y="10" width="12.5" height="5" rx="1" fill={BLUE} stroke={BLUE} />
      <path d="M6.5 5.5h-3v14h3" strokeWidth={1.8} />
      <path d="M8.5 19.5h12.5" stroke={SOFT} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.ungroupSelection': icon(
    'ColorPivotUngroup',
    <>
      <rect x="8.5" y="3" width="12.5" height="5" rx="1" fill={PAGE} />
      <rect x="8.5" y="10" width="12.5" height="5" rx="1" fill={PAGE} />
      <path d="M6.5 5.5h-3v4M3.5 14v5.5h3" strokeWidth={1.8} />
      {cross(12, 16.5)}
    </>,
  ),
  'sheet.pivot.refresh': icon(
    'ColorPivotRefresh',
    <>
      {report}
      <path d="M20.8 15.8a4.4 4.4 0 1 0 .2 3" stroke={GREEN} strokeWidth={2} />
      <path d="M21.6 12.8v3.4h-3.4" stroke={GREEN} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.refreshAll': icon(
    'ColorPivotRefreshAll',
    <>
      {page}
      <path d="M20.8 15.8a4.4 4.4 0 1 0 .2 3" stroke={GREEN} strokeWidth={2} />
      <path d="M21.6 12.8v3.4h-3.4" stroke={GREEN} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.changeSource': icon(
    'ColorPivotSource',
    <>
      {report}
      <path d="M12.5 19h8M17.8 16.2l3 2.8-3 2.8" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.move': icon(
    'ColorPivotMove',
    <>
      {report}
      <path
        d="M17 13v8.5M12.8 17.2h8.5M15.4 14.4L17 12.8l1.6 1.6M15.4 20.1l1.6 1.6 1.6-1.6"
        stroke={ORANGE}
        strokeWidth={1.6}
      />
    </>,
  ),
  'sheet.pivot.delete': icon(
    'ColorPivotDelete',
    <>
      {report}
      {cross(15.5, 15.5)}
    </>,
  ),
  'sheet.pivot.calculatedField': icon(
    'ColorPivotCalcField',
    <>
      <path d="M9.5 5.5c-2.6-.8-3.4.8-3.7 2.8L4.3 18M3.5 10.5h5" stroke={BLUE} strokeWidth={2} />
      <rect x="11" y="4" width="10.5" height="5.5" rx="1" fill={ORANGE} stroke={ORANGE} />
      <path d="M12 13.5h8.5M12 17.5h6" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.calculatedItem': icon(
    'ColorPivotCalcItem',
    <>
      <path d="M9.5 5.5c-2.6-.8-3.4.8-3.7 2.8L4.3 18M3.5 10.5h5" stroke={BLUE} strokeWidth={2} />
      <path d="M12 5.5h8.5M12 9.5h6" stroke={SOFT} strokeWidth={1.8} />
      <rect x="11" y="13" width="10.5" height="5.5" rx="1" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.pivot.fieldList': icon(
    'ColorPivotFieldList',
    <>
      <rect x="4" y="2.5" width="16" height="19" rx="1" fill={PAGE} />
      <path d="M4 2.5h16v4H4z" fill={BLUE} stroke={BLUE} />
      <path d="M6.8 10l1.2 1.2 2-2.2M6.8 15l1.2 1.2 2-2.2" stroke={GREEN} strokeWidth={1.7} />
      <path d="M12.5 10.5h5M12.5 15.5h5" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.subtotals': icon('ColorPivotSubtotals', <>{lines([0, 3])}</>),
  'sheet.pivot.grandTotals': icon(
    'ColorPivotGrandTotals',
    <>
      {lines([4])}
      <path d="M20 4v16" stroke={BLUE} strokeWidth={2.4} />
    </>,
  ),
  'sheet.pivot.reportLayout': icon(
    'ColorPivotLayout',
    <>
      <path d="M4 4.5h9M4 12.5h9" stroke={BLUE} strokeWidth={2.4} />
      <path d="M8 8.5h12M8 16.5h12M8 20h12" stroke={SOFT} strokeWidth={1.8} />
    </>,
  ),
  'sheet.pivot.blankRows': icon(
    'ColorPivotBlankRows',
    <>
      <path d="M4 4.5h16M4 8h16M4 16h16M4 19.5h16" stroke={SOFT} strokeWidth={1.8} />
      <path d="M4 12h12M13.5 9.8l2.7 2.2-2.7 2.2" stroke={GREEN} strokeWidth={2} />
    </>,
  ),
  'sheet.pivot.styles': icon(
    'ColorPivotStyles',
    <>
      {report}
      <path d="M12 21l1-3 5.5-5.5a1.6 1.6 0 0 1 2.4 2.4L15.3 20z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.chart.addElement': icon(
    'ColorChartAddElement',
    <>
      <path d="M4 20V9h4v11zM9.5 20V4h4v16z" fill={BLUE} stroke={BLUE} />
      <path d="M17.5 12v8M13.8 16h7.4" stroke={PAGE} strokeWidth={4.4} />
      <path d="M17.5 12.4v7.2M13.9 16h7.2" stroke={GREEN} strokeWidth={2.4} />
    </>,
  ),
  'sheet.chart.quickLayout': icon(
    'ColorChartLayout',
    <>
      <rect x="3" y="3" width="18" height="18" rx="1.5" fill={PAGE} />
      <path d="M7 6.5h10" stroke={ORANGE} strokeWidth={2} />
      <path d="M6.5 18v-4M9.8 18v-7M13.1 18v-5" stroke={BLUE} strokeWidth={2.2} />
      <path d="M16.5 11.5h2M16.5 14.5h2M16.5 17.5h2" stroke={GREEN} strokeWidth={1.8} />
    </>,
  ),
  'sheet.chart.format': icon(
    'ColorChartFormat',
    <>
      <path d="M3.5 6h17M3.5 12h17M3.5 18h17" />
      <circle cx="9" cy="6" r="2.4" fill={BLUE} stroke={BLUE} />
      <circle cx="15.5" cy="12" r="2.4" fill={ORANGE} stroke={ORANGE} />
      <circle cx="7" cy="18" r="2.4" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'sheet.chart.colors': icon(
    'ColorChartColors',
    <>
      <path d="M4 20V11h4v9z" fill={BLUE} stroke={BLUE} />
      <path d="M10 20V4h4v16z" fill={ORANGE} stroke={ORANGE} />
      <path d="M16 20v-6h4v6z" fill={GREEN} stroke={GREEN} />
    </>,
  ),
  'sheet.chart.styles': icon(
    'ColorChartStyles',
    <>
      <rect x="2.5" y="3" width="16" height="14" rx="1" fill={PAGE} />
      <path d="M6 14v-3M9.3 14V7M12.6 14v-5" stroke={BLUE} strokeWidth={2.2} />
      <path d="M20.5 9.5l-5.6 7" stroke={ORANGE} strokeWidth={2.4} />
      <path d="M14.6 16.2c-1.9 0-1.5 3-3.6 4 2.3.9 5.4.2 5.4-2.4z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.chart.edit': icon(
    'ColorChartEdit',
    <>
      <path d="M3.5 3.5v17h8" />
      <path d="M7 17v-5M10.5 17V7M14 11V9" stroke={BLUE} strokeWidth={2.4} />
      <path d="M12.8 20.8l.8-3.4 5.6-5.6 2.6 2.6-5.6 5.6z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.chart.switchRowColumn': icon(
    'ColorChartSwitch',
    <>
      <rect x="2.5" y="12" width="9.5" height="9" rx="1" fill={PAGE} />
      <path d="M2.5 15h9.5" stroke={BLUE} strokeWidth={2.2} />
      <rect x="12" y="2.5" width="9.5" height="9" rx="1" fill={PAGE} />
      <path d="M15 2.5v9" stroke={BLUE} strokeWidth={2.2} />
      <path d="M4.5 9.5a5 5 0 0 1 4.6-5M7.6 3l1.8 1.5L7.9 6.3" stroke={ORANGE} />
      <path d="M19.5 14.5a5 5 0 0 1-4.6 5M16.4 21l-1.8-1.5 1.5-1.8" stroke={ORANGE} />
    </>,
  ),
  'sheet.chart.selectData': icon(
    'ColorChartSelectData',
    <>
      {cellsBadge}
      <rect x="7.8" y="7.7" width="10.7" height="9.3" stroke={GREEN} strokeWidth={2} />
      <path d="M14 21.5v-4M17.5 21.5v-7M21 21.5v-5" stroke={BLUE} strokeWidth={2.2} />
    </>,
  ),
  'sheet.chart.editData': icon(
    'ColorChartEditData',
    <>
      <rect x="2.5" y="3" width="16" height="14" rx="1" fill={PAGE} />
      <path d="M2.5 7.5h16M8 3v14M13.2 3v14M2.5 12.2h16" />
      <path d="M11.5 21.5l.8-3.4 6.7-6.7 2.6 2.6-6.7 6.7z" fill={PAGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.chart.refreshData': icon(
    'ColorChartRefreshData',
    <>
      <rect x="2.5" y="3" width="16" height="14" rx="1" fill={PAGE} />
      <path d="M2.5 7.5h16M8 3v14M2.5 12.2h8" />
      <circle cx="16.8" cy="16.5" r="6" fill={PAGE} stroke="none" />
      <path d="M12.8 16a4.2 4.2 0 0 1 7.4-2.3M20.6 11v3h-3" stroke={GREEN} strokeWidth={1.8} />
      <path d="M20.8 17.2a4.2 4.2 0 0 1-7.4 2.3M13 22.2v-3h3" stroke={GREEN} strokeWidth={1.8} />
    </>,
  ),
  'sheet.chart.move': icon(
    'ColorChartMove',
    <>
      <rect x="2.5" y="3" width="13" height="11" rx="1" fill={PAGE} />
      <path d="M6 11.5V9M9 11.5V6M12 11.5V8" stroke={BLUE} strokeWidth={2} />
      <path d="M9 18h10M15.8 14.8L19.2 18l-3.4 3.2" stroke={GREEN} strokeWidth={2.2} />
    </>,
  ),
  'sheet.chart.delete': icon(
    'ColorChartDelete',
    <>
      <path d="M3.5 3.5v17h9" />
      <path d="M7 17v-5M10.5 17V7M14 13V9" stroke={BLUE} strokeWidth={2.4} />
      {cross(15.5, 15.5)}
    </>,
  ),
  'sheet.chart.saveTemplate': icon(
    'ColorChartSaveTemplate',
    <>
      <path d="M4 3.5h13l3.5 3.5v13.5H4z" fill={PAGE} />
      <path d="M8 3.5v4.5h7V3.5" stroke={SOFT} />
      <path d="M8.5 18v-3M12 18v-6M15.5 18v-4" stroke={BLUE} strokeWidth={2.2} />
    </>,
  ),
  'sheet.chart.exportTemplate': icon(
    'ColorChartExportTemplate',
    <>
      <path d="M4 14v6.5h16V14" />
      <path d="M12 16V4.5M7.8 8.5L12 4.3l4.2 4.2" stroke={BLUE} strokeWidth={2.2} />
    </>,
  ),
  'sheet.chart.importTemplate': icon(
    'ColorChartImportTemplate',
    <>
      <path d="M4 14v6.5h16V14" />
      <path d="M12 4v11.5M7.8 11.5L12 15.7l4.2-4.2" stroke={GREEN} strokeWidth={2.2} />
    </>,
  ),
  'sheet.tableDesign.resize': icon(
    'ColorTableResize',
    <>
      <rect x="5" y="6" width="14" height="12" rx="1" fill={PAGE} />
      <path d="M5 6h14v3.5H5z" fill={BLUE} stroke={BLUE} />
      <path d="M12 9.5V18M5 13.8h14" stroke={SOFT} />
      <path d="M12 4V1.8M12 20v2.2M3.2 12H1.5M20.8 12h1.7" stroke={ORANGE} strokeWidth={2.2} />
    </>,
  ),
  'sheet.tableDesign.removeDuplicates': icon(
    'ColorTableDuplicates',
    <>
      <path d="M3 3.5h8v4H3zM3 16h8v4H3z" fill={BLUE} stroke={BLUE} />
      <path d="M3 9.8h8v4H3z" fill={PAGE} />
      <path d="M13.5 5.5h7M13.5 18h7" stroke={SOFT} strokeWidth={1.8} />
      {cross(14, 9.3)}
    </>,
  ),
  'sheet.tableDesign.convert': icon(
    'ColorTableConvert',
    <>
      <rect x="2.5" y="3" width="12" height="9" rx="1" fill={PAGE} />
      <path d="M2.5 3h12v3h-12z" fill={BLUE} stroke={BLUE} />
      <rect x="10" y="12.5" width="11.5" height="8.5" fill={PAGE} />
      <path d="M10 16.7h11.5M15.7 12.5V21" stroke={SOFT} />
      <path d="M3.5 14.5v4h4M5.6 16.4l2 2.1-2 2.1" stroke={ORANGE} strokeWidth={1.8} />
    </>,
  ),
  'sheet.tableDesign.slicer': icon(
    'ColorTableSlicer',
    <>
      <rect x="3" y="2.5" width="14" height="17" rx="1" fill={PAGE} />
      <path d="M3 2.5h14v3.7H3z" fill={BLUE} stroke={BLUE} />
      <path d="M5.5 9h9v3h-9z" fill={GREEN} stroke={GREEN} />
      <path d="M5.5 14.5h5" stroke={SOFT} strokeWidth={2.6} />
      <path d="M11 13.5h11l-4 4.3v4l-3-1.6v-2.4z" fill={ORANGE} stroke={ORANGE} />
    </>,
  ),
  'sheet.tableDesign.totals': icon(
    'ColorTableTotals',
    <>
      <rect x="2.5" y="3" width="19" height="11" rx="1" fill={PAGE} />
      <path d="M2.5 6.7h19M9 3v11M15 3v11" stroke={SOFT} />
      <path d="M2.5 16h19v5h-19z" fill={BLUE} stroke={BLUE} />
      <path d="M9.5 17.3h4M9.5 17.3l2 1.3-2 1.3h4" stroke={PAGE} strokeWidth={1.2} />
    </>,
  ),
};
