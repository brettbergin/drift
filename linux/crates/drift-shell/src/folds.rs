//! Which lines a view shows when some are folded away: a line's number as
//! the row it is on, counting only the lines in view, and a row back as
//! its line. The Linux twin of the Mac's `FoldMap.swift`.
//!
//! A view scrolls, draws and takes clicks by rows; the engine and
//! everything a person reads count lines. With nothing folded the two are
//! the same.

/// The folded stretches of a view: each its first and last hidden line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoldMap {
    hidden: Vec<(u64, u64)>,
    /// For each stretch, how many lines the ones before it hide; and,
    /// last, how many are hidden altogether.
    before: Vec<u64>,
}

impl Default for FoldMap {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl FoldMap {
    /// A map with `hidden` folded away. The stretches may come in any
    /// order and may touch or overlap.
    #[must_use]
    pub fn new(mut hidden: Vec<(u64, u64)>) -> Self {
        hidden.sort_unstable();
        let mut tidy: Vec<(u64, u64)> = Vec::with_capacity(hidden.len());
        for (first, last) in hidden {
            match tidy.last_mut() {
                Some(previous) if first <= previous.1.saturating_add(1) => {
                    previous.1 = previous.1.max(last);
                }
                _ => tidy.push((first, last.max(first))),
            }
        }
        let mut before = vec![0];
        for (first, last) in &tidy {
            let sum = before.last().copied().unwrap_or(0) + (last - first + 1);
            before.push(sum);
        }
        Self {
            hidden: tidy,
            before,
        }
    }

    /// The map an engine answer's `hidden` (a list of `[first, last]`)
    /// describes. Anything else in it is passed over.
    #[must_use]
    pub fn from_pairs(pairs: &[[u64; 2]]) -> Self {
        Self::new(pairs.iter().map(|pair| (pair[0], pair[1])).collect())
    }

    /// Whether nothing is folded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hidden.is_empty()
    }

    /// The stretches, tidied.
    #[must_use]
    pub fn hidden(&self) -> &[(u64, u64)] {
        &self.hidden
    }

    /// How many of a document's `lines` lines are in view.
    #[must_use]
    pub fn shown(&self, lines: u64) -> u64 {
        let gone: u64 = self
            .hidden
            .iter()
            .filter(|(first, _)| *first < lines)
            .map(|(first, last)| (*last).min(lines.saturating_sub(1)) - first + 1)
            .sum();
        lines - gone
    }

    /// How many stretches end before `line`.
    fn stretches_before(&self, line: u64) -> usize {
        self.hidden.partition_point(|(_, last)| *last < line)
    }

    /// Whether `line` is folded away.
    #[must_use]
    pub fn is_hidden(&self, line: u64) -> bool {
        let index = self.stretches_before(line);
        self.hidden
            .get(index)
            .is_some_and(|(first, last)| (*first..=*last).contains(&line))
    }

    /// The row `line` is on, from 0. A hidden line is on the row of the
    /// line it is folded under.
    #[must_use]
    pub fn row_of(&self, line: u64) -> u64 {
        let index = self.stretches_before(line);
        if let Some((first, last)) = self.hidden.get(index)
            && (*first..=*last).contains(&line)
        {
            return first.saturating_sub(1) - self.before[index];
        }
        line - self.before[index]
    }

    /// The line on `row`.
    #[must_use]
    pub fn line_at(&self, row: u64) -> u64 {
        let index = self
            .hidden
            .iter()
            .zip(&self.before)
            .take_while(|((first, _), before)| first - **before <= row)
            .count();
        row + self.before[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_folded_is_one_to_one() {
        let map = FoldMap::default();
        assert!(map.is_empty());
        assert_eq!(map.row_of(7), 7);
        assert_eq!(map.line_at(7), 7);
        assert_eq!(map.shown(10), 10);
    }

    #[test]
    fn a_fold_hides_its_lines() {
        // Lines 3 to 5 folded under line 2.
        let map = FoldMap::new(vec![(3, 5)]);
        assert_eq!(map.shown(10), 7);
        assert_eq!(map.row_of(2), 2);
        assert_eq!(map.row_of(4), 2);
        assert_eq!(map.row_of(6), 3);
        assert_eq!(map.line_at(2), 2);
        assert_eq!(map.line_at(3), 6);
        assert!(map.is_hidden(5));
        assert!(!map.is_hidden(6));
    }

    #[test]
    fn stretches_are_tidied() {
        let map = FoldMap::new(vec![(10, 12), (3, 5), (4, 6), (7, 8)]);
        assert_eq!(map.hidden(), &[(3, 8), (10, 12)]);
        assert_eq!(map.line_at(3), 9);
        assert_eq!(map.line_at(4), 13);
        assert_eq!(map.row_of(13), 4);
    }

    #[test]
    fn a_fold_to_the_end_counts_only_lines_that_are_there() {
        let map = FoldMap::new(vec![(5, 100)]);
        assert_eq!(map.shown(8), 5);
    }

    #[test]
    fn rows_and_lines_round_trip() {
        let map = FoldMap::from_pairs(&[[2, 3], [8, 9], [15, 20]]);
        for row in 0..15 {
            assert_eq!(map.row_of(map.line_at(row)), row, "row {row}");
        }
    }
}
