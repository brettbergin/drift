//! Reading files of whatever language has a catalog.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use drift_rope::Rope;
use drift_syntax::{Language, Languages, Syntax};

use crate::{Catalogs, File, Lasting, Reader, Scanned};

/// The largest file that is read, in bytes. One larger is made by a
/// program, not written, and reading it would hold everything else up.
pub(crate) const MOST_BYTES: usize = 2 * 1024 * 1024;

/// How much of a file's start is looked at to tell its language, where
/// its name does not say.
const START_BYTES: usize = 512;

/// The most threads a folder's files are read on at once, and the
/// fewest files that are worth more than one.
const MOST_THREADS: usize = 8;
const FEWEST_FOR_THREADS: usize = 32;

/// What was found in one file, and the text it was found in.
#[derive(Clone)]
struct Held {
    /// The text, as a number that another text would not have, and
    /// its length.
    text: (u64, usize),
    /// The language it was read as.
    language: String,
    /// The catalog it was judged by, as a number ([`Tags::rules`]).
    rules: u64,
    /// What was found. None if it could not be read.
    file: Option<Arc<File>>,
    /// What its tree said, and what read the tree ([`Tags::scanned`]):
    /// what is judged again when only the rules change. None if it
    /// could not be read.
    scanned: Option<(Arc<Scanned>, String)>,
}

/// What a file of one pack is read by, as numbers.
struct Tags {
    /// What reads its tree, the same in every run: this drift, the
    /// grammar, and the catalog's queries for functions, calls,
    /// imports, mentions and spaces, its builtins, and its doors that
    /// are doors by a mention. What is kept beyond this run is known
    /// by it.
    scanned: String,
    /// All of the catalog, and the family, besides.
    rules: u64,
}

/// What was found in each file of a folder the last time it was looked
/// through, by path: a file whose text is as it was is not read
/// through again. It is good for the rules it was read by, and is
/// emptied when they change.
#[derive(Default)]
pub struct Kept {
    files: HashMap<String, Held>,
    /// Where what is found is kept beyond this run, if anywhere.
    lasting: Option<Arc<dyn Lasting>>,
}

impl Kept {
    /// Nothing kept yet, with what is found kept beyond this run in
    /// `lasting` too, and read from there.
    #[must_use]
    pub fn lasting(lasting: Option<Arc<dyn Lasting>>) -> Self {
        Self {
            lasting,
            ..Self::default()
        }
    }

    /// Where what is found is kept beyond this run from now on.
    pub fn set_lasting(&mut self, lasting: Option<Arc<dyn Lasting>>) {
        self.lasting = lasting;
    }

    /// How many files it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether it holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// What reading a folder's files came to ([`Readers::read_all`]).
#[derive(Default)]
pub struct Read {
    /// The files that could be read, in the order they were asked
    /// for; and after them each `go.mod` and `Cargo.toml` beside one
    /// of them or above it ([`File::manifest`]).
    pub files: Vec<Arc<File>>,
    /// How many of them were read through this time: the rest were
    /// as they were the time before.
    pub parsed: usize,
    /// Whether it was stopped before the end. What it had read by
    /// then is thrown away.
    pub stopped: bool,
}

/// A file as its text was first read: as it was the look before, or
/// waiting to be read, with its text and what it is kept by beyond
/// this run (None where nothing is).
enum First {
    Same(Held),
    Wanting {
        number: (u64, usize),
        text: String,
        key: Option<String>,
    },
}

/// Whether a file waiting was read through, and if so what of it to
/// keep beyond this run.
enum Fresh {
    Kept,
    Parsed(Option<(String, Vec<u8>)>),
}

/// `one` of each of `0..count`, on as many as `threads` threads, with
/// which it was of: those not done when `stopped` was set are left
/// out.
fn each<T: Send>(
    count: usize,
    threads: usize,
    stopped: &AtomicBool,
    one: impl Fn(usize) -> T + Sync,
) -> Vec<(usize, T)> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done: Vec<(usize, T)> = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            if index >= count || stopped.load(Ordering::Relaxed) {
                return done;
            }
            done.push((index, one(index)));
        }
    };
    if threads <= 1 || count < 2 {
        return work();
    }
    thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut done = work();
        for other in others {
            // One that could not finish read nothing that anyone has:
            // its files are as if unreadable.
            done.extend(other.join().unwrap_or_default());
        }
        done
    })
}

/// `text` as a number that another text would not have.
fn number_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Reads files of any language that has a catalog: each by its own
/// language's, made ready the first time a file of the language comes.
pub struct Readers {
    catalogs: Catalogs,
    /// For each pack a file of has come, its language and its catalog
    /// made ready. None for one with no catalog, or that cannot be
    /// loaded.
    ready: HashMap<String, Option<(Arc<Language>, Reader)>>,
    problems: Vec<String>,
}

impl Readers {
    /// Readers that go by `catalogs`.
    #[must_use]
    pub fn new(catalogs: Catalogs) -> Self {
        Self {
            catalogs,
            ready: HashMap::new(),
            problems: Vec::new(),
        }
    }

    /// What is found in the file a report calls `path`, whose text is
    /// `text`. None if its language has no catalog or cannot be
    /// loaded, or if the file is too large to be worth reading.
    pub fn read(&mut self, languages: &mut Languages, path: &str, text: &str) -> Option<File> {
        if text.len() > MOST_BYTES {
            return None;
        }
        let pack = self.language(languages, path, text)?;
        self.read_as(languages, &pack, path, text)
    }

    /// As [`Readers::read`], of a file known to be of the language
    /// whose pack is `pack`, whatever its name says.
    pub fn read_as(
        &mut self,
        languages: &mut Languages,
        pack: &str,
        path: &str,
        text: &str,
    ) -> Option<File> {
        if text.len() > MOST_BYTES {
            return None;
        }
        self.make_ready(languages, pack);
        let (language, reader) = self.ready.get(pack)?.as_ref()?;
        let family = self.catalogs.family(pack)?;
        parsed(language, reader, family, path, text)
    }

    /// The language the file a report calls `path`, which begins with
    /// `start`, would be read as: the name of its pack. None if it is
    /// of no language, or of one with no catalog.
    #[must_use]
    pub fn language(&self, languages: &Languages, path: &str, start: &str) -> Option<String> {
        let mut end = start.len().min(START_BYTES);
        while !start.is_char_boundary(end) {
            end -= 1;
        }
        let pack = &languages
            .packs()
            .detect(Some(Path::new(path)), &start[..end])?
            .name;
        self.catalogs.get(pack).map(|_| pack.clone())
    }

    /// Whether the pack `pack` has a catalog: whether a file of its
    /// language is read at all.
    #[must_use]
    pub fn reads_as(&self, pack: &str) -> bool {
        self.catalogs.get(pack).is_some()
    }

    /// Makes the catalog of the pack `pack` ready, if it has not been.
    fn make_ready(&mut self, languages: &mut Languages, pack: &str) {
        if self.ready.contains_key(pack) {
            return;
        }
        let mut made = None;
        if let Some(catalog) = self.catalogs.get(pack)
            && let Some(language) = languages.get(pack)
        {
            let (reader, problems) = Reader::new(&language, catalog);
            let reader = reader.with_constants(self.catalogs.constants().clone());
            self.problems.extend(
                problems
                    .into_iter()
                    .map(|problem| format!("{pack}/flow.toml: {problem}")),
            );
            made = Some((language, reader));
        }
        self.ready.insert(pack.to_string(), made);
    }

    /// Reads every one of `wanted`, each a file a report calls by the
    /// first of the pair and of the language the second names
    /// ([`Readers::language`]), several at a time. `text_of` gives a
    /// file's text, or None for one that cannot be had.
    ///
    /// A file whose text is what `kept` has it as is not read through
    /// again; nor is one whose text, read by the same catalog and the
    /// same drift, `kept`'s [`Lasting`] has, if it has one. What is
    /// read through is put there. `kept` is left holding what was
    /// found in each of these, and nothing else. `go_on` is asked after
    /// each file, and reading stops when it says no.
    pub fn read_all(
        &mut self,
        languages: &mut Languages,
        wanted: &[(String, String)],
        text_of: &(dyn Fn(&str) -> Option<String> + Sync),
        kept: &mut Kept,
        go_on: &(dyn Fn() -> bool + Sync),
    ) -> Read {
        for (_, pack) in wanted {
            self.make_ready(languages, pack);
        }
        let tags: HashMap<&str, Tags> = wanted
            .iter()
            .map(|(_, pack)| pack.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|pack| {
                let grammar = languages.packs().pack(pack).map(|pack| &pack.grammar);
                let catalog = self.catalogs.get(pack);
                let reads = catalog.map(|catalog| {
                    (
                        &catalog.functions,
                        &catalog.calls,
                        &catalog.imports,
                        &catalog.builtins,
                        &catalog.uses,
                        &catalog.spaces,
                        &catalog.globals,
                        // What is kept of a file's mentions is what
                        // these doors made of them.
                        catalog
                            .effects
                            .iter()
                            .filter(|door| door.uses)
                            .collect::<Vec<_>>(),
                        // And of its literals, what these constants
                        // made of them.
                        &catalog.literals,
                    )
                });
                let with = format!(
                    "{}\0{pack}\0{grammar:?}\0{reads:?}\0{}",
                    crate::lasting::BUILD,
                    self.catalogs.constants().digest()
                );
                let scanned = format!("{:016x}", crate::lasting::stable(&with).0);
                let rules = number_of(&format!(
                    "{scanned}\0{catalog:?}\0{:?}",
                    self.catalogs.family(pack)
                ));
                (pack, Tags { scanned, rules })
            })
            .collect();
        let lasting = kept.lasting.clone();
        let (ready, catalogs) = (&self.ready, &self.catalogs);
        let before = &*kept;
        let stopped = AtomicBool::new(false);
        let threads = if wanted.len() < FEWEST_FOR_THREADS {
            1
        } else {
            thread::available_parallelism()
                .map_or(1, usize::from)
                .min(MOST_THREADS)
        };
        let step = || {
            if !go_on() {
                stopped.store(true, Ordering::Relaxed);
            }
        };
        // What `scanned` comes to by the catalog as it is now, for the
        // file `path` of `pack` whose text is `text`: None if it has no
        // reader or family, or `scanned` lacks a query of it.
        let judged = |path: &str, pack: &str, scanned: &Scanned, text: &str| -> Option<File> {
            let ((_, reader), family) = ready.get(pack)?.as_ref().zip(catalogs.family(pack))?;
            reader.covers(scanned).then(|| File {
                path: path.to_string(),
                family: family.to_string(),
                facts: reader.judge(scanned, text),
            })
        };
        // First each file's text: a file as it was the look before is
        // done with, judged again if only the rules changed; the rest
        // wait, with their text, for what is kept of them beyond this
        // run to be asked for all at once.
        let first = each(wanted.len(), threads, &stopped, |index| -> Option<First> {
            let (path, pack) = &wanted[index];
            let Some(text) = text_of(path) else {
                step();
                return None;
            };
            let number = (number_of(&text), text.len());
            let tags = &tags[pack.as_str()];
            if let Some(held) = before.files.get(path)
                && held.text == number
                && held.language == *pack
            {
                if held.rules == tags.rules {
                    step();
                    return Some(First::Same(held.clone()));
                }
                if let Some((scanned, by)) = &held.scanned
                    && *by == tags.scanned
                    && let Some(file) = judged(path, pack, scanned, &text)
                {
                    step();
                    return Some(First::Same(Held {
                        rules: tags.rules,
                        file: Some(Arc::new(file)),
                        ..held.clone()
                    }));
                }
            }
            let key = lasting.as_ref().map(|_| {
                let (high, low) = crate::lasting::stable(&text);
                format!(
                    "{high:016x}{low:016x}-{:x}-{pack}-{}",
                    text.len(),
                    tags.scanned
                )
            });
            Some(First::Wanting { number, text, key })
        });
        if stopped.load(Ordering::Relaxed) {
            return Read {
                stopped: true,
                ..Read::default()
            };
        }
        let mut first: Vec<Option<First>> = {
            let mut all: Vec<Option<First>> = (0..wanted.len()).map(|_| None).collect();
            for (index, one) in first {
                all[index] = one;
            }
            all
        };
        // What is kept of the rest beyond this run.
        let waiting: Vec<usize> = (0..wanted.len())
            .filter(|index| matches!(first[*index], Some(First::Wanting { .. })))
            .collect();
        let mut found: HashMap<usize, Vec<u8>> = HashMap::new();
        if let Some(lasting) = &lasting {
            let asked: Vec<(usize, String)> = waiting
                .iter()
                .filter_map(|index| match &first[*index] {
                    Some(First::Wanting { key: Some(key), .. }) => Some((*index, key.clone())),
                    _ => None,
                })
                .collect();
            let keys: Vec<String> = asked.iter().map(|(_, key)| key.clone()).collect();
            for ((index, _), bytes) in asked.iter().zip(lasting.find(&keys)) {
                if let Some(bytes) = bytes {
                    found.insert(*index, bytes);
                }
            }
        }
        // Then the rest: each judged from what was kept beyond this run
        // if that has all the catalog asks for, or read through.
        let firsts = &first;
        let found = &found;
        let second = each(waiting.len(), threads, &stopped, |at| -> (Held, Fresh) {
            let index = waiting[at];
            let Some(First::Wanting { number, text, key }) = &firsts[index] else {
                unreachable!("only those waiting are read");
            };
            let (path, pack) = &wanted[index];
            let tags = &tags[pack.as_str()];
            let had: Option<Scanned> = found
                .get(&index)
                .and_then(|bytes| serde_json::from_slice(bytes).ok());
            let from_kept = had.as_ref().and_then(|scanned| {
                judged(path, pack, scanned, text).map(|file| (file, scanned.clone()))
            });
            let (file, scanned, fresh) = match from_kept {
                Some((file, scanned)) => (Some(file), Some(scanned), Fresh::Kept),
                None if text.len() > MOST_BYTES => (None, None, Fresh::Parsed(None)),
                None => {
                    let read = ready
                        .get(pack)
                        .and_then(Option::as_ref)
                        .zip(catalogs.family(pack))
                        .and_then(|((language, reader), family)| {
                            let (mut scanned, rope) = scanned_of(language, reader, text)?;
                            // What was found by a query this catalog no
                            // longer has is kept with it, for when it
                            // has it again.
                            if let Some(had) = had {
                                for (query, places) in had.matched {
                                    scanned.matched.entry(query).or_insert(places);
                                }
                            }
                            let file = File {
                                path: path.clone(),
                                family: family.to_string(),
                                facts: reader.judge_parsed(&scanned, text, &rope),
                            };
                            Some((file, scanned))
                        });
                    let keep = key
                        .as_ref()
                        .zip(read.as_ref())
                        .and_then(|(key, (_, scanned))| {
                            Some((key.clone(), serde_json::to_vec(scanned).ok()?))
                        });
                    match read {
                        Some((file, scanned)) => (Some(file), Some(scanned), Fresh::Parsed(keep)),
                        None => (None, None, Fresh::Parsed(None)),
                    }
                }
            };
            step();
            let held = Held {
                text: *number,
                language: pack.clone(),
                rules: tags.rules,
                file: file.map(Arc::new),
                scanned: scanned.map(|scanned| (Arc::new(scanned), tags.scanned.clone())),
            };
            (held, fresh)
        });
        if stopped.load(Ordering::Relaxed) {
            return Read {
                stopped: true,
                ..Read::default()
            };
        }
        let mut parsed_now = vec![false; wanted.len()];
        let mut keep = Vec::new();
        for (at, (held, fresh)) in second {
            let index = waiting[at];
            if let Fresh::Parsed(entry) = fresh {
                parsed_now[index] = true;
                keep.extend(entry);
            }
            first[index] = Some(First::Same(held));
        }
        if let Some(lasting) = &lasting
            && !keep.is_empty()
        {
            lasting.keep(keep);
        }
        let mut all = Read::default();
        let mut now: HashMap<String, Held> = HashMap::with_capacity(wanted.len());
        for (index, one) in first.into_iter().enumerate() {
            let Some(First::Same(held)) = one else {
                continue;
            };
            if let Some(file) = &held.file {
                all.files.push(file.clone());
                all.parsed += usize::from(parsed_now[index]);
            }
            now.insert(wanted[index].0.clone(), held);
        }
        // What says where the packages of the files read are: each
        // `go.mod` or `Cargo.toml` beside one of them or above it.
        let mut manifests = std::collections::BTreeSet::new();
        for (path, pack) in wanted {
            let named = catalogs.family(pack).and_then(crate::manifest_of);
            let (Some(named), true) = (named, now.contains_key(path)) else {
                continue;
            };
            let mut folder = path.as_str();
            while let Some(slash) = folder.rfind('/') {
                folder = &folder[..slash];
                if !manifests.insert(format!("{folder}/{named}")) {
                    break;
                }
            }
            manifests.insert(named.to_string());
        }
        for path in manifests {
            if !now.contains_key(&path)
                && let Some(text) = text_of(&path)
                && text.len() <= MOST_BYTES
            {
                all.files.push(Arc::new(File::manifest(&path, &text)));
            }
        }
        kept.files = now;
        all
    }

    /// Whether the file a report calls `path` is one these would
    /// read, going by its name: whether its language has a catalog.
    #[must_use]
    pub fn reads(&self, languages: &Languages, path: &str) -> bool {
        languages
            .packs()
            .detect(Some(Path::new(path)), "")
            .is_some_and(|pack| self.catalogs.get(&pack.name).is_some())
    }

    /// The language the file a report calls `path` would be read as,
    /// as [`Readers::reads_file`] tells it: the name of its pack. None
    /// if it is of no language, or of one with no catalog.
    pub fn language_of(
        &self,
        languages: &Languages,
        path: &str,
        start: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let pack = &languages.packs().detect_file(Path::new(path), start)?.name;
        self.catalogs.get(pack).map(|_| pack.clone())
    }

    /// Whether the file a report calls `path` is one these would read:
    /// by its name, or for a name with no extension (a script) by how
    /// it begins, which `start` is asked for only then.
    pub fn reads_file(
        &self,
        languages: &Languages,
        path: &str,
        start: impl FnOnce() -> Option<String>,
    ) -> bool {
        languages
            .packs()
            .detect_file(Path::new(path), start)
            .is_some_and(|pack| self.catalogs.get(&pack.name).is_some())
    }

    /// A nonempty partial table is insufficient for an unrelated rule.
    pub(crate) fn covers_capability(&self, pack: &str, name: &str) -> bool {
        self.catalogs.get(pack).is_some_and(|catalog| {
            !catalog.effects.is_empty()
                && catalog
                    .coverage
                    .as_ref()
                    .is_none_or(|names| names.iter().any(|listed| listed == name))
        })
    }

    /// The doors of the pack `pack`, as its catalog has them.
    pub(crate) fn doors(&self, pack: &str) -> &[crate::Door] {
        self.catalogs
            .get(pack)
            .map_or(&[], |catalog| catalog.effects.as_slice())
    }

    /// The catalog of the pack `pack` and this drift, as a number
    /// that another catalog or another drift would not have, the same
    /// in every run: what is worked out of a whole package is kept by
    /// it (`crate::packages`).
    pub(crate) fn tag(&self, pack: &str) -> String {
        let with = format!(
            "{}\0{pack}\0{:?}\0{:?}\0{}",
            crate::lasting::BUILD,
            self.catalogs.get(pack),
            self.catalogs.family(pack),
            self.catalogs.constants().digest()
        );
        format!("{:016x}", crate::lasting::stable(&with).0)
    }

    /// The constants of algorithms and wire protocols looked for in
    /// what these read (`packs/constants.toml`).
    pub(crate) fn constants(&self) -> &crate::Constants {
        self.catalogs.constants()
    }

    /// What has been wrong with the catalogs' queries since this was
    /// last asked.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
}

/// What the tree of `text` says by `reader`, a pack's catalog made
/// ready for `language`, and the text as a rope. None if the text
/// cannot be parsed.
fn scanned_of(language: &Arc<Language>, reader: &Reader, text: &str) -> Option<(Scanned, Rope)> {
    let rope = Rope::from(text);
    let mut syntax = Syntax::new(language.clone());
    if !syntax.parse(&rope) {
        return None;
    }
    Some((reader.scan_whole(&syntax, &rope, Some(text)), rope))
}

/// What `reader`, a pack's catalog made ready, finds in
/// the file a report calls `path`, whose text is `text`. None if the
/// text cannot be parsed.
fn parsed(
    language: &Arc<Language>,
    reader: &Reader,
    family: &str,
    path: &str,
    text: &str,
) -> Option<File> {
    let rope = Rope::from(text);
    let mut syntax = Syntax::new(language.clone());
    if !syntax.parse(&rope) {
        return None;
    }
    Some(File {
        path: path.to_string(),
        family: family.to_string(),
        facts: reader.read(&syntax, &rope),
    })
}
