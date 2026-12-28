//! Formulas of files from before results spilled over several cells. There, a range where one
//! value belongs stands for its cell in the row or column of the formula (implicit intersection,
//! ECMA-376 Part 1, §18.17.2.4), and nothing in the file says so. Read into a workbook whose
//! formulas spill, such a place gets the operator `@`; written, the operator goes away again
//! where a reader of the file puts it back by the same rules.

use crate::ast::{BinaryOp, Expr, StructItem, StructRef, UnaryOp};
use crate::format::format;
use crate::parser::parse;
use crate::reference::Reference;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// What a place in a formula takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// One value: a range is intersected.
    Value,
    /// A range as it is, but arithmetic on ranges works on single values.
    Range,
    /// Everything, arithmetic on whole ranges included.
    Array,
}

/// What the functions take, observed in the token classes the reference application saves
/// ([MS-XLS] 2.2.2.1, [MS-XLSB] 2.2.2.1: reference, value and array): one letter an argument,
/// the last one (or the group in brackets) repeated, and after `>` what the function gives.
/// `V` one value, `v` one value also inside an array formula, `R` a range, `B` and `A` a range
/// or a calculated array. A function that is not listed takes and gives values; the functions
/// that came with spilling results are listed by what they are for.
const FUNCTIONS: &[(&str, &str)] = &[
    (
        "R>V",
        "BESSELI BESSELJ BESSELK BESSELY BIN2DEC CONVERT CUMIPMT CUMPRINC DOLLARDE \
         DOLLARFR EFFECT FVSCHEDULE HEX2DEC IMARGUMENT IMCONJUGATE IMCOS IMDIV IMEXP IMLN IMLOG10 \
         IMLOG2 IMPOWER IMSIN IMSQRT IMSUB NOMINAL OCT2DEC SERIESSUM TBILLEQ TBILLPRICE \
         TBILLYIELD XNPV PHONETIC RTD SHEETS \
         ACCRINT ACCRINTM AMORDEGRC AMORLINC AND AREAS AVEDEV AVERAGE AVERAGEA BIN2HEX \
         BIN2OCT COLUMN COMPLEX CONCAT COUNT COUNTA COUNTBLANK COUPDAYBS COUPDAYS \
         COUPDAYSNC COUPNCD COUPNUM COUPPCD DAVERAGE DCOUNT DCOUNTA DEC2BIN DEC2HEX \
         DEC2OCT DELTA DEVSQ DGET DISC DMAX DMIN DPRODUCT DSTDEV DSTDEVP DSUM DURATION \
         DVAR DVARP EDATE EOMONTH ERF ERF.PRECISE ERFC ERFC.PRECISE FACTDOUBLE \
         FORMULATEXT GCD GEOMEAN GESTEP HARMEAN HEX2BIN HEX2OCT IMABS IMAGINARY IMCOSH \
         IMCOT IMCSC IMCSCH IMPRODUCT IMREAL IMSEC IMSECH IMSINH IMSUM IMTAN INTRATE \
         ISEVEN ISFORMULA ISODD ISREF KURT LCM MAX MAXA MDURATION MEDIAN MIN MINA \
         MROUND MULTINOMIAL N NETWORKDAYS OCT2BIN OCT2HEX ODDFPRICE ODDFYIELD ODDLPRICE \
         ODDLYIELD OR PRICE PRICEDISC PRICEMAT PRODUCT QUOTIENT RANDBETWEEN RECEIVED \
         ROW SHEET SKEW SKEW.P SQRTPI STDEV STDEV.P STDEV.S STDEVA STDEVP STDEVPA SUM \
         SUMSQ T VAR VAR.P VAR.S VARA VARP VARPA WEEKNUM WORKDAY XIRR XOR YEARFRAC \
         YIELD YIELDDISC YIELDMAT",
    ),
    (
        "A>V",
        "CHISQ.TEST CHITEST CORREL COVAR COVARIANCE.P COVARIANCE.S F.TEST FTEST \
         INTERCEPT MDETERM MODE MODE.SNGL PEARSON RSQ SLOPE STEYX SUMPRODUCT SUMX2MY2 \
         SUMX2PY2 SUMXMY2",
    ),
    (
        "RV>V",
        "COUNTIF LARGE PERCENTILE PERCENTILE.EXC PERCENTILE.INC PERCENTRANK \
         PERCENTRANK.EXC PERCENTRANK.INC QUARTILE QUARTILE.EXC QUARTILE.INC SMALL \
         TRIMMEAN Z.TEST ZTEST",
    ),
    ("R(RV)>V", "AVERAGEIFS MAXIFS MINIFS SUMIFS"),
    ("VRV>V", "RANK RANK.AVG RANK.EQ"),
    ("AAV>V", "PROB T.TEST TTEST"),
    ("VR>V", "MATCH NPV SUBTOTAL"),
    ("vR>V", "CELL IFERROR IFNA"),
    ("B>V", "COLUMNS ROWS"),
    ("A>A", "MINVERSE MMULT MODE.MULT"),
    ("RVR>V", "AVERAGEIF SUMIF TEXTJOIN"),
    ("VA>V", "FORECAST FORECAST.LINEAR"),
    ("RRVR>V", "NETWORKDAYS.INTL WORKDAY.INTL"),
    ("BV>V", "IRR MIRR"),
    ("vR>R", "CHOOSE IF"),
    ("vRRv>V", "HLOOKUP VLOOKUP"),
    ("v>V", "FILTERXML HYPERLINK"),
    ("v>A", "MUNIT TRANSPOSE"),
    ("VBBV>V", "FORECAST.ETS FORECAST.ETS.CONFINT"),
    ("BBV>V", "FORECAST.ETS.SEASONALITY FORECAST.ETS.STAT"),
    ("BBBR>A", "GROWTH TREND"),
    ("BBR>A", "LINEST LOGEST"),
    ("(vR)>R", "IFS"),
    ("v(vR)>R", "SWITCH"),
    ("RRV>V", "GETPIVOTDATA"),
    ("Bv>R", "INDEX"),
    ("V>R", "INDIRECT"),
    ("VB>V", "LOOKUP"),
    ("RV>R", "OFFSET"),
    ("VVBR>V", "AGGREGATE"),
    ("(RV)>V", "COUNTIFS"),
    ("B>A", "FREQUENCY"),
    (
        "B>A",
        "SORT SORTBY UNIQUE FILTER SEQUENCE RANDARRAY HSTACK VSTACK TOCOL TOROW TAKE \
         DROP CHOOSECOLS CHOOSEROWS EXPAND WRAPROWS WRAPCOLS TRIMRANGE GROUPBY PIVOTBY \
         MAKEARRAY MAP REDUCE SCAN BYROW BYCOL",
    ),
    ("VBBV>R", "XLOOKUP"),
    ("VBV>V", "XMATCH"),
    ("V>A", "TEXTSPLIT REGEXEXTRACT"),
    ("BV>V", "ARRAYTOTEXT"),
    ("B>V", "PERCENTOF"),
];

/// Functions of values that are known: any other name with arguments is a function of a user.
const PLAIN: &str = "BO.DOCSO TRUE FALSE NA NOW TODAY PI RAND BAHTTEXT MIDB REPLACEB TEXTBEFORE TEXTAFTER REGEXTEST REGEXREPLACE \
    VALUETOTEXT IMAGE WEBSERVICE ABS ACOS ACOSH ACOT ACOTH ADDRESS ARABIC ASC ASIN ASINH ATAN ATAN2 ATANH BASE BETA.DIST \
    BETA.INV BETADIST BETAINV BINOM.DIST BINOM.DIST.RANGE BINOM.INV BINOMDIST BITAND BITLSHIFT \
    BITOR BITRSHIFT BITXOR CEILING CEILING.MATH CEILING.PRECISE CHAR CHIDIST CHIINV CHISQ.DIST \
    CHISQ.DIST.RT CHISQ.INV CHISQ.INV.RT CLEAN CODE COMBIN COMBINA CONCATENATE CONFIDENCE \
    CONFIDENCE.NORM CONFIDENCE.T COS COSH COT COTH CRITBINOM CSC CSCH DATE DATEDIF DATEVALUE DAY \
    DAYS DAYS360 DB DBCS DDB DECIMAL DEGREES DOLLAR ENCODEURL ERROR.TYPE EVEN EXACT EXP \
    EXPON.DIST EXPONDIST F.DIST F.DIST.RT F.INV F.INV.RT FACT FDIST FIND FINDB FINV FISHER \
    FISHERINV FIXED FLOOR FLOOR.MATH FLOOR.PRECISE FV GAMMA GAMMA.DIST GAMMA.INV GAMMADIST \
    GAMMAINV GAMMALN GAMMALN.PRECISE GAUSS HOUR HYPGEOM.DIST HYPGEOMDIST INFO INT IPMT ISBLANK \
    ISERR ISERROR ISLOGICAL ISNA ISNONTEXT ISNUMBER ISO.CEILING ISOWEEKNUM ISPMT ISTEXT LEFT \
    LEFTB LEN LENB LN LOG LOG10 LOGINV LOGNORM.DIST LOGNORM.INV LOGNORMDIST LOWER MID MINUTE MOD \
    MONTH NEGBINOM.DIST NEGBINOMDIST NORM.DIST NORM.INV NORM.S.DIST NORM.S.INV NORMDIST NORMINV \
    NORMSDIST NORMSINV NOT NPER NUMBERVALUE ODD PDURATION PERMUT PERMUTATIONA PHI PMT POISSON \
    POISSON.DIST POWER PPMT PROPER PV RADIANS RATE REPLACE REPT RIGHT RIGHTB ROMAN ROUND \
    ROUNDDOWN ROUNDUP RRI SEARCH SEARCHB SEC SECH SECOND SIGN SIN SINH SLN SQRT STANDARDIZE \
    SUBSTITUTE SYD T.DIST T.DIST.2T T.DIST.RT T.INV T.INV.2T TAN TANH TDIST TEXT TIME TIMEVALUE \
    TINV TRIM TRUNC TYPE UNICHAR UNICODE UPPER VALUE VDB WEEKDAY WEIBULL WEIBULL.DIST YEAR";

/// Functions that hand on the arguments they choose from: what is wanted of the function is
/// wanted of those.
const CHOOSING: [&str; 6] = ["IF", "IFS", "SWITCH", "CHOOSE", "IFERROR", "IFNA"];

/// Functions whose result can take several cells without a range in the formula.
const MAKING: [&str; 6] = [
    "INDIRECT",
    "OFFSET",
    "SEQUENCE",
    "RANDARRAY",
    "MUNIT",
    "MAKEARRAY",
];

struct Spec {
    args: Vec<u8>,
    /// Where the repeated letters of `args` start.
    repeat: usize,
    gives: Class,
}

impl Spec {
    fn new(pattern: &str) -> Spec {
        let (args, gives) = pattern.split_once('>').unwrap_or((pattern, "V"));
        let letters: Vec<u8> = args.bytes().filter(|b| !matches!(b, b'(' | b')')).collect();
        let last = letters.len().saturating_sub(1);
        Spec {
            repeat: args.find('(').unwrap_or(last),
            args: letters,
            gives: match gives {
                "R" => Class::Range,
                "A" => Class::Array,
                _ => Class::Value,
            },
        }
    }

    /// The letter of argument `i`.
    fn letter(&self, i: usize) -> u8 {
        let group = self.args.len().saturating_sub(self.repeat).max(1);
        let i = if i < self.args.len() {
            i
        } else {
            self.repeat + (i - self.repeat) % group
        };
        self.args.get(i).copied().unwrap_or(b'V')
    }
}

fn spec(name: &str) -> Option<&'static Spec> {
    static ALL: OnceLock<HashMap<&'static str, Spec>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let plain = PLAIN.split_ascii_whitespace().map(|n| (n, Spec::new("V")));
        let others = FUNCTIONS.iter().flat_map(|(pattern, names)| {
            names
                .split_ascii_whitespace()
                .map(|n| (n, Spec::new(pattern)))
        });
        plain.chain(others).collect()
    });
    all.get(name)
}

/// Whether the arguments for one value of `name` take no range of several cells: they are saved
/// as references, which such a function does not intersect.
pub(crate) fn exact(name: &str) -> bool {
    spec(name)
        .is_some_and(|s| s.args == b"R" || name.starts_with("NETW") || name.starts_with("WORKD"))
}

/// How a formula is saved ([`Ranges::saved`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// With its text as an ordinary formula.
    Same,
    /// With this text as an ordinary formula: readers put the `@` back.
    Plain(String),
    /// As an array formula that spills: read as an ordinary one it would give another result.
    Spilling,
}

/// Puts the operator `@` into formulas and takes it out again, with what the names of the
/// workbook stand for.
#[derive(Clone, Debug, Default)]
pub struct Ranges {
    /// The names of several cells or values, in capitals.
    names: HashSet<String>,
}

impl Ranges {
    /// Of a workbook with these names and their formulas.
    pub fn new<'a>(names: impl IntoIterator<Item = (&'a str, &'a str)>) -> Ranges {
        let mut left: Vec<(String, Expr)> = names
            .into_iter()
            .filter_map(|(n, f)| Some((n.to_uppercase(), parse(f).ok()?)))
            .collect();
        let mut ranges = Ranges::default();
        // A name can stand for another one.
        loop {
            let before = left.len();
            let (many, one): (Vec<_>, Vec<_>) =
                left.into_iter().partition(|(_, e)| ranges.whole(e) != *e);
            ranges.names.extend(many.into_iter().map(|(n, _)| n));
            left = one;
            if left.len() == before {
                return ranges;
            }
        }
    }

    /// The ordinary formula `text` of a file with `@` where the file means one cell of a range;
    /// none for a formula that stays as it is.
    #[must_use]
    pub fn shown(&self, text: &str) -> Option<String> {
        if !self.matters(text) {
            return None;
        }
        let e = parse(text).ok()?;
        let new = self.whole(&e);
        (new != e).then(|| format(&new))
    }

    /// How the formula `text`, which spills when its result has several cells, is saved.
    #[must_use]
    pub fn saved(&self, text: &str) -> Saved {
        if !text.contains('@') && !self.matters(text) {
            return Saved::Same;
        }
        let Ok(e) = parse(text) else {
            return Saved::Same;
        };
        let plain = e.map(&mut |e| match e {
            Expr::Unary(UnaryOp::ImplicitIntersection, x) => *x,
            e => e,
        });
        if self.whole(&plain) != e {
            Saved::Spilling
        } else if plain == e {
            Saved::Same
        } else {
            Saved::Plain(format(&plain))
        }
    }

    /// Whether `text` can have a place for `@`: most formulas of a big sheet have none, and
    /// those are not parsed.
    fn matters(&self, text: &str) -> bool {
        if text.contains([':', '[', '{', ' ']) {
            return !totals(text);
        }
        text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?')))
            .filter(|w| w.starts_with(|c: char| !c.is_ascii_digit()))
            .any(|w| {
                MAKING.iter().any(|m| m.eq_ignore_ascii_case(w))
                    || !self.names.is_empty() && self.names.contains(&w.to_uppercase())
            })
    }

    /// A whole formula: one value.
    fn whole(&self, e: &Expr) -> Expr {
        let new = self.place(e, Class::Value);
        // What an array constant makes of a formula ends in the cell as its first value.
        if spreads(&new) {
            at(new)
        } else {
            new
        }
    }

    /// `e` where `wanted` is taken.
    fn place(&self, e: &Expr, wanted: Class) -> Expr {
        let one = |many: bool, e: Expr| {
            if many && wanted == Class::Value {
                at(e)
            } else {
                e
            }
        };
        match e {
            Expr::Ref(r) => one(!single(r), e.clone()),
            Expr::Name { name, .. } => one(self.names.contains(&name.to_uppercase()), e.clone()),
            Expr::Structured(s) => one(!one_column_here(s), e.clone()),
            Expr::Unary(UnaryOp::ImplicitIntersection | UnaryOp::SpillRange, _) => e.clone(),
            Expr::Unary(op, x) => Expr::Unary(*op, Box::new(self.place(x, operand(wanted)))),
            Expr::Binary(op, a, b) if on_references(*op) => {
                let side = |x: &Expr| Box::new(self.place(x, Class::Range));
                one(true, Expr::Binary(*op, side(a), side(b)))
            }
            Expr::Binary(op, a, b) => {
                let side = |x: &Expr| Box::new(self.place(x, operand(wanted)));
                Expr::Binary(*op, side(a), side(b))
            }
            Expr::Call { name, args } => self.call(name, args, wanted),
            _ => e.clone(),
        }
    }

    fn call(&self, name: &str, args: &[Expr], wanted: Class) -> Expr {
        let Some(spec) = spec(name) else {
            // `LET`, `LAMBDA` and the functions of users: their arguments can be anything.
            return Expr::Call {
                name: name.to_owned(),
                args: args.to_vec(),
            };
        };
        let choosing = CHOOSING.contains(&name);
        let new = Expr::Call {
            name: name.to_owned(),
            args: args
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let class = match spec.letter(i) {
                        b'V' if wanted == Class::Array => Class::Array,
                        b'V' | b'v' => Class::Value,
                        b'R' if choosing && wanted == Class::Value => Class::Value,
                        b'R' if choosing || wanted != Class::Array => Class::Range,
                        _ => Class::Array,
                    };
                    match self.place(a, class) {
                        // These places take one value also of a list written in the formula.
                        a @ Expr::Array(_) if !choosing && spec.letter(i) == b'v' => at(a),
                        a => a,
                    }
                })
                .collect(),
        };
        let many = match name {
            // The numbers of all rows or columns of a range, although they give a value.
            "ROW" | "COLUMN" => {
                let of_many = args
                    .first()
                    .is_some_and(|a| self.place(a, Class::Value) != *a);
                return if of_many && wanted != Class::Array {
                    at(new)
                } else {
                    new
                };
            }
            // One cell when the row and the column are written as numbers.
            "INDEX" => {
                let written = |a: &Expr| matches!(a, Expr::Number(n) if *n >= 1.0);
                args.len() < 2 || !args[1..].iter().all(written)
            }
            _ => spec.gives != Class::Value && !choosing,
        };
        if many && wanted == Class::Value {
            at(new)
        } else {
            new
        }
    }
}

/// What the operands of arithmetic have to be where its result is `wanted`.
fn operand(wanted: Class) -> Class {
    match wanted {
        Class::Array => Class::Array,
        _ => Class::Value,
    }
}

fn at(e: Expr) -> Expr {
    Expr::Unary(UnaryOp::ImplicitIntersection, Box::new(e))
}

fn on_references(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Range
            | BinaryOp::RangeTrimLeading
            | BinaryOp::RangeTrimTrailing
            | BinaryOp::RangeTrimBoth
            | BinaryOp::Union
            | BinaryOp::Intersect
    )
}

fn single(r: &Reference) -> bool {
    let (r1, c1, r2, c2) = r.bounds();
    (r1, c1) == (r2, c2)
}

/// `[@Column]`: the cell of one column in the row of the formula.
fn one_column_here(s: &StructRef) -> bool {
    let columns = |i: &&StructItem| !matches!(i, StructItem::ThisRow);
    s.items.contains(&StructItem::ThisRow)
        && matches!(
            s.items.iter().filter(columns).collect::<Vec<_>>()[..],
            [StructItem::Column(_)]
        )
}

/// Whether `e` gives several values because of an array constant in it.
fn spreads(e: &Expr) -> bool {
    match e {
        Expr::Array(rows) => rows.len() > 1 || rows.iter().any(|r| r.len() > 1),
        Expr::Unary(op, x) => {
            !matches!(op, UnaryOp::ImplicitIntersection | UnaryOp::SpillRange) && spreads(x)
        }
        Expr::Binary(_, a, b) => spreads(a) || spreads(b),
        Expr::Call { name, args } => spec(name).is_some_and(|s| {
            let on =
                |i: usize| matches!(s.letter(i), b'V' | b'v') || CHOOSING.contains(&name.as_str());
            // `OFFSET` with several places gives as many results.
            let places = |a: &Expr| matches!(a, Expr::Call { name, .. } if name == "OFFSET");
            args.iter()
                .enumerate()
                .any(|(i, a)| (on(i) || places(a)) && spreads(a))
        }),
        _ => false,
    }
}

/// `SUM(A1:A9)` and the like, the formulas with a range big sheets have most of.
fn totals(text: &str) -> bool {
    let Some((name, args)) = text.split_once('(') else {
        return false;
    };
    let known = ["SUM", "AVERAGE", "COUNT", "COUNTA", "MIN", "MAX", "PRODUCT"];
    known.contains(&name)
        && args.strip_suffix(')').is_some_and(|a| {
            a.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'$' | b':' | b',' | b'!' | b'.'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_is_known() {
        let free = ["LET", "LAMBDA", "ISOMITTED"];
        let unknown: Vec<_> = (crate::function_names().into_iter())
            .filter(|n| spec(n).is_none() && !free.contains(n) && !n.starts_with("CUBE"))
            .collect();
        assert_eq!(unknown, Vec::<&str>::new());
    }
}
