//! The structures of the Equation tab of BlueDoc (`docs/parity/BACKLOG.md` CORE-MATH-011): galleries
//! of empty structures — fractions, scripts, radicals, integrals, large operators, brackets, functions,
//! accents, limits, operators and matrices of Office Math (ECMA-376 Part 1, §22.1.2) — and of common
//! formulas made with them. The UI asks for one gallery with its pictures and inserts an item by id
//! (`<gallery>/<section>/<index>`); names are UI keys, `what` the characters they are about.

use bo_math::Node;

/// One entry of a gallery.
pub(crate) struct Item {
    /// Key of its name in the UI (`equation.structures.<name>`).
    pub name: &'static str,
    /// The operator, function or brackets the name mentions.
    pub what: String,
    /// The structure, its arguments empty.
    pub nodes: Vec<Node>,
}

/// A titled part of a gallery.
pub(crate) struct Section {
    /// Key of its title in the UI (`equation.sections.<id>`).
    pub id: &'static str,
    pub items: Vec<Item>,
}

/// The galleries, in the order of the ribbon.
#[cfg(test)]
pub(crate) const GALLERIES: [&str; 11] = [
    "fraction",
    "script",
    "radical",
    "integral",
    "largeOperator",
    "bracket",
    "function",
    "accent",
    "limitLog",
    "operator",
    "matrix",
];

/// From the UnicodeMath linear format (`⬚`: an empty argument).
fn linear(name: &'static str, what: &str, text: &str) -> Item {
    Item {
        name,
        what: what.to_owned(),
        nodes: bo_math::unicode_math::parse(text),
    }
}

/// A formula, named by its linear format.
fn formula(text: &str) -> Item {
    linear("formula", &text.replace(['〖', '〗', '▒'], " "), text)
}

/// From Office Math markup, for what the linear format does not say.
fn omml(name: &'static str, what: &str, xml: &str) -> Item {
    let zone = format!(
        r#"<m:oMath xmlns:m="{}">{xml}</m:oMath>"#,
        bo_math::omml::NS
    );
    Item {
        name,
        what: what.to_owned(),
        nodes: bo_math::from_omml(&zone).unwrap_or_default(),
    }
}

fn section(id: &'static str, items: Vec<Item>) -> Section {
    Section { id, items }
}

/// §22.1.2.70 nary: which limits it shows and where (§22.1.2.53 limLoc).
fn nary(name: &'static str, chr: char, beside: bool, sub: bool, sup: bool) -> Item {
    let hide = |on: bool, tag: &str| {
        if on {
            String::new()
        } else {
            format!(r#"<m:{tag} m:val="1"/>"#)
        }
    };
    omml(
        name,
        &chr.to_string(),
        &format!(
            r#"<m:nary><m:naryPr><m:chr m:val="{chr}"/><m:limLoc m:val="{}"/>{}{}</m:naryPr><m:sub/><m:sup/><m:e/></m:nary>"#,
            if beside { "subSup" } else { "undOvr" },
            hide(sub, "subHide"),
            hide(sup, "supHide"),
        ),
    )
}

/// An operator alone, with limits beside it and with limits under and over it.
fn integrals(chars: &str) -> Vec<Item> {
    chars
        .chars()
        .flat_map(|c| {
            [
                nary("operator", c, true, false, false),
                nary("limitsBeside", c, true, true, true),
                nary("limitsStacked", c, false, true, true),
            ]
        })
        .collect()
}

fn operators(chars: &str) -> Vec<Item> {
    chars
        .chars()
        .flat_map(|c| {
            [
                nary("operator", c, false, false, false),
                nary("limitsStacked", c, false, true, true),
                nary("limitsBeside", c, true, true, true),
                nary("limitBelow", c, false, true, false),
                nary("limitBelowBeside", c, true, true, false),
            ]
        })
        .collect()
}

/// §22.1.2.24 d; an empty character: none on that side.
fn brackets(name: &'static str, open: &str, close: &str, parts: usize) -> Item {
    let what = match parts {
        1 => format!("{open} {close}"),
        n => format!("{open}{}{close}", " | ".repeat(n - 1)),
    };
    omml(
        name,
        what.trim(),
        &format!(
            r#"<m:d><m:dPr><m:begChr m:val="{open}"/>{}<m:endChr m:val="{close}"/></m:dPr>{}</m:d>"#,
            if parts > 1 {
                r#"<m:sepChr m:val="|"/>"#
            } else {
                ""
            },
            "<m:e/>".repeat(parts)
        ),
    )
}

/// §22.1.2.34 eqArr of `rows` empty rows in the given brackets.
fn stack(name: &'static str, open: &str, rows: usize) -> Item {
    omml(
        name,
        &rows.to_string(),
        &format!(
            r#"<m:d><m:dPr><m:begChr m:val="{open}"/><m:endChr m:val=""/></m:dPr><m:e><m:eqArr>{}</m:eqArr></m:e></m:d>"#,
            "<m:e/>".repeat(rows)
        ),
    )
}

/// §22.1.2.1 acc.
fn accent(chr: char) -> Item {
    omml(
        "accent",
        &format!("a{chr}"),
        &format!(r#"<m:acc><m:accPr><m:chr m:val="{chr}"/></m:accPr><m:e/></m:acc>"#),
    )
}

/// §22.1.2.41 groupChr: a character over (`top`) or under the base.
fn group(chr: char, top: bool) -> String {
    let pos = if top {
        r#"<m:pos m:val="top"/><m:vertJc m:val="bot"/>"#
    } else {
        ""
    };
    format!(
        r#"<m:groupChr><m:groupChrPr><m:chr m:val="{chr}"/>{pos}</m:groupChrPr><m:e/></m:groupChr>"#
    )
}

/// An arrow with text over or under it (§22.1.2.14 box around a grouping character).
fn arrow(chr: char, above: bool) -> Item {
    // The text above the arrow: the arrow is under it, and the other way round.
    omml(
        if above { "textAbove" } else { "textBelow" },
        &chr.to_string(),
        &format!(
            r#"<m:box><m:boxPr><m:opEmu m:val="1"/></m:boxPr><m:e>{}</m:e></m:box>"#,
            group(chr, !above)
        ),
    )
}

/// §22.1.2.60 m: `rows` × `cols` empty cells, or the given cells.
fn grid(rows: usize, cols: usize) -> String {
    let row = format!("<m:mr>{}</m:mr>", "<m:e/>".repeat(cols));
    format!("<m:m>{}</m:m>", row.repeat(rows))
}

fn matrix(rows: usize, cols: usize) -> Item {
    omml("emptyMatrix", &format!("{rows}×{cols}"), &grid(rows, cols))
}

fn bracketed_matrix(open: &str, close: &str) -> Item {
    omml(
        "bracketMatrix",
        &format!("{open} {close}"),
        &format!(
            r#"<m:d><m:dPr><m:begChr m:val="{open}"/><m:endChr m:val="{close}"/></m:dPr><m:e>{}</m:e></m:d>"#,
            grid(2, 2)
        ),
    )
}

/// The sections of a gallery; `None` for an unknown one.
#[allow(clippy::too_many_lines)]
pub(crate) fn gallery(id: &str) -> Option<Vec<Section>> {
    let functions = |names: &[&str], power: &str| -> Vec<Item> {
        names
            .iter()
            .map(|n| linear("function", &format!("{n}{power}"), &format!("{n}{power} ⬚")))
            .collect()
    };
    let trig = ["sin", "cos", "tan", "csc", "sec", "cot"];
    let hyperbolic = ["sinh", "cosh", "tanh"];
    // Names the linear format does not know as functions.
    let more = |names: &[&str], inverse: bool| -> Vec<Item> {
        names
            .iter()
            .map(|n| {
                let run = format!(r#"<m:r><m:rPr><m:sty m:val="p"/></m:rPr><m:t>{n}</m:t></m:r>"#);
                let (what, name) = if inverse {
                    (
                        format!("{n}^(-1)"),
                        format!(
                            "<m:sSup><m:e>{run}</m:e><m:sup><m:r><m:t>−1</m:t></m:r></m:sup></m:sSup>"
                        ),
                    )
                } else {
                    ((*n).to_owned(), run)
                };
                omml(
                    "function",
                    &what,
                    &format!("<m:func><m:fName>{name}</m:fName><m:e/></m:func>"),
                )
            })
            .collect()
    };
    let fraction = |name: &'static str, ty: &str| {
        omml(
            name,
            "",
            &format!(r#"<m:f><m:fPr><m:type m:val="{ty}"/></m:fPr><m:num/><m:den/></m:f>"#),
        )
    };
    Some(match id {
        "fraction" => vec![
            section(
                "fractions",
                vec![
                    linear("stacked", "", "⬚/⬚"),
                    fraction("skewed", "skw"),
                    fraction("linearFraction", "lin"),
                    omml(
                        "smallFraction",
                        "",
                        r#"<m:box><m:e><m:argPr><m:argSz m:val="-1"/></m:argPr><m:f><m:num/><m:den/></m:f></m:e></m:box>"#,
                    ),
                    fraction("noBar", "noBar"),
                ],
            ),
            section(
                "commonFractions",
                ["dy/dx", "Δy/Δx", "(∂y)/(∂x)", "δy/δx", "π/2"]
                    .map(formula)
                    .into(),
            ),
        ],
        "script" => vec![
            section(
                "scripts",
                vec![
                    linear("superscript", "", "⬚^⬚"),
                    linear("subscript", "", "⬚_⬚"),
                    linear("subSuperscript", "", "⬚_⬚^⬚"),
                    omml(
                        "leftSubSuperscript",
                        "",
                        "<m:sPre><m:sub/><m:sup/><m:e/></m:sPre>",
                    ),
                ],
            ),
            section(
                "commonScripts",
                ["x_(y^2)", "e^(-iωt)", "x^2", "a_n^2"].map(formula).into(),
            ),
        ],
        "radical" => vec![
            section(
                "radicals",
                vec![
                    linear("squareRoot", "", "√⬚"),
                    linear("rootWithDegree", "", "√(⬚&⬚)"),
                    linear("rootOfDegree", "2", "√(2&⬚)"),
                    linear("rootOfDegree", "3", "√(3&⬚)"),
                ],
            ),
            section(
                "commonRadicals",
                ["(-b±√(b^2-4ac))/2a", "√(a^2+b^2)"].map(formula).into(),
            ),
        ],
        "integral" => vec![
            section("integrals", integrals("∫∬∭")),
            section("contourIntegrals", integrals("∮∯∰")),
            section("differentials", ["dx", "dy", "dθ"].map(formula).into()),
        ],
        "largeOperator" => vec![
            section("summations", operators("∑")),
            section("products", operators("∏∐")),
            section("unions", operators("⋃⋂")),
            section("otherOperators", operators("⋁⋀")),
            section(
                "commonOperators",
                [
                    "∑_k▒((n¦k))",
                    "∑_(i=0)^n▒x_i",
                    "∏_(k=1)^n▒A_k",
                    "⋃_(n=1)^m▒((X_n∩Y_n))",
                ]
                .map(formula)
                .into(),
            ),
        ],
        "bracket" => vec![
            section(
                "brackets",
                [
                    ("(", ")"),
                    ("[", "]"),
                    ("{", "}"),
                    ("⟨", "⟩"),
                    ("⌊", "⌋"),
                    ("⌈", "⌉"),
                    ("|", "|"),
                    ("‖", "‖"),
                    ("[", "["),
                    ("]", "]"),
                    ("]", "["),
                    ("⟦", "⟧"),
                ]
                .map(|(a, b)| brackets("brackets", a, b, 1))
                .into(),
            ),
            section(
                "separators",
                vec![
                    brackets("brackets", "(", ")", 2),
                    brackets("brackets", "{", "}", 2),
                    brackets("brackets", "⟨", "⟩", 2),
                    brackets("brackets", "⟨", "⟩", 3),
                ],
            ),
            section(
                "singleBrackets",
                [
                    ("(", ""),
                    ("", ")"),
                    ("[", ""),
                    ("", "]"),
                    ("{", ""),
                    ("", "}"),
                    ("⟨", ""),
                    ("", "⟩"),
                    ("⌊", ""),
                    ("", "⌋"),
                    ("⌈", ""),
                    ("", "⌉"),
                    ("|", ""),
                    ("", "|"),
                    ("‖", ""),
                    ("", "‖"),
                    ("⟦", ""),
                    ("", "⟧"),
                ]
                .map(|(a, b)| brackets("singleBracket", a, b, 1))
                .into(),
            ),
            section(
                "cases",
                vec![
                    stack("cases", "{", 2),
                    stack("cases", "{", 3),
                    linear("noBar", "", "⬚¦⬚"),
                    linear("binomial", "", "(⬚¦⬚)"),
                ],
            ),
            section(
                "commonBrackets",
                vec![
                    omml(
                        "formula",
                        "f(x)={−x, x<0; x, x≥0}",
                        concat!(
                            r"<m:r><m:t>f</m:t></m:r><m:d><m:e><m:r><m:t>x</m:t></m:r></m:e></m:d>",
                            r"<m:r><m:t>=</m:t></m:r>",
                            r#"<m:d><m:dPr><m:begChr m:val="{"/><m:endChr m:val=""/></m:dPr><m:e><m:eqArr>"#,
                            r"<m:e><m:r><m:t>−x,  x&lt;0</m:t></m:r></m:e><m:e><m:r><m:t>x,  x≥0</m:t></m:r></m:e>",
                            r"</m:eqArr></m:e></m:d>"
                        ),
                    ),
                    formula("(n¦k)"),
                    formula("⟨n¦k⟩"),
                ],
            ),
        ],
        "function" => vec![
            section("trigonometric", functions(&trig, "")),
            section("inverse", functions(&trig, "^(-1)")),
            section("hyperbolic", {
                let mut v = functions(&hyperbolic, "");
                v.extend(more(&["csch", "sech"], false));
                v.extend(functions(&["coth"], ""));
                v
            }),
            section("inverseHyperbolic", {
                let mut v = functions(&hyperbolic, "^(-1)");
                v.extend(more(&["csch", "sech"], true));
                v.extend(functions(&["coth"], "^(-1)"));
                v
            }),
            section(
                "commonFunctions",
                ["sin θ", "cos 〖2x〗", "tan θ=(sin θ)/(cos θ)"]
                    .map(formula)
                    .into(),
            ),
        ],
        "accent" => vec![
            section("accents", {
                // Dot, double dot, triple dot, hat, check, acute, grave, breve, tilde, bar, double bar,
                // arrows and harpoons.
                let mut v: Vec<Item> = "\u{307}\u{308}\u{20DB}\u{302}\u{30C}\u{301}\u{300}\u{306}\u{303}\u{305}\u{33F}\u{20D6}\u{20D7}\u{20E1}\u{20D0}\u{20D1}"
                    .chars()
                    .map(accent)
                    .collect();
                v.push(omml("braceAbove", "", &group('⏞', true)));
                v.push(omml("braceBelow", "", &group('⏟', false)));
                for (name, tag, chr, top) in [
                    ("braceTextAbove", "limUpp", '⏞', true),
                    ("braceTextBelow", "limLow", '⏟', false),
                ] {
                    v.push(omml(
                        name,
                        "",
                        &format!("<m:{tag}><m:e>{}</m:e><m:lim/></m:{tag}>", group(chr, top)),
                    ));
                }
                v
            }),
            section(
                "boxed",
                vec![
                    omml("borderBox", "", "<m:borderBox><m:e/></m:borderBox>"),
                    omml(
                        "formula",
                        "a^2=b^2+c^2",
                        &format!(
                            "<m:borderBox><m:e>{}</m:e></m:borderBox>",
                            bo_math::to_omml(&bo_math::unicode_math::parse("a^2=b^2+c^2"))
                                .trim_start_matches("<m:oMath>")
                                .trim_end_matches("</m:oMath>")
                        ),
                    ),
                ],
            ),
            section(
                "bars",
                vec![
                    linear("overbar", "", "⬚\u{305}"),
                    linear("underbar", "", "⬚\u{332}"),
                ],
            ),
            section(
                "commonAccents",
                ["A\u{305}", "(ABC)\u{305}", "(x⊕y)\u{305}"]
                    .map(formula)
                    .into(),
            ),
        ],
        "limitLog" => vec![
            section(
                "functions",
                vec![
                    linear("logBase", "", "log_⬚ ⬚"),
                    linear("function", "log", "log ⬚"),
                    linear("limit", "lim", "lim_⬚ ⬚"),
                    linear("limit", "min", "min_⬚ ⬚"),
                    linear("limit", "max", "max_⬚ ⬚"),
                    linear("function", "ln", "ln ⬚"),
                ],
            ),
            section(
                "commonLimits",
                ["lim_(n→∞) (1+1/n)^n", "max_(0≤x≤1) xe^(-x^2)"]
                    .map(formula)
                    .into(),
            ),
        ],
        "operator" => vec![
            section("basicOperators", {
                let mut v: Vec<Item> = ["≔", "==", "+=", "−="].map(formula).into();
                // Equal by definition, equal to by measure: text over the sign.
                for (over, what) in [("def", "=_def"), ("m", "=_m"), ("Δ", "=_Δ")] {
                    v.push(omml(
                            "formula",
                            what,
                            &format!(
                                r#"<m:limUpp><m:e><m:r><m:t>=</m:t></m:r></m:e><m:lim><m:r><m:rPr><m:sty m:val="p"/></m:rPr><m:t>{over}</m:t></m:r></m:lim></m:limUpp>"#
                            ),
                        ));
                }
                v
            }),
            section(
                "arrowOperators",
                "←→⇐⇒↔⇔"
                    .chars()
                    .flat_map(|c| [arrow(c, true), arrow(c, false)])
                    .collect(),
            ),
        ],
        "matrix" => vec![
            section(
                "emptyMatrices",
                [
                    (1, 2),
                    (2, 1),
                    (1, 3),
                    (3, 1),
                    (2, 2),
                    (2, 3),
                    (3, 2),
                    (3, 3),
                ]
                .map(|(r, c)| matrix(r, c))
                .into(),
            ),
            section("dots", ["⋯", "…", "⋮", "⋱"].map(formula).into()),
            section(
                "identityMatrices",
                vec![
                    linear("identity", "2×2", "■(1&0@0&1)"),
                    linear("identityBlank", "2×2", "■(1&@&1)"),
                    linear("identity", "3×3", "■(1&0&0@0&1&0@0&0&1)"),
                    linear("identityBlank", "3×3", "■(1&&@&1&@&&1)"),
                ],
            ),
            section(
                "bracketMatrices",
                [("(", ")"), ("[", "]"), ("|", "|"), ("‖", "‖")]
                    .map(|(a, b)| bracketed_matrix(a, b))
                    .into(),
            ),
            section(
                "sparseMatrices",
                vec![
                    linear("sparse", "( )", "(■(⬚&⋯&⬚@⋮&⋱&⋮@⬚&⋯&⬚))"),
                    linear("sparse", "[ ]", "[■(⬚&⋯&⬚@⋮&⋱&⋮@⬚&⋯&⬚)]"),
                ],
            ),
        ],
        _ => return None,
    })
}

/// The structure with an id (`<gallery>/<section>/<index>`).
pub(crate) fn find(id: &str) -> Option<Vec<Node>> {
    let mut parts = id.split('/');
    let (g, s, i) = (
        parts.next()?,
        parts.next()?,
        parts.next()?.parse::<usize>().ok()?,
    );
    let section = gallery(g)?.into_iter().find(|x| x.id == s)?;
    section.items.into_iter().nth(i).map(|x| x.nodes)
}

#[cfg(test)]
#[path = "equation_structures_tests.rs"]
mod tests;
