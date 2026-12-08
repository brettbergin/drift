//! Matching what was typed against names, the way a palette does: the
//! letters typed must appear in order, not necessarily together. The
//! same scoring as the Mac's `Fuzzy` (Sources/DriftCore/Fuzzy.swift).
//!
//! Among the ways a query fits a name, the best one is used: letters at
//! the start of the name, at the start of a word, and next to each other
//! count for more, and gaps count against. So "sa" finds "Save" before
//! "Select All", and "cp" finds "Command Palette" before "Copy".
//!
//! This is for short lists of short names (commands). The file finder
//! over a whole folder is the engine's (`workspace.find`).

/// How well a query matched a candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Higher is better. Only comparable between matches of one query.
    pub score: i64,
    /// Which characters of the candidate were matched, in order, counted
    /// in `char`s.
    pub positions: Vec<usize>,
}

const WORD_START: i64 = 8;
const CONSECUTIVE: i64 = 12;
const LEADING: i64 = 6;
const LARGEST_GAP_PENALTY: i64 = 5;

fn fold(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

/// The best way `query` matches `candidate`, or `None` if it does not.
/// An empty query matches anything, with a score of 0.
#[must_use]
pub fn matches(query: &str, candidate: &str) -> Option<Match> {
    let wanted: Vec<char> = query.chars().map(fold).collect();
    if wanted.is_empty() {
        return Some(Match {
            score: 0,
            positions: Vec::new(),
        });
    }
    let characters: Vec<char> = candidate.chars().collect();
    let folded: Vec<char> = characters.iter().copied().map(fold).collect();
    if wanted.len() > characters.len() {
        return None;
    }

    // What matching the character at `index` is worth on its own.
    let worth = |index: usize| -> i64 {
        if index == 0 {
            return 1 + WORD_START + LEADING;
        }
        let before = characters[index - 1];
        let starts_word = !before.is_alphanumeric()
            || (before.is_lowercase() && characters[index].is_uppercase());
        if starts_word { 1 + WORD_START } else { 1 }
    };

    // best[i][j]: the best total with query letter i on candidate
    // character j; from[i][j]: where letter i - 1 was in that case.
    let none = i64::MIN;
    let count = characters.len();
    let mut best = vec![vec![none; count]; wanted.len()];
    let mut from = vec![vec![usize::MAX; count]; wanted.len()];
    for index in 0..count {
        if folded[index] == wanted[0] {
            best[0][index] = worth(index);
        }
    }
    for letter in 1..wanted.len() {
        for index in letter..count {
            if folded[index] != wanted[letter] {
                continue;
            }
            for previous in (letter - 1)..index {
                let before = best[letter - 1][previous];
                if before == none {
                    continue;
                }
                let gap = (index - previous - 1) as i64;
                let step = if gap == 0 {
                    CONSECUTIVE
                } else {
                    -gap.min(LARGEST_GAP_PENALTY)
                };
                let total = before + worth(index) + step;
                if total > best[letter][index] {
                    best[letter][index] = total;
                    from[letter][index] = previous;
                }
            }
        }
    }

    let last = wanted.len() - 1;
    // The earliest of equally good endings.
    let mut end: Option<usize> = None;
    for index in 0..count {
        if best[last][index] != none && end.is_none_or(|kept| best[last][index] > best[last][kept])
        {
            end = Some(index);
        }
    }
    let end = end?;
    let mut positions = vec![end];
    let mut letter = last;
    while letter > 0 {
        let previous = from[letter][positions[0]];
        if previous == usize::MAX {
            break;
        }
        positions.insert(0, previous);
        letter -= 1;
    }
    // A shorter name wins a tie.
    Some(Match {
        score: best[last][end] * 100 - count as i64,
        positions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(query: &str, candidate: &str) -> i64 {
        matches(query, candidate).expect("a match").score
    }

    #[test]
    fn letters_must_come_in_order() {
        assert!(matches("sv", "Save").is_some());
        assert!(matches("vs", "Save").is_none());
        assert!(matches("saves", "Save").is_none());
    }

    #[test]
    fn an_empty_query_matches_everything() {
        assert_eq!(matches("", "Save").map(|found| found.score), Some(0));
    }

    #[test]
    fn the_start_of_a_name_and_of_words_count_for_more() {
        assert!(score("sa", "Save") > score("sa", "Select All"));
        assert!(score("cp", "Command Palette") > score("cp", "Copy"));
    }

    #[test]
    fn case_does_not_matter() {
        assert_eq!(
            matches("SAVE", "save as").map(|found| found.positions),
            Some(vec![0, 1, 2, 3])
        );
    }

    #[test]
    fn positions_are_characters_not_bytes() {
        assert_eq!(
            matches("e", "\u{e9}e").map(|found| found.positions),
            Some(vec![1])
        );
    }

    #[test]
    fn a_shorter_name_wins_a_tie() {
        assert!(score("save", "Save") > score("save", "Save As..."));
    }
}
