/**
 * The worksheet functions with their category and arguments (own wording; `[x]` optional, `…`
 * repeats the arguments before it that carry the last number). The descriptions are texts of
 * packages/i18n (`sheetFnHelp`). ECMA-376 Part 1, §18.17.7; newer functions [MS-XLSX] §2.2.2.
 */

/** Category → one function a line: its name, then its arguments. */
export const FUNCTION_LINES = {
  compat: `
    BETADIST x alpha beta [lower] [upper]
    BETAINV probability alpha beta [lower] [upper]
    BINOMDIST successes trials probability cumulative
    CEILING number multiple
    CHIDIST x degrees
    CHIINV probability degrees
    CHITEST actual_range expected_range
    CONCATENATE text1 [text2] …
    CONFIDENCE alpha deviation size
    COVAR array1 array2
    CRITBINOM trials probability alpha
    EXPONDIST x lambda cumulative
    FDIST x degrees1 degrees2
    FINV probability degrees1 degrees2
    FLOOR number multiple
    FORECAST x known_ys known_xs
    FTEST array1 array2
    GAMMADIST x alpha beta cumulative
    GAMMAINV probability alpha beta
    HYPGEOMDIST sample_successes sample_size successes size
    LOGINV probability mean deviation
    LOGNORMDIST x mean deviation
    MODE number1 [number2] …
    NEGBINOMDIST failures successes probability
    NORMDIST x mean deviation cumulative
    NORMINV probability mean deviation
    NORMSDIST z
    NORMSINV probability
    PERCENTILE array k
    PERCENTRANK array x [digits]
    POISSON x mean cumulative
    QUARTILE array quart
    RANK number ref [order]
    STDEV number1 [number2] …
    STDEVP number1 [number2] …
    TDIST x degrees tails
    TINV probability degrees
    TTEST array1 array2 tails type
    VAR number1 [number2] …
    VARP number1 [number2] …
    WEIBULL x alpha beta cumulative
    ZTEST array x [sigma]
  `,
  db: `
    DAVERAGE database field criteria
    DCOUNT database field criteria
    DCOUNTA database field criteria
    DGET database field criteria
    DMAX database field criteria
    DMIN database field criteria
    DPRODUCT database field criteria
    DSTDEV database field criteria
    DSTDEVP database field criteria
    DSUM database field criteria
    DVAR database field criteria
    DVARP database field criteria
  `,
  date: `
    DATE year month day
    DATEDIF start_date end_date unit
    DATEVALUE date_text
    DAY date
    DAYS end_date start_date
    DAYS360 start_date end_date [method]
    EDATE start_date months
    EOMONTH start_date months
    HOUR time
    ISOWEEKNUM date
    MINUTE time
    MONTH date
    NETWORKDAYS start_date end_date [holidays]
    NETWORKDAYS.INTL start_date end_date [weekend] [holidays]
    NOW
    SECOND time
    TIME hour minute second
    TIMEVALUE time_text
    TODAY
    WEEKDAY date [type]
    WEEKNUM date [type]
    WORKDAY start_date days [holidays]
    WORKDAY.INTL start_date days [weekend] [holidays]
    YEAR date
    YEARFRAC start_date end_date [basis]
  `,
  eng: `
    BESSELI x order
    BESSELJ x order
    BESSELK x order
    BESSELY x order
    BIN2DEC number
    BIN2HEX number [places]
    BIN2OCT number [places]
    BITAND number1 number2
    BITLSHIFT number bits
    BITOR number1 number2
    BITRSHIFT number bits
    BITXOR number1 number2
    COMPLEX real imaginary [suffix]
    CONVERT number from_unit to_unit
    DEC2BIN number [places]
    DEC2HEX number [places]
    DEC2OCT number [places]
    DELTA number1 [number2]
    ERF lower [upper]
    ERF.PRECISE x
    ERFC x
    ERFC.PRECISE x
    GESTEP number [step]
    HEX2BIN number [places]
    HEX2DEC number
    HEX2OCT number [places]
    IMABS complex
    IMAGINARY complex
    IMARGUMENT complex
    IMCONJUGATE complex
    IMCOS complex
    IMCOSH complex
    IMCOT complex
    IMCSC complex
    IMCSCH complex
    IMDIV complex1 complex2
    IMEXP complex
    IMLN complex
    IMLOG10 complex
    IMLOG2 complex
    IMPOWER complex power
    IMPRODUCT complex1 [complex2] …
    IMREAL complex
    IMSEC complex
    IMSECH complex
    IMSIN complex
    IMSINH complex
    IMSQRT complex
    IMSUB complex1 complex2
    IMSUM complex1 [complex2] …
    IMTAN complex
    OCT2BIN number [places]
    OCT2DEC number
    OCT2HEX number [places]
  `,
  fin: `
    ACCRINT issue first_interest settlement rate par frequency [basis] [from_issue]
    ACCRINTM issue settlement rate par [basis]
    AMORDEGRC cost purchase_date first_period salvage period rate [basis]
    AMORLINC cost purchase_date first_period salvage period rate [basis]
    COUPDAYBS settlement maturity frequency [basis]
    COUPDAYS settlement maturity frequency [basis]
    COUPDAYSNC settlement maturity frequency [basis]
    COUPNCD settlement maturity frequency [basis]
    COUPNUM settlement maturity frequency [basis]
    COUPPCD settlement maturity frequency [basis]
    CUMIPMT rate periods present_value start_period end_period when
    CUMPRINC rate periods present_value start_period end_period when
    DB cost salvage life period [first_months]
    DDB cost salvage life period [factor]
    DISC settlement maturity price redemption [basis]
    DOLLARDE fractional_price fraction
    DOLLARFR decimal_price fraction
    DURATION settlement maturity coupon yield frequency [basis]
    EFFECT nominal_rate periods
    FV rate periods payment [present_value] [when]
    FVSCHEDULE principal schedule
    INTRATE settlement maturity investment redemption [basis]
    IPMT rate period periods present_value [future_value] [when]
    IRR values [guess]
    ISPMT rate period periods present_value
    MDURATION settlement maturity coupon yield frequency [basis]
    MIRR values finance_rate reinvest_rate
    NOMINAL effective_rate periods
    NPER rate payment present_value [future_value] [when]
    NPV rate value1 [value2] …
    ODDFPRICE settlement maturity issue first_coupon rate yield redemption frequency [basis]
    ODDFYIELD settlement maturity issue first_coupon rate price redemption frequency [basis]
    ODDLPRICE settlement maturity last_interest rate yield redemption frequency [basis]
    ODDLYIELD settlement maturity last_interest rate price redemption frequency [basis]
    PDURATION rate present_value future_value
    PMT rate periods present_value [future_value] [when]
    PPMT rate period periods present_value [future_value] [when]
    PRICE settlement maturity rate yield redemption frequency [basis]
    PRICEDISC settlement maturity discount redemption [basis]
    PRICEMAT settlement maturity issue rate yield [basis]
    PV rate periods payment [future_value] [when]
    RATE periods payment present_value [future_value] [when] [guess]
    RECEIVED settlement maturity investment discount [basis]
    RRI periods present_value future_value
    SLN cost salvage life
    SYD cost salvage life period
    TBILLEQ settlement maturity discount
    TBILLPRICE settlement maturity discount
    TBILLYIELD settlement maturity price
    VDB cost salvage life start_period end_period [factor] [no_switch]
    XIRR values dates [guess]
    XNPV rate values dates
    YIELD settlement maturity rate price redemption frequency [basis]
    YIELDDISC settlement maturity price redemption [basis]
    YIELDMAT settlement maturity issue rate price [basis]
  `,
  info: `
    CELL info_type [reference]
    ERROR.TYPE error
    INFO info_type
    ISBLANK value
    ISERR value
    ISERROR value
    ISEVEN number
    ISFORMULA reference
    ISLOGICAL value
    ISNA value
    ISNONTEXT value
    ISNUMBER value
    ISODD number
    ISOMITTED argument
    ISREF value
    ISTEXT value
    N value
    NA
    SHEET [value]
    SHEETS [reference]
    TYPE value
  `,
  logic: `
    AND test1 [test2] …
    BYCOL array function
    BYROW array function
    FALSE
    IF test value_if_true [value_if_false]
    IFERROR value value_if_error
    IFNA value value_if_na
    IFS test1 value1 [test2] [value2] …
    LAMBDA [parameter1] [parameter2] … calculation
    LET name1 name_value1 [name2] [name_value2] … calculation
    MAKEARRAY rows columns function
    MAP array1 [array2] … function
    NOT test
    OR test1 [test2] …
    REDUCE [initial] array function
    SCAN [initial] array function
    SWITCH expression case1 result1 [case2] [result2] …
    TRUE
    XOR test1 [test2] …
  `,
  lookup: `
    ADDRESS row column [absolute] [a1_style] [sheet]
    AREAS reference
    CHOOSE index value1 [value2] …
    CHOOSECOLS array column1 [column2] …
    CHOOSEROWS array row1 [row2] …
    COLUMN [reference]
    COLUMNS array
    DROP array rows [columns]
    EXPAND array rows [columns] [pad_with]
    FILTER array include [if_empty]
    FORMULATEXT reference
    GETPIVOTDATA data_field pivot_table [field1] [item1] …
    GROUPBY row_fields values function [headers] [totals] [sort_order] [filter]
    HLOOKUP lookup_value table row_index [approximate]
    HSTACK array1 [array2] …
    HYPERLINK link [friendly_name]
    IMAGE source [alt_text] [sizing] [height] [width]
    INDEX array row [column]
    INDIRECT ref_text [a1_style]
    LOOKUP lookup_value lookup_vector [result_vector]
    MATCH lookup_value lookup_array [match_type]
    OFFSET reference rows columns [height] [width]
    PIVOTBY row_fields column_fields values function [headers] [row_totals] [row_sort] [column_totals] [column_sort] [filter] [relative_to]
    ROW [reference]
    ROWS array
    RTD program server topic1 [topic2] …
    SORT array [sort_index] [order] [by_column]
    SORTBY array by_array1 [order1] [by_array2] [order2] …
    TAKE array rows [columns]
    TOCOL array [ignore] [by_column]
    TOROW array [ignore] [by_column]
    TRANSPOSE array
    TRIMRANGE range [trim_rows] [trim_columns]
    UNIQUE array [by_column] [exactly_once]
    VLOOKUP lookup_value table column_index [approximate]
    VSTACK array1 [array2] …
    WRAPCOLS vector count [pad_with]
    WRAPROWS vector count [pad_with]
    XLOOKUP lookup_value lookup_array return_array [if_not_found] [match_mode] [search_mode]
    XMATCH lookup_value lookup_array [match_mode] [search_mode]
  `,
  math: `
    ABS number
    ACOS number
    ACOSH number
    ACOT number
    ACOTH number
    AGGREGATE function_number options ref1 [ref2] …
    ARABIC roman_text
    ASIN number
    ASINH number
    ATAN number
    ATAN2 x y
    ATANH number
    BASE number radix [min_length]
    CEILING.MATH number [multiple] [mode]
    CEILING.PRECISE number [multiple]
    COMBIN number chosen
    COMBINA number chosen
    COS angle
    COSH number
    COT angle
    COTH number
    CSC angle
    CSCH number
    DECIMAL text radix
    DEGREES angle
    EVEN number
    EXP number
    FACT number
    FACTDOUBLE number
    FLOOR.MATH number [multiple] [mode]
    FLOOR.PRECISE number [multiple]
    GCD number1 [number2] …
    INT number
    ISO.CEILING number [multiple]
    LCM number1 [number2] …
    LN number
    LOG number [base]
    LOG10 number
    MDETERM array
    MINVERSE array
    MMULT array1 array2
    MOD number divisor
    MROUND number multiple
    MULTINOMIAL number1 [number2] …
    MUNIT dimension
    ODD number
    PERCENTOF subset all
    PI
    POWER number power
    PRODUCT number1 [number2] …
    QUOTIENT numerator denominator
    RADIANS angle
    RAND
    RANDARRAY [rows] [columns] [min] [max] [whole]
    RANDBETWEEN bottom top
    ROMAN number [form]
    ROUND number digits
    ROUNDDOWN number digits
    ROUNDUP number digits
    SEC angle
    SECH number
    SEQUENCE rows [columns] [start] [step]
    SERIESSUM x power step coefficients
    SIGN number
    SIN angle
    SINH number
    SQRT number
    SQRTPI number
    SUBTOTAL function_number ref1 [ref2] …
    SUM number1 [number2] …
    SUMIF range criteria [sum_range]
    SUMIFS sum_range criteria_range1 criteria1 [criteria_range2] [criteria2] …
    SUMPRODUCT array1 [array2] …
    SUMSQ number1 [number2] …
    SUMX2MY2 array_x array_y
    SUMX2PY2 array_x array_y
    SUMXMY2 array_x array_y
    TAN angle
    TANH number
    TRUNC number [digits]
  `,
  stat: `
    AVEDEV number1 [number2] …
    AVERAGE number1 [number2] …
    AVERAGEA value1 [value2] …
    AVERAGEIF range criteria [average_range]
    AVERAGEIFS average_range criteria_range1 criteria1 [criteria_range2] [criteria2] …
    BETA.DIST x alpha beta cumulative [lower] [upper]
    BETA.INV probability alpha beta [lower] [upper]
    BINOM.DIST successes trials probability cumulative
    BINOM.DIST.RANGE trials probability successes [successes_to]
    BINOM.INV trials probability alpha
    CHISQ.DIST x degrees cumulative
    CHISQ.DIST.RT x degrees
    CHISQ.INV probability degrees
    CHISQ.INV.RT probability degrees
    CHISQ.TEST actual_range expected_range
    CONFIDENCE.NORM alpha deviation size
    CONFIDENCE.T alpha deviation size
    CORREL array1 array2
    COUNT value1 [value2] …
    COUNTA value1 [value2] …
    COUNTBLANK range
    COUNTIF range criteria
    COUNTIFS criteria_range1 criteria1 [criteria_range2] [criteria2] …
    COVARIANCE.P array1 array2
    COVARIANCE.S array1 array2
    DEVSQ number1 [number2] …
    EXPON.DIST x lambda cumulative
    F.DIST x degrees1 degrees2 cumulative
    F.DIST.RT x degrees1 degrees2
    F.INV probability degrees1 degrees2
    F.INV.RT probability degrees1 degrees2
    F.TEST array1 array2
    FISHER x
    FISHERINV y
    FORECAST.ETS target_date values timeline [seasonality] [completion] [aggregation]
    FORECAST.ETS.CONFINT target_date values timeline [confidence] [seasonality] [completion] [aggregation]
    FORECAST.ETS.SEASONALITY values timeline [completion] [aggregation]
    FORECAST.ETS.STAT values timeline statistic [seasonality] [completion] [aggregation]
    FORECAST.LINEAR x known_ys known_xs
    FREQUENCY data bins
    GAMMA x
    GAMMA.DIST x alpha beta cumulative
    GAMMA.INV probability alpha beta
    GAMMALN x
    GAMMALN.PRECISE x
    GAUSS z
    GEOMEAN number1 [number2] …
    GROWTH known_ys [known_xs] [new_xs] [constant]
    HARMEAN number1 [number2] …
    HYPGEOM.DIST sample_successes sample_size successes size cumulative
    INTERCEPT known_ys known_xs
    KURT number1 [number2] …
    LARGE array k
    LINEST known_ys [known_xs] [constant] [statistics]
    LOGEST known_ys [known_xs] [constant] [statistics]
    LOGNORM.DIST x mean deviation cumulative
    LOGNORM.INV probability mean deviation
    MAX number1 [number2] …
    MAXA value1 [value2] …
    MAXIFS max_range criteria_range1 criteria1 [criteria_range2] [criteria2] …
    MEDIAN number1 [number2] …
    MIN number1 [number2] …
    MINA value1 [value2] …
    MINIFS min_range criteria_range1 criteria1 [criteria_range2] [criteria2] …
    MODE.MULT number1 [number2] …
    MODE.SNGL number1 [number2] …
    NEGBINOM.DIST failures successes probability cumulative
    NORM.DIST x mean deviation cumulative
    NORM.INV probability mean deviation
    NORM.S.DIST z cumulative
    NORM.S.INV probability
    PEARSON array1 array2
    PERCENTILE.EXC array k
    PERCENTILE.INC array k
    PERCENTRANK.EXC array x [digits]
    PERCENTRANK.INC array x [digits]
    PERMUT number chosen
    PERMUTATIONA number chosen
    PHI x
    POISSON.DIST x mean cumulative
    PROB x_range probability_range lower [upper]
    QUARTILE.EXC array quart
    QUARTILE.INC array quart
    RANK.AVG number ref [order]
    RANK.EQ number ref [order]
    RSQ known_ys known_xs
    SKEW number1 [number2] …
    SKEW.P number1 [number2] …
    SLOPE known_ys known_xs
    SMALL array k
    STANDARDIZE x mean deviation
    STDEV.P number1 [number2] …
    STDEV.S number1 [number2] …
    STDEVA value1 [value2] …
    STDEVPA value1 [value2] …
    STEYX known_ys known_xs
    T.DIST x degrees cumulative
    T.DIST.2T x degrees
    T.DIST.RT x degrees
    T.INV probability degrees
    T.INV.2T probability degrees
    T.TEST array1 array2 tails type
    TREND known_ys [known_xs] [new_xs] [constant]
    TRIMMEAN array share
    VAR.P number1 [number2] …
    VAR.S number1 [number2] …
    VARA value1 [value2] …
    VARPA value1 [value2] …
    WEIBULL.DIST x alpha beta cumulative
    Z.TEST array x [sigma]
  `,
  text: `
    ARRAYTOTEXT array [format]
    ASC text
    BAHTTEXT number
    CHAR number
    CLEAN text
    CODE text
    CONCAT text1 [text2] …
    DBCS text
    DOLLAR number [decimals]
    EXACT text1 text2
    FIND find_text within_text [start]
    FINDB find_text within_text [start]
    FIXED number [decimals] [no_separator]
    LEFT text [count]
    LEFTB text [bytes]
    LEN text
    LENB text
    LOWER text
    MID text start count
    MIDB text start bytes
    NUMBERVALUE text [decimal_separator] [group_separator]
    PHONETIC reference
    PROPER text
    REGEXEXTRACT text pattern [mode] [ignore_case]
    REGEXREPLACE text pattern replacement [occurrence] [ignore_case]
    REGEXTEST text pattern [ignore_case]
    REPLACE old_text start count new_text
    REPLACEB old_text start bytes new_text
    REPT text times
    RIGHT text [count]
    RIGHTB text [bytes]
    SEARCH find_text within_text [start]
    SEARCHB find_text within_text [start]
    SUBSTITUTE text old_text new_text [occurrence]
    T value
    TEXT value format
    TEXTAFTER text delimiter [occurrence] [ignore_case] [match_end] [if_not_found]
    TEXTBEFORE text delimiter [occurrence] [ignore_case] [match_end] [if_not_found]
    TEXTJOIN delimiter ignore_empty text1 [text2] …
    TEXTSPLIT text column_delimiter [row_delimiter] [ignore_empty] [ignore_case] [pad_with]
    TRIM text
    UNICHAR number
    UNICODE text
    UPPER text
    VALUE text
    VALUETOTEXT value [format]
    BO.DOCSO number [unit]
  `,
  web: `
    ENCODEURL text
    FILTERXML xml xpath
    WEBSERVICE url
  `,
} as const;
