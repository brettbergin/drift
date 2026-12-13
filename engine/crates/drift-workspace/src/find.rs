//! Finding a path by typing some of it.
//!
//! The letters typed must appear in the path in order. Of the ways they
//! can, the best is scored, and it is what a person most likely means
//! that scores well: a letter in the file's own name more than one in
//! its folders, the start of the name most of all, the start of a word
//! (after `/`, `_`, `-`, `.`, or where lower case turns to upper), and
//! letters next to each other. Letters apart cost a little, a longer
//! path loses a tie, and of equals the one earlier in the list wins.
//!
//! This runs over every file of a project on every key, so it works on
//! bytes and looks at each path twice at most: once to see whether the
//! letters are there at all, and once to score it. Non-ASCII paths
//! use one scoring symbol per lowercase scalar, with UTF-16 origins.

use std::thread;

/// A path that what was typed fits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The path, as it was given.
    pub path: String,
    /// Which of its letters were matched, in order, counted in UTF-16
    /// units from its start.
    pub positions: Vec<usize>,
    /// Higher is better. Only comparable between matches of one query.
    pub score: i64,
    /// Which of the paths that were looked through this is, from 0:
    /// for a list in which two can be alike, such as names.
    pub index: usize,
}

/// What a query found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranked {
    /// The best matches, best first; no more than were asked for.
    pub matches: Vec<Found>,
    /// How many paths the query fits, listed here or not.
    pub total: usize,
    /// Whether the list that was looked through is still being
    /// gathered, so that more may fit shortly.
    pub indexing: bool,
}

/// What any matched letter is worth.
const LETTER: i32 = 1;
/// More for a letter in the file's own name.
const IN_NAME: i32 = 6;
/// More for the first letter of a word.
const WORD_START: i32 = 8;
/// More again for the first letter of the name.
const NAME_START: i32 = 6;
/// More for a letter right after the one matched before it.
const TOGETHER: i32 = 12;
/// The most that letters apart cost, however far apart.
const MOST_APART: i32 = 5;
/// Not a score: there is no match here.
const NONE: i32 = i32::MIN / 2;

/// Fewer paths than this are not worth a thread of their own.
const PATHS_TO_A_THREAD: usize = 8192;

/// The letters of a query: no spaces, small letters, as bytes.
fn letters(query: &str) -> Vec<u8> {
    query
        .chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .into_bytes()
}

/// The most letters of a query that count. Nobody types more to find a
/// file, and it lets a set of letters be one machine word.
const MOST_LETTERS: usize = 64;

/// What a match at byte `index` of `path` is worth by itself. `name` is
/// where the file's own name starts.
fn worth(path: &[u8], name: usize, index: usize) -> i32 {
    let mut worth = LETTER;
    if index >= name {
        worth += IN_NAME;
    }
    if index == name {
        worth += WORD_START + NAME_START;
    } else if index == 0 {
        worth += WORD_START;
    } else {
        let last = path[index - 1];
        if matches!(last, b'/' | b'_' | b'-' | b'.' | b' ')
            || (last.is_ascii_lowercase() && path[index].is_ascii_uppercase())
        {
            worth += WORD_START;
        }
    }
    worth
}

/// Where the file's own name starts in `path`.
fn name_start(path: &[u8]) -> usize {
    path.iter()
        .rposition(|byte| *byte == b'/')
        .map_or(0, |slash| slash + 1)
}

/// A query made ready to be scored against many paths.
struct Wanted {
    letters: Vec<u8>,
    /// For each byte a path can hold, which of the letters it is, as
    /// bits: bit 3 set for a byte that is the fourth letter.
    which: [u64; 256],
}

/// For one letter of the query, as a path is read from its start: what
/// the letter's matches so far can offer the letter after it.
#[derive(Clone, Copy)]
struct Placed {
    /// The best score with this letter at any byte but the latest.
    far: i32,
    /// The best of score plus place, over the same.
    reach: i32,
    /// The latest byte this letter matched at, and the score there.
    latest: usize,
    latest_score: i32,
}

impl Wanted {
    fn new(letters: Vec<u8>) -> Self {
        let mut letters = letters;
        letters.truncate(MOST_LETTERS);
        let mut which = [0_u64; 256];
        for byte in 0..=255_u8 {
            for (index, letter) in letters.iter().enumerate() {
                if byte.to_ascii_lowercase() == *letter {
                    which[byte as usize] |= 1 << index;
                }
            }
        }
        Self { letters, which }
    }

    /// The best score of the query in `path`, or [`NONE`] if it does
    /// not fit. One pass over the path, and work only where a byte is
    /// one of the letters: this is what runs over every file. `placed`
    /// is room to work in.
    ///
    /// It gives what [`Scorer::score`] gives, which also says where the
    /// letters are and is used for the few paths that are shown.
    fn score(&self, path: &[u8], placed: &mut Vec<Placed>) -> i32 {
        let count = self.letters.len();
        if path.len() < count {
            return NONE;
        }
        placed.clear();
        placed.resize(
            count,
            Placed {
                far: NONE,
                reach: NONE,
                latest: usize::MAX,
                latest_score: NONE,
            },
        );
        let name = name_start(path);
        for (index, byte) in path.iter().enumerate() {
            let mut letters = self.which[*byte as usize];
            // The later letters first, so that a letter is placed from
            // where the one before it stood before this byte.
            while letters != 0 {
                let letter = 63 - letters.leading_zeros() as usize;
                letters &= !(1 << letter);
                let score = if letter == 0 {
                    worth(path, name, index)
                } else {
                    let before = &mut placed[letter - 1];
                    if before.latest == usize::MAX {
                        continue;
                    }
                    let mut best = NONE;
                    if before.latest + 1 == index {
                        best = before.latest_score + TOGETHER;
                    } else {
                        // Far enough back to be a gap from here on.
                        before.far = before.far.max(before.latest_score);
                        before.reach = before.reach.max(before.latest_score + before.latest as i32);
                    }
                    if before.far > NONE {
                        best = best
                            .max(before.reach - (index as i32 - 1))
                            .max(before.far - MOST_APART);
                    }
                    if best == NONE {
                        continue;
                    }
                    best + worth(path, name, index)
                };
                let here = &mut placed[letter];
                if here.latest != usize::MAX {
                    here.far = here.far.max(here.latest_score);
                    here.reach = here.reach.max(here.latest_score + here.latest as i32);
                }
                here.latest = index;
                here.latest_score = score;
            }
        }
        let last = &placed[count - 1];
        last.far.max(last.latest_score)
    }
}

/// Scoring, with its tables kept from one path to the next.
#[derive(Default)]
struct Scorer {
    /// What a match at each byte of the path is worth by itself.
    worth: Vec<i32>,
    /// For the letter before: the best score with it at each byte.
    before: Vec<i32>,
    /// The same for the letter being placed.
    now: Vec<i32>,
    /// With positions asked for: for each letter and byte, the byte the
    /// letter before was at.
    from: Vec<u32>,
}

impl Scorer {
    /// Fills `worth` for `path`.
    fn weigh(&mut self, path: &[u8]) {
        let name = name_start(path);
        self.worth.clear();
        self.worth
            .extend((0..path.len()).map(|index| worth(path, name, index)));
    }

    /// The best score of `wanted` in `path`, which it fits, and, if
    /// `places` is given, where each letter then is.
    fn score(&mut self, wanted: &[u8], path: &[u8], mut places: Option<&mut Vec<usize>>) -> i32 {
        self.weigh(path);
        let length = path.len();
        let tracked = places.is_some();
        if tracked {
            self.from.clear();
            self.from.resize(wanted.len() * length, u32::MAX);
        }
        self.before.clear();
        self.before
            .extend(path.iter().enumerate().map(|(index, byte)| {
                if byte.to_ascii_lowercase() == wanted[0] {
                    self.worth[index]
                } else {
                    NONE
                }
            }));
        for (letter, wanted_byte) in wanted.iter().enumerate().skip(1) {
            self.now.clear();
            self.now.resize(length, NONE);
            // The best the letter before can do from two or more bytes
            // back: `near` loses one for each byte it is left behind,
            // `far` is the best anywhere, less the most a gap costs.
            let (mut near, mut near_at) = (NONE, 0_u32);
            let (mut far, mut far_at) = (NONE, 0_u32);
            for index in letter..length {
                if index >= 2 {
                    let behind = self.before[index - 2];
                    if near > NONE {
                        near -= 1;
                    }
                    if behind > NONE && behind - 1 > near {
                        (near, near_at) = (behind - 1, (index - 2) as u32);
                    }
                    if behind > far {
                        (far, far_at) = (behind, (index - 2) as u32);
                    }
                }
                if path[index].to_ascii_lowercase() != *wanted_byte {
                    continue;
                }
                let mut best = NONE;
                let mut best_at = u32::MAX;
                let beside = self.before[index - 1];
                if beside > NONE {
                    (best, best_at) = (beside + TOGETHER, (index - 1) as u32);
                }
                if near > best {
                    (best, best_at) = (near, near_at);
                }
                if far > NONE && far - MOST_APART > best {
                    (best, best_at) = (far - MOST_APART, far_at);
                }
                if best > NONE {
                    self.now[index] = best + self.worth[index];
                    if tracked {
                        self.from[letter * length + index] = best_at;
                    }
                }
            }
            std::mem::swap(&mut self.before, &mut self.now);
        }
        // The earliest of equally good endings.
        let (mut best, mut end) = (NONE, 0);
        for (index, score) in self.before.iter().enumerate() {
            if *score > best {
                (best, end) = (*score, index);
            }
        }
        if let Some(places) = places.as_mut() {
            places.clear();
            let mut at = end;
            for letter in (0..wanted.len()).rev() {
                places.push(at);
                if letter > 0 {
                    at = self.from[letter * length + at] as usize;
                }
            }
            places.reverse();
        }
        best
    }
}

/// Leave ASCII unchanged for scoring. A query has at most 64 distinct
/// non-ASCII scalars, so each fits in a spare symbol. 255 matches none.
fn encode_query(query: &str) -> (Vec<u8>, Vec<char>) {
    if query.is_ascii() {
        return (letters(query), Vec::new());
    }
    let mut extra = Vec::new();
    let symbols = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .take(MOST_LETTERS)
        .map(|c| {
            if c.is_ascii() {
                return c as u8;
            }
            let index = extra.iter().position(|&v| v == c).unwrap_or_else(|| {
                extra.push(c);
                extra.len() - 1
            });
            128 + index as u8
        })
        .collect();
    (symbols, extra)
}

fn encode_path<'a>(
    path: &'a str,
    extra: &[char],
    mut origins: Option<&mut Vec<usize>>,
) -> std::borrow::Cow<'a, [u8]> {
    if path.is_ascii() {
        return std::borrow::Cow::Borrowed(path.as_bytes());
    }
    let mut encoded = Vec::with_capacity(path.len());
    let mut offset = 0;
    for c in path.chars() {
        for part in c.to_lowercase() {
            if let Some(map) = origins.as_mut() {
                map.push(offset);
            }
            encoded.push(if c.is_ascii() {
                c as u8
            } else if part.is_ascii() {
                part as u8
            } else {
                extra
                    .iter()
                    .position(|&v| v == part)
                    .map_or(255, |i| 128 + i as u8)
            });
        }
        offset += c.len_utf16();
    }
    std::borrow::Cow::Owned(encoded)
}

/// The `limit` paths among `paths` that `query` fits best, best first.
///
/// The letters of the query must appear in the path in order, whatever
/// their case; spaces in the query are not letters. With no letters,
/// the first `limit` paths come back as they are.
#[must_use]
pub fn rank<S: AsRef<str> + Sync>(paths: &[S], query: &str, limit: usize) -> Ranked {
    let (wanted, extra) = encode_query(query);
    if wanted.is_empty() {
        return Ranked {
            matches: paths
                .iter()
                .take(limit)
                .enumerate()
                .map(|(index, path)| Found {
                    path: path.as_ref().to_string(),
                    positions: Vec::new(),
                    score: 0,
                    index,
                })
                .collect(),
            total: paths.len(),
            indexing: false,
        };
    }
    let wanted = Wanted::new(wanted);
    // Each path of `some` that fits: its score and which it is, counted
    // from `first`.
    let look = |first: usize, some: &[S]| {
        let mut fitting: Vec<(i64, usize)> = Vec::new();
        let mut placed = Vec::new();
        for (index, path) in some.iter().enumerate() {
            let path = encode_path(path.as_ref(), &extra, None);
            let score = wanted.score(&path, &mut placed);
            if score > NONE {
                // A shorter path wins a tie.
                fitting.push((
                    i64::from(score) * 1024 - path.len().min(1023) as i64,
                    first + index,
                ));
            }
        }
        fitting
    };
    // A long list is looked through in parts, one to a thread.
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(16);
    let mut fitting = if paths.len() < PATHS_TO_A_THREAD * 2 || threads < 2 {
        look(0, paths)
    } else {
        let part = paths.len().div_ceil(threads).max(PATHS_TO_A_THREAD);
        thread::scope(|scope| {
            let looking: Vec<_> = paths
                .chunks(part)
                .enumerate()
                .map(|(number, some)| {
                    let look = &look;
                    scope.spawn(move || look(number * part, some))
                })
                .collect();
            let mut all = Vec::new();
            for found in looking {
                // A part that could not be looked through finds nothing.
                all.extend(found.join().unwrap_or_default());
            }
            all
        })
    };
    let total = fitting.len();
    let mut scorer = Scorer::default();
    let wanted = wanted.letters;
    let best_first = |a: &(i64, usize), b: &(i64, usize)| b.0.cmp(&a.0).then(a.1.cmp(&b.1));
    if fitting.len() > limit && limit > 0 {
        fitting.select_nth_unstable_by(limit - 1, best_first);
    }
    fitting.truncate(limit);
    fitting.sort_unstable_by(best_first);
    let mut places = Vec::new();
    let matches = fitting
        .into_iter()
        .map(|(score, index)| {
            let path = paths[index].as_ref();
            let mut origins = Vec::new();
            let encoded = encode_path(path, &extra, Some(&mut origins));
            scorer.score(&wanted, &encoded, Some(&mut places));
            if !origins.is_empty() {
                for at in &mut places {
                    *at = origins[*at];
                }
                places.dedup();
            }
            Found {
                path: path.to_string(),
                positions: places.clone(),
                score,
                index,
            }
        })
        .collect();
    Ranked {
        matches,
        total,
        indexing: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{NONE, Scorer, Wanted, letters};

    /// The same numbers every time.
    struct Made(u64);

    impl Made {
        fn next(&mut self, below: usize) -> usize {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % below
        }

        fn text(&mut self, from: &[u8], length: usize) -> String {
            (0..length)
                .map(|_| from[self.next(from.len())] as char)
                .collect()
        }
    }

    /// Whether `wanted` appears in `path` in order.
    fn fits(wanted: &[u8], path: &[u8]) -> bool {
        let mut rest = wanted.iter().peekable();
        for byte in path {
            if rest.peek() == Some(&&byte.to_ascii_lowercase()) {
                rest.next();
            }
        }
        rest.peek().is_none()
    }

    #[test]
    fn the_quick_score_is_the_score_that_says_where_the_letters_are() {
        // Few letters, so that queries fit paths in many ways.
        let alphabet = b"abcAB/_.-";
        let mut made = Made(0x1234_5678_9ABC_DEF1);
        let mut scorer = Scorer::default();
        let mut placed = Vec::new();
        let mut places = Vec::new();
        let mut fitted = 0;
        for _ in 0..20_000 {
            let length = 1 + made.next(24);
            let path = made.text(alphabet, length);
            let length = 1 + made.next(5);
            let query = made.text(b"abc/_", length);
            let wanted = Wanted::new(letters(&query));
            let quick = wanted.score(path.as_bytes(), &mut placed);
            if !fits(&wanted.letters, path.as_bytes()) {
                assert_eq!(quick, NONE, "{query:?} does not fit {path:?}");
                continue;
            }
            fitted += 1;
            let slow = scorer.score(&wanted.letters, path.as_bytes(), Some(&mut places));
            assert_eq!(quick, slow, "{query:?} in {path:?}");
            // And the places it names are the query's letters, in order.
            assert_eq!(places.len(), wanted.letters.len());
            assert!(places.windows(2).all(|pair| pair[0] < pair[1]));
            for (place, letter) in places.iter().zip(&wanted.letters) {
                assert_eq!(path.as_bytes()[*place].to_ascii_lowercase(), *letter);
            }
        }
        assert!(
            fitted > 2_000,
            "only {fitted} of the queries fit their paths"
        );
    }
}
