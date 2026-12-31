//! Hashed index of a lookup vector for exact-match lookups.
//!
//! `VLOOKUP`/`HLOOKUP`/`MATCH`/`XLOOKUP`/`XMATCH` with an exact match compare
//! the lookup value against every key with spreadsheet equality (ECMA-376
//! Part 1, §18.17.7: same type, numbers equal at 15 significant digits, text
//! case-insensitive). That relation is an equivalence, so the keys can be
//! normalized and hashed once per recalculation pass: thousands of lookups into
//! the same table then cost one hash probe each instead of a linear scan.

use crate::fxhash::FxHashMap;
use crate::value::{round_sig15, Value};

/// Normalized form of a scalar under exact-match equality.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Num(u64),
    Text(String),
    Bool(bool),
    Empty,
}

fn key(v: &Value) -> Option<Key> {
    match v {
        Value::Number(n) => {
            if n.is_nan() {
                return None;
            }
            // Integers below 1e15 are exact at 15 significant digits.
            let r = if n.fract() == 0.0 && n.abs() < 1e15 {
                *n
            } else {
                round_sig15(*n)
            };
            // -0 and +0 are equal.
            let r = if r == 0.0 { 0.0 } else { r };
            Some(Key::Num(r.to_bits()))
        }
        Value::Text(t) => Some(Key::Text(t.to_lowercase())),
        Value::Bool(b) => Some(Key::Bool(*b)),
        Value::Empty => Some(Key::Empty),
        _ => None,
    }
}

/// Positions of every distinct key of a lookup vector.
#[derive(Debug, Default)]
pub struct ExactIndex {
    /// Key → (first position, last position).
    map: FxHashMap<Key, (usize, usize)>,
    /// The next position with the same key, `u32::MAX` after the last.
    next: Vec<u32>,
}

impl ExactIndex {
    /// Index the values of a vector in order.
    pub fn build<'a>(values: impl IntoIterator<Item = &'a Value>) -> ExactIndex {
        let mut map: FxHashMap<Key, (usize, usize)> = FxHashMap::default();
        let mut next: Vec<u32> = Vec::new();
        // Most cells of a whole column are blank: their places need no look-up.
        let mut empty: Option<(usize, usize)> = None;
        for (i, v) in values.into_iter().enumerate() {
            next.push(u32::MAX);
            if matches!(v, Value::Empty) {
                if let Some((_, last)) = empty {
                    next[last] = u32::try_from(i).unwrap_or(u32::MAX);
                }
                empty = Some((empty.map_or(i, |e| e.0), i));
            } else if let Some(k) = key(v) {
                map.entry(k)
                    .and_modify(|e| {
                        next[e.1] = u32::try_from(i).unwrap_or(u32::MAX);
                        e.1 = i;
                    })
                    .or_insert((i, i));
            }
        }
        if let Some(at) = empty {
            map.insert(Key::Empty, at);
        }
        ExactIndex { map, next }
    }

    /// Positions of every key equal to `needle`, in order.
    pub fn find_all(&self, needle: &Value) -> Vec<u32> {
        let first = self.find(needle, false).and_then(|i| u32::try_from(i).ok());
        std::iter::successors(first, |i| {
            Some(self.next[*i as usize]).filter(|n| *n != u32::MAX)
        })
        .collect()
    }

    /// Position of the first (or last, when `reverse`) key equal to `needle`.
    ///
    /// Wildcard patterns are not handled here; callers fall back to a scan.
    pub fn find(&self, needle: &Value, reverse: bool) -> Option<usize> {
        let k = key(needle)?;
        self.map
            .get(&k)
            .map(|&(first, last)| if reverse { last } else { first })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_keys() {
        let vals = [
            Value::Number(1.0),
            Value::Text("Abc".into()),
            Value::Number(0.1 + 0.2),
            Value::Bool(true),
            Value::Empty,
            Value::Text("abc".into()),
            Value::Number(-0.0),
        ];
        let ix = ExactIndex::build(vals.iter());
        assert_eq!(ix.find(&Value::Number(0.3), false), Some(2));
        assert_eq!(ix.find(&Value::Text("ABC".into()), false), Some(1));
        assert_eq!(ix.find(&Value::Text("ABC".into()), true), Some(5));
        assert_eq!(ix.find(&Value::Bool(true), false), Some(3));
        assert_eq!(ix.find(&Value::Bool(false), false), None);
        assert_eq!(ix.find(&Value::Empty, false), Some(4));
        assert_eq!(ix.find(&Value::Number(0.0), false), Some(6));
        assert_eq!(ix.find(&Value::Text("1".into()), false), None);
        assert_eq!(ix.find_all(&Value::Text("aBc".into())), [1, 5]);
        assert_eq!(ix.find_all(&Value::Number(1.0)), [0]);
        assert_eq!(ix.find_all(&Value::Number(7.0)), [] as [u32; 0]);
    }
}
