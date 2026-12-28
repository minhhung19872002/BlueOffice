/**
 * BlueSheet page looks and data tools: themes (`bo_engine::sheet::look_cmd`; ECMA-376 Part 1,
 * §20.1.6.9 theme), the sheet background (§18.3.1.67 `picture`), Reapply (§18.3.1.2
 * `autoFilter`, §18.3.1.92 `sortState`) and the Forecast Sheet
 * (`bo_engine::sheet::forecast_cmd`).
 */

/** What a theme gallery changes. */
export type ThemePart = 'all' | 'colors' | 'fonts' | 'effects';

/** Result of `workbookThemes`. */
export interface WorkbookThemes {
  themes: {
    id: string;
    /** dk1, lt1, dk2, lt2, accent1–6, hlink, folHlink as `RRGGBB`. */
    colors: string[];
    major: string;
    minor: string;
  }[];
  /** Effect set ids. */
  effects: string[];
  /** Theme / effect set each part of the workbook's theme comes from. */
  current: {
    colors: string | null;
    fonts: string | null;
    effects: string | null;
    /** The fonts of its headings and its text. */
    major?: string;
    minor?: string;
  };
}

/** Result of `forecastInfo`. */
export interface ForecastInfo {
  range: { r0: number; c0: number; r1: number; c1: number };
  /** Headers of the timeline and the values. */
  timeline: string | null;
  values: string | null;
  /** The workbook counts days from 1904. */
  date1904: boolean;
  /** The timeline holds dates. */
  dates: boolean;
  first: number;
  last: number;
  /** Proposed end of the forecast. */
  end: number;
  /** Times in the history. */
  points: number;
}

/** Settings of `forecastSheet`. */
// A type alias (not an interface) so commands stay assignable to `{ cmd: string; … }`.
export type ForecastOptions = {
  end?: number;
  /** The forecast starts after this time of the history. */
  start?: number;
  /** Confidence level in percent; absent: no bounds. */
  confidence?: number;
  /** Season length; absent: detected. */
  seasonality?: number;
  /** Missing points are zeros instead of interpolated. */
  zeros?: boolean;
  /** 1 average, 2 count, 3 counta, 4 max, 5 median, 6 min, 7 sum. */
  aggregation?: number;
  statistics?: boolean;
  /** A column chart instead of a line chart. */
  columns?: boolean;
  /** Names written to the sheet; `{name}` stands for the header of the values. */
  texts?: {
    sheet: string;
    timeline: string;
    values: string;
    forecast: string;
    lower: string;
    upper: string;
    statistics: string[];
  };
};

type Range = { r0: number; c0: number; r1: number; c1: number };

export type SheetLookCommand =
  /** → {@link WorkbookThemes}. */
  | { cmd: 'workbookThemes' }
  /** Changes the theme or one part of it; one undo step. */
  | { cmd: 'applyTheme'; id: string; part?: ThemePart }
  /** → `{ image: string | null }`. */
  | { cmd: 'sheetBackground'; sheet: number }
  /** Picture (base64) tiled behind the cells; absent removes it. One undo step. */
  | { cmd: 'setSheetBackground'; sheet: number; image?: string }
  /** → `{ active }`: Reapply has a filter or a remembered sort to repeat. */
  | { cmd: 'filterState'; sheet: number; row?: number; col?: number }
  /** Sorts and filters again → `{ applied, hidden }`. One undo step. */
  | { cmd: 'reapplyFilter'; sheet: number; row?: number; col?: number }
  /** → {@link ForecastInfo}; error `forecastData`. */
  | { cmd: 'forecastInfo'; sheet: number; range: Range }
  /** A new sheet with the forecast → `{ sheet, name, rows }`. One undo step. */
  | ({ cmd: 'forecastSheet'; sheet: number; range: Range } & ForecastOptions);
