//! Soft wrap's rows, counted from the engine's estimate (`row_estimate`):
//! how many rows each block of lines takes, summed, so a scroll position
//! finds its block without laying out every line above it. Within a block
//! the shell lays out and counts each line itself.

/// The estimate, summed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocks {
    /// Lines each block covers.
    pub block: u32,
    /// Rows before each block; one more entry than blocks, the last the total.
    before: Vec<u64>,
}

impl Blocks {
    /// The blocks of an estimate: `block` lines each, taking `rows` rows.
    #[must_use]
    pub fn new(block: u32, rows: &[u32]) -> Self {
        let mut before = Vec::with_capacity(rows.len() + 1);
        let mut sum = 0u64;
        before.push(0);
        for count in rows {
            sum += u64::from(*count);
            before.push(sum);
        }
        Self {
            block: block.max(1),
            before,
        }
    }

    /// Rows in the whole document.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.before.last().copied().unwrap_or(0)
    }

    /// How many blocks there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.before.len() - 1
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first row of block `index`.
    #[must_use]
    pub fn first_row(&self, index: usize) -> u64 {
        self.before[index.min(self.len())]
    }

    /// The first line of block `index`.
    #[must_use]
    pub fn first_line(&self, index: usize) -> u64 {
        index as u64 * u64::from(self.block)
    }

    /// The block a line is in.
    #[must_use]
    pub fn of_line(&self, line: u64) -> usize {
        usize::try_from(line / u64::from(self.block))
            .unwrap_or(usize::MAX)
            .min(self.len().saturating_sub(1))
    }

    /// The block `row` falls in: the last whose first row is at or
    /// before it. A row past the end is in the last block.
    #[must_use]
    pub fn at_row(&self, row: u64) -> usize {
        let after = self.before[1..].partition_point(|&end| end <= row);
        after.min(self.len().saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_sum_by_block() {
        let blocks = Blocks::new(32, &[40, 32, 50]);
        assert_eq!(blocks.total(), 122);
        assert_eq!(blocks.first_row(1), 40);
        assert_eq!(blocks.first_row(2), 72);
        assert_eq!(blocks.first_line(2), 64);
    }

    #[test]
    fn a_row_finds_its_block() {
        let blocks = Blocks::new(32, &[40, 32, 50]);
        assert_eq!(blocks.at_row(0), 0);
        assert_eq!(blocks.at_row(39), 0);
        assert_eq!(blocks.at_row(40), 1);
        assert_eq!(blocks.at_row(71), 1);
        assert_eq!(blocks.at_row(72), 2);
        assert_eq!(blocks.at_row(1000), 2);
    }

    #[test]
    fn a_block_with_no_rows_is_stepped_over() {
        // A block folded away entirely takes no rows.
        let blocks = Blocks::new(10, &[5, 0, 5]);
        assert_eq!(blocks.at_row(5), 2);
    }

    #[test]
    fn a_line_finds_its_block() {
        let blocks = Blocks::new(32, &[40, 32, 50]);
        assert_eq!(blocks.of_line(31), 0);
        assert_eq!(blocks.of_line(32), 1);
        assert_eq!(blocks.of_line(5000), 2);
    }
}
