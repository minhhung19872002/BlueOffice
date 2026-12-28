/**
 * The function categories of the Formulas tab (Function Library group): the worksheet
 * functions people reach for by subject. "Insert function" lists every one.
 * ECMA-376 Part 1, §18.17.7 (functions); newer names from [MS-XLSX] §2.2.2 (future functions).
 */
import type { FunctionCategoryId } from './InsertFunctionDialog';

export type FunctionCategory =
  'financial' | 'logical' | 'text' | 'date' | 'lookup' | 'math' | 'more';

const names = (list: string): readonly string[] => list.trim().split(/\s+/);

export const FUNCTION_CATEGORIES: Readonly<Record<FunctionCategory, readonly string[]>> = {
  financial: names(`
    ACCRINT ACCRINTM AMORDEGRC AMORLINC COUPDAYBS COUPDAYS COUPDAYSNC COUPNCD COUPNUM
    COUPPCD CUMIPMT CUMPRINC DB DDB DISC DOLLARDE DOLLARFR DURATION EFFECT FV FVSCHEDULE
    INTRATE IPMT IRR ISPMT MDURATION MIRR NOMINAL NPER NPV ODDFPRICE ODDFYIELD ODDLPRICE
    ODDLYIELD PDURATION PMT PPMT PRICE PRICEDISC PRICEMAT PV RATE RECEIVED RRI SLN SYD
    TBILLEQ TBILLPRICE TBILLYIELD VDB XIRR XNPV YIELD YIELDDISC YIELDMAT
  `),
  logical: names(`
    AND BYCOL BYROW FALSE IF IFERROR IFNA IFS LAMBDA LET MAKEARRAY MAP NOT OR REDUCE SCAN
    SWITCH TRUE XOR
  `),
  text: names(`
    ARRAYTOTEXT CHAR CLEAN CODE CONCAT DOLLAR EXACT FIND FIXED LEFT LEN LOWER MID
    NUMBERVALUE PROPER REPLACE REPT RIGHT SEARCH SUBSTITUTE T TEXT TEXTAFTER TEXTBEFORE
    TEXTJOIN TEXTSPLIT TRIM UNICHAR UNICODE UPPER VALUE VALUETOTEXT
  `),
  date: names(`
    DATE DATEVALUE DAY DAYS DAYS360 EDATE EOMONTH HOUR ISOWEEKNUM MINUTE MONTH NETWORKDAYS
    NETWORKDAYS.INTL NOW SECOND TIME TIMEVALUE TODAY WEEKDAY WEEKNUM WORKDAY WORKDAY.INTL
    YEAR YEARFRAC
  `),
  lookup: names(`
    ADDRESS AREAS CHOOSE CHOOSECOLS CHOOSEROWS COLUMN COLUMNS DROP EXPAND FILTER FORMULATEXT
    GETPIVOTDATA HLOOKUP HSTACK HYPERLINK INDEX INDIRECT LOOKUP MATCH OFFSET ROW ROWS SORT
    SORTBY TAKE TOCOL TOROW TRANSPOSE UNIQUE VLOOKUP VSTACK WRAPCOLS WRAPROWS XLOOKUP XMATCH
  `),
  math: names(`
    ABS ACOS ACOSH AGGREGATE ARABIC ASIN ASINH ATAN ATAN2 ATANH BASE CEILING.MATH COMBIN
    COMBINA COS COSH COT DECIMAL DEGREES EVEN EXP FACT FACTDOUBLE FLOOR.MATH GCD INT LCM LN
    LOG LOG10 MDETERM MINVERSE MMULT MOD MROUND MULTINOMIAL MUNIT ODD PI POWER PRODUCT
    QUOTIENT RADIANS RAND RANDARRAY RANDBETWEEN ROMAN ROUND ROUNDDOWN ROUNDUP SEQUENCE SIGN
    SIN SINH SQRT SQRTPI SUBTOTAL SUM SUMIF SUMIFS SUMPRODUCT SUMSQ TAN TANH TRUNC
  `),
  more: names(`
    AVERAGE AVERAGEIF AVERAGEIFS CORREL COUNT COUNTA COUNTBLANK COUNTIF COUNTIFS
    FORECAST.LINEAR FREQUENCY GROWTH INTERCEPT LARGE LINEST MAX MAXIFS MEDIAN MIN MINIFS
    MODE.SNGL PERCENTILE.INC QUARTILE.INC RANK.EQ RSQ SLOPE SMALL STDEV.P STDEV.S TREND
    VAR.P VAR.S CONVERT DEC2BIN DEC2HEX HEX2DEC CELL ERROR.TYPE ISBLANK ISERROR ISEVEN
    ISFORMULA ISNA ISNUMBER ISODD ISTEXT N NA TYPE
  `),
};

/** Functions of the "Recently used" menu before any was inserted. */
const STARTERS = ['SUM', 'AVERAGE', 'IF', 'COUNT', 'MAX', 'VLOOKUP', 'SUMIF', 'ROUND'];
const RECENT_KEY = 'blueoffice.sheet.recentFunctions';
const RECENT_MAX = 10;

/** The category Insert Function opens with: the one chosen last, at first the recent ones. */
class FunctionChoice {
  category: FunctionCategoryId = 'recent';

  keep(category: FunctionCategoryId): void {
    this.category = category;
  }
}
export const functionChoice = new FunctionChoice();

/** The functions inserted last on this device, then the starters. */
export function recentFunctions(): string[] {
  let stored: unknown = [];
  try {
    stored = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]');
  } catch {
    // Unreadable or no storage: the starters.
  }
  const list = Array.isArray(stored)
    ? stored.filter((x): x is string => typeof x === 'string' && /^[A-Z][A-Z0-9.]*$/.test(x))
    : [];
  return [...new Set([...list, ...STARTERS])].slice(0, RECENT_MAX);
}

export function rememberFunction(name: string): void {
  const list = [...new Set([name, ...recentFunctions()])].slice(0, RECENT_MAX);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch {
    // No storage: not remembered.
  }
}
