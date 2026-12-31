//! Numbers of list paragraphs in document order (ECMA-376 Part 1, §17.9).
use crate::{Level, NumRef, Numbering};

/// List counters (ECMA-376 Part 1, §17.9 — numbering continues per abstract definition).
#[derive(Default, Debug, Clone, PartialEq)]
pub struct ListCounters {
    /// abstract id → counters per level.
    counters: std::collections::HashMap<i32, [i32; 9]>,
    /// num id that last used an abstract id (for startOverride restarts).
    seen_nums: std::collections::HashSet<i32>,
}

impl ListCounters {
    /// Current values of an abstract definition's levels (0: not counted yet).
    pub fn values(&self, abstract_id: i32) -> [i32; 9] {
        self.counters.get(&abstract_id).copied().unwrap_or_default()
    }

    /// Advance the counter for `n`; returns the label text and the level.
    pub fn next<'a>(&mut self, numbering: &'a Numbering, n: NumRef) -> Option<(String, &'a Level)> {
        // One lookup of the instance and its abstract definition (§17.9.15 num,
        // §17.9.1 abstractNum): documents have hundreds of list instances.
        let num = numbering.nums.iter().find(|x| x.id == n.num_id)?;
        let abs_def = numbering
            .abstracts
            .iter()
            .find(|a| a.id == num.abstract_id)?;
        let level_of = |ilvl: u8| abs_def.levels.iter().find(|l| l.ilvl == ilvl);
        let level = level_of(n.ilvl)?;
        let abs = num.abstract_id;
        let first_use = self.seen_nums.insert(n.num_id);
        let has_override = !num.start_overrides.is_empty();
        let entry = self.counters.entry(abs).or_insert([0; 9]);
        let il = usize::from(n.ilvl.min(8));
        if first_use && has_override {
            // §17.9.9 lvlOverride / §17.9.26 startOverride: only the overridden levels (and
            // the levels below them) start again; the counters of the upper levels go on, so
            // restarting at level 2 keeps "3." above "3.1".
            for (l, _) in &num.start_overrides {
                for v in entry.iter_mut().skip(usize::from((*l).min(8))) {
                    *v = 0;
                }
            }
        }
        // Upper levels passed over count as used: "1.1.1" as the first number of a list is
        // followed by "1.2" (measured, layout round 18: 15 lists of numbers, letters and
        // bullets).
        for (k, v) in entry
            .iter_mut()
            .enumerate()
            .take(il)
            .filter(|(_, v)| **v == 0)
        {
            let set = num
                .start_overrides
                .iter()
                .find(|(l, _)| usize::from(*l) == k);
            *v = match set {
                Some((_, start)) => *start,
                None => level_of(k as u8).map_or(1, |l| l.start),
            };
        }
        if entry[il] == 0 {
            // §17.9.26 startOverride, else the level's §17.9.25 start.
            entry[il] = num
                .start_overrides
                .iter()
                .find(|(l, _)| *l == n.ilvl)
                .map_or(level.start, |(_, s)| *s);
        } else {
            entry[il] += 1;
        }
        // ECMA-376 Part 1, §17.9.10 lvlRestart: a deeper level k starts again when a level
        // above the one-based level `val` is used (default: the level just above, i.e. any
        // upper level); `0` never restarts.
        for (k, v) in entry.iter_mut().enumerate().skip(il + 1) {
            let restart_after = level_of(k as u8)
                .and_then(|l| l.restart)
                .map_or(k, usize::from);
            if il < restart_after {
                *v = 0;
            }
        }
        let counters = *entry;
        // §17.9.4 isLgl: every number of the level text shows as a decimal (legal style);
        // black-box: "Section %1.%2" with a decimalZero second level reads "Section 1.01".
        let legal = level.is_lgl;
        let mut label = level.text.clone();
        for (k, &count) in counters.iter().enumerate() {
            let pat = format!("%{}", k + 1);
            if label.contains(&pat) {
                let lv = level_of(k as u8);
                let value = if count == 0 {
                    lv.map_or(1, |l| l.start)
                } else {
                    count
                };
                let fmt = match lv {
                    Some(l)
                        if !legal
                            || matches!(
                                l.format,
                                crate::NumFormat::Bullet
                                    | crate::NumFormat::None
                                    | crate::NumFormat::DecimalZero
                            ) =>
                    {
                        l.format.clone()
                    }
                    _ => crate::NumFormat::Decimal,
                };
                label = label.replace(&pat, &crate::format_number(value, &fmt));
            }
        }
        Some((label, level))
    }
}
