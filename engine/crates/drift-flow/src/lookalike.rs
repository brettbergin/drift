//! Look-alikes: the functions of a folder shaped like one a person
//! pointed at, or chose as the sanctioned way of a capability
//! (docs/capabilities.md, "Look-alikes"; docs/flow.md, "Fingerprints
//! and look-alikes").
//!
//! The fingerprint of every function of the folder's own code
//! ([`crate::shape`]) is taken once a read ([`Index::build`]), with a
//! MinHash of its k-grams in [`HASHES`] numbers, put in [`BANDS`]
//! bands of [`ROWS`]: two functions that share a band are candidates,
//! and each candidate is scored exactly ([`score`]). A function of
//! fewer than [`MOST_TRIVIAL`] tokens is too small to say anything
//! by, and is neither asked about nor suggested.
//!
//! A look-alike is a suggestion. It is never a way of a capability,
//! never counted, and never breaks a requirement: a person confirms one
//! (it is then among the capability's `functions`) or dismisses it for
//! good (`dismissed`, by place).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::Place;
use crate::capability::Capabilities;
use crate::graph::File;
use crate::left::Left;
use crate::shape::{Fingerprint, Worked, fingerprint_with, mix};
use crate::summary::{Scope, Summaries};
use crate::ways::pointed_at;

/// How many MinHash numbers a fingerprint has.
pub const HASHES: usize = 64;
/// In how many bands they are put.
pub const BANDS: usize = 32;
/// How many numbers a band is.
pub const ROWS: usize = 2;

/// The fewest tokens a body has to be anything but trivial.
pub const MOST_TRIVIAL: usize = 24;

/// The score from which a function is suggested.
pub const THRESHOLD: f64 = 0.6;

/// The least a body has to be alike for a function to be suggested,
/// whatever else it shares.
pub const LEAST_BODY: f64 = 0.3;

/// The least a body has to be alike where neither function calls
/// anything: with nothing else to tell them by, two constructors that
/// only keep what they are handed look alike, and are not.
pub const LEAST_BODY_WITHOUT_CALLS: f64 = 0.8;

/// The least a body has to be alike where either function is a
/// constructor ([`CONSTRUCTORS`]): what one keeps of what it is handed
/// is its class's, and constructors are alike by their nature.
pub const LEAST_BODY_OF_CONSTRUCTORS: f64 = 0.9;

/// The names of constructors.
const CONSTRUCTORS: &[&str] = &["initialize", "__init__", "constructor"];

/// What the body weighs in a score. A part neither function has (no
/// calls, no effects) is left out, and the rest weigh as much between
/// them.
pub const BODY_WEIGHT: f64 = 0.55;
/// What the callees weigh.
pub const CALLEES_WEIGHT: f64 = 0.2;
/// What the effects weigh.
pub const EFFECTS_WEIGHT: f64 = 0.1;
/// What the shape weighs.
pub const SHAPE_WEIGHT: f64 = 0.15;

/// A band shared by more functions than this says nothing of any of
/// them, and gives no candidates.
const MOST_IN_BAND: usize = 2000;

/// A function shaped like another.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lookalike {
    /// The file, from the folder.
    pub file: String,
    /// The function, with what it is written in.
    pub function: String,
    /// The place, as `functions` and `dismissed` write it.
    pub place: String,
    /// Where its name is.
    pub at: Place,
    /// How alike, from 0 to 1, in hundredths.
    pub score: f64,
    /// How alike the bodies are alone.
    pub body: f64,
    /// What they share, in words.
    pub evidence: Vec<String>,
    /// Always true: a look-alike is a suggestion.
    pub suggested: bool,
    /// The function it is like, where several were asked about.
    pub like: String,
    /// The place it is, among the summaries.
    #[serde(skip)]
    pub scope: Scope,
}

/// The size of what `a` and `b`, each sorted and once, share, over
/// all of them.
fn jaccard<T: Ord>(a: &[T], b: &[T]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let (mut i, mut j, mut shared) = (0, 0, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                shared += 1;
                i += 1;
                j += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let alike = shared as f64 / (a.len() + b.len() - shared) as f64;
    alike
}

fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// How alike `a` and `b` are, from 0 to 1, and what they share in
/// words. The parts, each from 0 to 1:
///
/// - the body: the k-grams both have, over those either has;
/// - the callees: the names they call and the functions their calls
///   are worked out to be to, both, over either;
/// - the effects: the effects both reach, over either;
/// - the shape: the mean of whether they take as many parameters (a
///   half for one more or less), how alike the words of their names
///   are (where either has one), and whether both or neither hand a
///   value back and are `async`.
///
/// Weighed [`BODY_WEIGHT`], [`CALLEES_WEIGHT`], [`EFFECTS_WEIGHT`], [`SHAPE_WEIGHT`].
#[must_use]
pub fn score(a: &Fingerprint, b: &Fingerprint) -> (f64, f64, Vec<String>) {
    let body = jaccard(&a.grams, &b.grams);
    let mut evidence: Vec<String> = Vec::new();
    if a.grams == b.grams {
        evidence.push("the same normalised body".to_string());
    } else {
        evidence.push(format!("bodies {:.0}% alike", body * 100.0));
    }
    let mut parts: Vec<(f64, f64)> = vec![(BODY_WEIGHT, body)];
    // Callees.
    let keys = |print: &Fingerprint| -> Vec<String> {
        let mut keys: Vec<String> = print
            .calls
            .iter()
            .map(|callee| callee.name.clone())
            .chain(print.resolved.iter().map(|place| format!("@{place}")))
            .collect();
        keys.sort();
        keys.dedup();
        keys
    };
    let (ka, kb) = (keys(a), keys(b));
    if !(ka.is_empty() && kb.is_empty()) {
        parts.push((CALLEES_WEIGHT, jaccard(&ka, &kb)));
    }
    // Effects.
    let effects = |print: &Fingerprint| -> Vec<String> {
        let mut all: Vec<String> = print
            .effects_sure
            .iter()
            .chain(&print.effects_unsure)
            .cloned()
            .collect();
        all.sort();
        all.dedup();
        all
    };
    let (ea, eb) = (effects(a), effects(b));
    if !(ea.is_empty() && eb.is_empty()) {
        parts.push((EFFECTS_WEIGHT, jaccard(&ea, &eb)));
    }
    // Shape.
    let (pa, pb) = (&a.shape.parameters, &b.shape.parameters);
    let count = match pa.len().abs_diff(pb.len()) {
        0 => 1.0,
        1 => 0.5,
        _ => 0.0,
    };
    let mut shape = vec![
        count,
        f64::from(u8::from(a.shape.returns == b.shape.returns)),
        f64::from(u8::from(a.shape.is_async == b.shape.is_async)),
    ];
    let word_set = |names: &[String]| -> Vec<String> {
        let mut words: Vec<String> = names
            .iter()
            .flat_map(|name| name.split('_').map(str::to_string))
            .filter(|word| !word.is_empty())
            .collect();
        words.sort();
        words.dedup();
        words
    };
    if !(pa.is_empty() && pb.is_empty()) {
        shape.push(jaccard(&word_set(pa), &word_set(pb)));
    }
    #[allow(clippy::cast_precision_loss)]
    let shape_score = shape.iter().sum::<f64>() / shape.len() as f64;
    parts.push((SHAPE_WEIGHT, shape_score));
    let weight: f64 = parts.iter().map(|(weight, _)| weight).sum();
    let total = parts
        .iter()
        .map(|(weight, part)| weight * part)
        .sum::<f64>()
        / weight;
    // What they share, in words.
    if a.loops && b.loops {
        evidence.push("both loop".to_string());
    }
    if a.catches && b.catches {
        evidence.push("both catch an error".to_string());
    }
    let names_a: HashSet<&str> = a.calls.iter().map(|callee| callee.name.as_str()).collect();
    let mut shared: Vec<&str> = b
        .calls
        .iter()
        .map(|callee| callee.name.as_str())
        .filter(|name| names_a.contains(name))
        .collect();
    shared.sort_unstable();
    shared.dedup();
    if !shared.is_empty() {
        let shown: Vec<String> = shared
            .iter()
            .take(6)
            .map(|name| format!("`{name}`"))
            .collect();
        evidence.push(format!(
            "both call {}{}",
            shown.join(", "),
            if shared.len() > 6 { ", ..." } else { "" }
        ));
    }
    let both: Vec<&String> = a
        .resolved
        .iter()
        .filter(|place| b.resolved.contains(place))
        .collect();
    if let Some(first) = both.first() {
        evidence.push(format!("both call {first}"));
    }
    let reached: Vec<&String> = ea.iter().filter(|effect| eb.contains(effect)).collect();
    if !reached.is_empty() {
        evidence.push(format!(
            "both reach {}",
            reached
                .iter()
                .map(|effect| effect.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !pa.is_empty() && pa == pb {
        evidence.push(format!(
            "the same {} parameter{} ({})",
            pa.len(),
            if pa.len() == 1 { "" } else { "s" },
            pa.join(", ")
        ));
    } else if !pa.is_empty() && pa.len() == pb.len() {
        evidence.push(format!(
            "both take {} parameter{}",
            pa.len(),
            if pa.len() == 1 { "" } else { "s" }
        ));
    }
    if a.shape.returns && b.shape.returns {
        evidence.push("both return a value".to_string());
    }
    if a.shape.is_async && b.shape.is_async {
        evidence.push("both async".to_string());
    }
    (hundredths(total), hundredths(body), evidence)
}

/// The odd multipliers and the additions of the MinHash's
/// [`HASHES`] functions of a k-gram, `a * gram + b` in 64 bits, its
/// high half: fixed, from [`mix`].
fn seeds() -> &'static [(u64, u64); HASHES] {
    static SEEDS: std::sync::OnceLock<[(u64, u64); HASHES]> = std::sync::OnceLock::new();
    SEEDS.get_or_init(|| {
        let mut seeds = [(0u64, 0u64); HASHES];
        for (at, seed) in seeds.iter_mut().enumerate() {
            *seed = (mix(2 * at as u64 + 1) | 1, mix(2 * at as u64 + 2));
        }
        seeds
    })
}

/// The MinHash of `grams`: for each of [`HASHES`] functions, the
/// least it makes of any of them.
fn minhash(grams: &[u32]) -> [u32; HASHES] {
    let mut least = [u32::MAX; HASHES];
    let seeds = seeds();
    for gram in grams {
        let base = u64::from(*gram);
        for ((times, plus), slot) in seeds.iter().zip(least.iter_mut()) {
            let value = (base.wrapping_mul(*times).wrapping_add(*plus) >> 32) as u32;
            if value < *slot {
                *slot = value;
            }
        }
    }
    least
}

fn band_key(band: usize, hashes: &[u32]) -> u64 {
    let mut key = mix(band as u64 + 0x6261_6e64);
    for value in hashes {
        key = mix(key ^ u64::from(*value));
    }
    key
}

/// The fingerprints of a folder's functions, and the bands that find
/// candidates among them: taken once a read.
#[derive(Debug, Default)]
pub struct Index {
    prints: Vec<Fingerprint>,
    by_scope: HashMap<Scope, usize>,
    bands: HashMap<u64, Vec<u32>>,
    /// The places that call each place, worked out.
    callers: HashMap<Scope, Vec<Scope>>,
}

impl Index {
    /// The fingerprints of every function of `files` with a name (but
    /// what `left` leaves out), whose summaries are `all`.
    #[must_use]
    pub fn build(files: &[File], all: &Summaries, left: &Left) -> Self {
        let from = Worked::of(all);
        // Whoever calls a function, surely or not, is no look-alike of
        // it.
        let mut callers: HashMap<Scope, Vec<Scope>> = HashMap::new();
        for (scope, _, to, _) in all.calls_worked_out() {
            if to != scope {
                callers.entry(to).or_default().push(scope);
            }
        }
        let prints: Vec<Fingerprint> = all
            .scopes()
            .filter(|scope| scope.function.is_some() && !left.out(&files[scope.file].path))
            .filter_map(|scope| fingerprint_with(files, all, scope, &from))
            .collect();
        let mut bands: HashMap<u64, Vec<u32>> = HashMap::new();
        let mut by_scope = HashMap::new();
        for (at, print) in prints.iter().enumerate() {
            by_scope.insert(print.scope, at);
            if print.tokens < MOST_TRIVIAL {
                continue;
            }
            let hashes = minhash(&print.grams);
            for band in 0..BANDS {
                bands
                    .entry(band_key(band, &hashes[band * ROWS..(band + 1) * ROWS]))
                    .or_default()
                    .push(u32::try_from(at).unwrap_or(u32::MAX));
            }
        }
        Self {
            prints,
            by_scope,
            bands,
            callers,
        }
    }

    /// How many functions it has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.prints.len()
    }

    /// Whether it has none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.prints.is_empty()
    }

    /// The fingerprint of `scope`.
    #[must_use]
    pub fn get(&self, scope: Scope) -> Option<&Fingerprint> {
        self.by_scope.get(&scope).map(|at| &self.prints[*at])
    }

    /// The fingerprint of the function `place` (`file::function`)
    /// names.
    #[must_use]
    pub fn named(&self, files: &[File], all: &Summaries, place: &str) -> Option<&Fingerprint> {
        self.get(pointed_at(files, all, place)?)
    }

    /// The functions shaped like `scope`, best first, but `scope`
    /// itself, a function it is written in or that is written in it,
    /// one that calls it, and those of `leave`. None if it is trivial.
    #[must_use]
    pub fn like(&self, scope: Scope, leave: &HashSet<Scope>) -> Vec<Lookalike> {
        let Some(query) = self.get(scope) else {
            return Vec::new();
        };
        if query.tokens < MOST_TRIVIAL {
            return Vec::new();
        }
        let hashes = minhash(&query.grams);
        let mut candidates: HashSet<u32> = HashSet::new();
        for band in 0..BANDS {
            if let Some(found) = self
                .bands
                .get(&band_key(band, &hashes[band * ROWS..(band + 1) * ROWS]))
                .filter(|found| found.len() <= MOST_IN_BAND)
            {
                candidates.extend(found.iter().copied());
            }
        }
        let callers: HashSet<Scope> = self
            .callers
            .get(&scope)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let mut found: Vec<Lookalike> = Vec::new();
        for at in candidates {
            let other = &self.prints[at as usize];
            if other.scope == scope
                || leave.contains(&other.scope)
                || callers.contains(&other.scope)
                || other.tokens < MOST_TRIVIAL
                || (other.file == query.file && nested(query, other))
            {
                continue;
            }
            let (total, body, evidence) = score(query, other);
            let called = !(query.calls.is_empty() && other.calls.is_empty());
            let constructor = [query, other].iter().any(|print| {
                CONSTRUCTORS.contains(&print.function.rsplit('.').next().unwrap_or_default())
            });
            if total < THRESHOLD
                || body < LEAST_BODY
                || (!called && body < LEAST_BODY_WITHOUT_CALLS)
                || (constructor && body < LEAST_BODY_OF_CONSTRUCTORS)
            {
                continue;
            }
            found.push(Lookalike {
                file: other.file.clone(),
                function: other.function.clone(),
                place: other.place.clone(),
                at: other.at,
                score: total,
                body,
                evidence,
                suggested: true,
                like: query.place.clone(),
                scope: other.scope,
            });
        }
        found.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.place.cmp(&b.place))
        });
        found
    }
}

/// Whether one of `a` and `b`, of one file, is written in the other.
fn nested(a: &Fingerprint, b: &Fingerprint) -> bool {
    a.place.starts_with(&format!("{}.", b.place)) || b.place.starts_with(&format!("{}.", a.place))
}

/// The look-alikes of one capability: at most a page of them, and how
/// many more there are.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CapabilityLookalikes {
    /// The capability, by its name.
    pub name: String,
    /// The functions they are like: the capability's `functions` and
    /// `sanctioned` that are functions of the folder.
    pub of: Vec<String>,
    /// All of them, best first.
    pub lookalikes: Vec<Lookalike>,
}

/// The look-alikes of each capability with `functions` or
/// `sanctioned`: functions shaped like one of those, but those, what
/// it has `dismissed`, and each other's callers. Each is said once,
/// with the best score it has, best first.
#[must_use]
pub fn capability_lookalikes(
    index: &Index,
    files: &[File],
    all: &Summaries,
    capabilities: &Capabilities,
) -> BTreeMap<String, CapabilityLookalikes> {
    let mut found = BTreeMap::new();
    for capability in capabilities.all() {
        let places: Vec<&String> = capability
            .functions
            .iter()
            .chain(&capability.sanctioned)
            .collect();
        if places.is_empty() {
            continue;
        }
        let mut of: Vec<(String, Scope)> = Vec::new();
        for place in places {
            if let Some(scope) = pointed_at(files, all, place)
                && !of.iter().any(|(_, had)| *had == scope)
            {
                of.push((place.trim().to_string(), scope));
            }
        }
        let mut leave: HashSet<Scope> = of.iter().map(|(_, scope)| *scope).collect();
        leave.extend(
            capability
                .dismissed
                .iter()
                .filter_map(|place| pointed_at(files, all, place)),
        );
        let mut best: HashMap<Scope, Lookalike> = HashMap::new();
        for (_, scope) in &of {
            for one in index.like(*scope, &leave) {
                match best.get(&one.scope) {
                    Some(had) if had.score >= one.score => {}
                    _ => {
                        best.insert(one.scope, one);
                    }
                }
            }
        }
        let mut lookalikes: Vec<Lookalike> = best.into_values().collect();
        lookalikes.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.place.cmp(&b.place))
        });
        found.insert(
            capability.name.clone(),
            CapabilityLookalikes {
                name: capability.name.clone(),
                of: of.into_iter().map(|(place, _)| place).collect(),
                lookalikes,
            },
        );
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jaccard_is_what_is_shared_over_all() {
        assert!((jaccard(&[1, 2, 3], &[2, 3, 4]) - 0.5).abs() < 1e-9);
        assert!((jaccard::<u32>(&[], &[]) - 1.0).abs() < 1e-9);
        assert!(jaccard(&[1], &[2]).abs() < 1e-9);
    }

    #[test]
    fn a_minhash_is_the_same_every_time() {
        assert_eq!(minhash(&[1, 2, 3]), minhash(&[3, 2, 1]));
        assert_ne!(minhash(&[1, 2, 3]), minhash(&[4, 5, 6]));
    }
}
