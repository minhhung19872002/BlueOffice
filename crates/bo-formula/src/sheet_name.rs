//! Sheet names in references: when they stand between apostrophes (ECMA-376 Part 1, §18.17.2.2).
//!
//! What the reference quotes was asked black-box with 97 names. Names it leaves plain although
//! they hold signs beside letters, digits, `_` and `.` (`a€`, `a’b`, `a²`) are quoted here: both
//! forms are read the same.

use crate::reference::{letters_to_col, MAX_ROWS};

/// Whether a sheet name must stand between apostrophes in a reference. A workbook in front of it
/// (`[1]Data`) is looked at by itself.
#[must_use]
pub fn needs_quotes(name: &str) -> bool {
    let name = match name.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((book, sheet)) if !book.is_empty() && !sheet.is_empty() => {
            if !book.chars().all(is_plain) {
                return true;
            }
            sheet
        }
        _ => name,
    };
    name.is_empty()
        || !name.chars().all(is_plain)
        || name.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        || name.eq_ignore_ascii_case("TRUE")
        || name.eq_ignore_ascii_case("FALSE")
        || is_a1(name)
        || is_r1c1(name)
}

/// `name` as it stands before the `!` of a reference.
#[must_use]
pub fn quote_sheet(name: &str) -> String {
    quote_sheets(name, None)
}

/// The sheets `first` to `last` of a 3-D reference as they stand before its `!`: one pair of
/// apostrophes around both when one of them needs it.
#[must_use]
pub fn quote_sheets(first: &str, last: Option<&str>) -> String {
    let both = match last {
        Some(last) => format!("{first}:{last}"),
        None => first.to_owned(),
    };
    if needs_quotes(first) || last.is_some_and(needs_quotes) {
        format!("'{}'", both.replace('\'', "''"))
    } else {
        both
    }
}

fn is_plain(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit() || c == '_' || c == '.'
}

/// A row number the sheet has, zeros in front allowed.
fn is_row(digits: &str) -> bool {
    digits.bytes().all(|b| b.is_ascii_digit())
        && digits
            .parse::<u32>()
            .is_ok_and(|n| (1..=MAX_ROWS).contains(&n))
}

/// `A1`, `QUY2025`, `xfd01`: a cell of the sheet.
fn is_a1(name: &str) -> bool {
    let letters = name.bytes().take_while(u8::is_ascii_alphabetic).count();
    letters_to_col(&name[..letters].to_ascii_uppercase()).is_some() && is_row(&name[letters..])
}

/// `R`, `C`, `RC`, and everything that begins as a cell with a number after `R` or `C`
/// (`R1C`, `RC1`, also `R1C1a`).
fn is_r1c1(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    if matches!(up.as_str(), "R" | "C" | "RC") {
        return true;
    }
    let Some(rest) = up.strip_prefix('R') else {
        return false;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let Some(col) = rest[digits..].strip_prefix('C') else {
        return false;
    };
    if digits > 0 {
        is_row(&rest[..digits])
    } else {
        col.starts_with(|c: char| c.is_ascii_digit())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers of the reference, name by name.
    #[test]
    fn names_are_quoted_as_the_reference_does() {
        for name in [
            "Data",
            "data_1",
            "a.b",
            "_a",
            "XFD1048577",
            "XFE1",
            "XFE14",
            "ABCD1",
            "A0",
            "AB",
            "ABC",
            "R0C0",
            "R1048577",
            "RCX",
            "True1",
            "Sheet1",
            "Sheet1.5",
            "A1.5",
            "A1_",
            "A1b",
            "Bang",
            "Bảng",
            "Bảng1",
            "Đơn",
            "đ1",
            "Á1",
            "Tổng",
            "Tháng12",
            "漢字",
            "aª",
        ] {
            assert_eq!(quote_sheet(name), name);
        }
        for name in [
            ".a",
            "a b",
            "a-b",
            "1a",
            "12",
            "1",
            "A1",
            "a1",
            "NEW14",
            "New14",
            "XFD1",
            "XFD1048576",
            "A01",
            "R",
            "C",
            "r",
            "c",
            "RC",
            "rc",
            "R1",
            "C1",
            "R1C1",
            "r1c1",
            "R1C",
            "RC1",
            "R1048576",
            "C16384",
            "C16385",
            "R2C99999",
            "R1C1a",
            "TRUE",
            "FALSE",
            "true",
            "1E5",
            "E5",
            "Bảng 1",
            "T1",
            "Quy1",
            "Quy2025",
            "€uro",
            "a+b",
            "a,b",
            "a!b",
            "a&b",
            "a#b",
            "a%",
            "a$",
            "a(b)",
            "a;b",
            "a~b",
            "a@b",
            "a^",
            "a{b",
            "a|b",
            "a=b",
            "a<b",
            "a\"b",
            "a`b",
            "a\u{a0}b",
            "\u{661}a",
            "a\u{661}",
        ] {
            assert_eq!(quote_sheet(name), format!("'{name}'"));
        }
        assert_eq!(quote_sheet("a'b"), "'a''b'");
        assert_eq!(quote_sheets("Data", Some("Last")), "Data:Last");
        assert_eq!(quote_sheets("Data", Some("La st")), "'Data:La st'");
        assert_eq!(quote_sheets("Data", Some("B7")), "'Data:B7'");
    }

    #[test]
    fn a_workbook_in_front_is_looked_at_by_itself() {
        assert_eq!(quote_sheet("[1]Sheet1"), "[1]Sheet1");
        assert_eq!(quote_sheet("[1]Quy1"), "'[1]Quy1'");
        assert_eq!(quote_sheet("[Book 1.xlsx]Data"), "'[Book 1.xlsx]Data'");
        assert_eq!(quote_sheet("[]x"), "'[]x'");
    }
}
