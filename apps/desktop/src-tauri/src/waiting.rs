//! Recovery copies that were taken and wait to be written.

/// The copies of one window, at most two: a big file held more often would fill the memory.
///
/// The page asks for them in the order they were taken. The one whose turn is next stays
/// until it is asked for and only the one behind it gives way to a newer one. However fast
/// copies come, some are stored meanwhile, and the last one always is.
pub(crate) struct Waiting<T> {
    last: u32,
    copies: Vec<(u32, T)>,
}

impl<T> Default for Waiting<T> {
    fn default() -> Self {
        Self {
            last: 0,
            copies: Vec::new(),
        }
    }
}

impl<T> Waiting<T> {
    /// The number is for [`Waiting::claim`]; none is given twice.
    pub(crate) fn keep(&mut self, copy: T) -> u32 {
        self.last = self.last.wrapping_add(1);
        self.copies.truncate(1);
        self.copies.push((self.last, copy));
        self.last
    }

    /// The copy `id`, once. One taken before it is not wanted any more: a page that never came
    /// back for it must not take the place of the next.
    pub(crate) fn claim(&mut self, id: u32) -> Option<T> {
        let at = self.copies.iter().position(|(i, _)| *i == id)?;
        self.copies.drain(..=at).last().map(|(_, copy)| copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A page that takes a copy every tick for `ticks` and has them stored in order: `way` ticks
    /// until it asks for one, `slow` until that is written. What was stored when the page
    /// stopped taking copies, and in the end.
    fn stored(ticks: u32, way: u32, slow: u32) -> (Vec<u32>, Vec<u32>) {
        let mut waiting = Waiting::default();
        let mut asked = VecDeque::new();
        let (mut early, mut done) = (Vec::new(), Vec::new());
        let mut free = 0;
        let mut on_its_way = None;
        for tick in 1.. {
            if tick <= ticks {
                asked.push_back(waiting.keep(tick));
                early.clone_from(&done);
            }
            if tick < free {
                continue;
            }
            if let Some(copy) = on_its_way.take().and_then(|id| waiting.claim(id)) {
                done.push(copy);
                free = tick + slow;
                continue;
            }
            on_its_way = asked.pop_front();
            free = tick + way;
            if on_its_way.is_none() && tick > ticks {
                break;
            }
        }
        (early, done)
    }

    #[test]
    fn copies_faster_than_the_disk_are_stored_all_the_same() {
        for way in [1, 2, 3, 10] {
            for slow in [1, 7, 40] {
                let (early, all) = stored(500, way, slow);
                assert!(early.len() > 1, "{way} {slow}: {early:?}");
                assert_eq!(all.last(), Some(&500), "{way} {slow}: the last one");
                assert!(all.is_sorted(), "{way} {slow}: {all:?}");
            }
        }
    }

    #[test]
    fn at_most_two_wait() {
        let mut w = Waiting::default();
        let ids: Vec<u32> = (0..5).map(|n| w.keep(n)).collect();
        assert_eq!(w.copies.len(), 2);
        assert_eq!(w.claim(ids[2]), None);
        assert_eq!(w.claim(ids[0]), Some(0));
        assert_eq!(w.claim(ids[0]), None);
        assert_eq!(w.claim(ids[4]), Some(4));
        // A number is not given again: an old request never gets another file.
        assert!(!ids.contains(&w.keep(9)));
    }

    #[test]
    fn one_never_asked_for_does_not_stay() {
        let mut w = Waiting::default();
        let (lost, next) = (w.keep('a'), w.keep('b'));
        assert_eq!(w.claim(next), Some('b'));
        assert_eq!(w.claim(lost), None);
        assert!(w.copies.is_empty());
    }
}
