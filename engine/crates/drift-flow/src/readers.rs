//! Reading files of whatever language has a catalog.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use drift_rope::Rope;
use drift_syntax::{Language, Languages, Syntax};

use crate::{Catalogs, File, Reader};

/// The largest file that is read, in bytes. One larger is made by a
/// program, not written, and reading it would hold everything else up.
const MOST_BYTES: usize = 2 * 1024 * 1024;

/// How much of a file's start is looked at to tell its language, where
/// its name does not say.
const START_BYTES: usize = 512;

/// The most threads a folder's files are read on at once, and the
/// fewest files that are worth more than one.
const MOST_THREADS: usize = 8;
const FEWEST_FOR_THREADS: usize = 32;

/// What was found in one file, and the text it was found in.
struct Held {
    /// The text, as a number that another text would not have, and
    /// its length.
    text: (u64, usize),
    /// The language it was read as.
    language: String,
    /// What was found. None if it could not be read.
    file: Option<Arc<File>>,
}

/// What was found in each file of a folder the last time it was looked
/// through, by path: a file whose text is as it was is not read
/// through again. It is good for the rules it was read by, and is
/// emptied when they change.
#[derive(Default)]
pub struct Kept {
    /// The rules everything here was read by, as a number that other
    /// rules would not have.
    rules: u64,
    files: HashMap<String, Held>,
}

impl Kept {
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
    /// The files that could be read, in the order they were asked for.
    pub files: Vec<Arc<File>>,
    /// How many of them were read through this time: the rest were
    /// as they were the time before.
    pub parsed: usize,
    /// Whether it was stopped before the end. What it had read by
    /// then is thrown away.
    pub stopped: bool,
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
        self.make_ready(languages, &pack);
        let (language, reader) = self.ready.get(&pack)?.as_ref()?;
        let family = self.catalogs.family(&pack)?;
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
    /// again; and `kept` is left holding what was found in each of
    /// these, and nothing else. `go_on` is asked after each file, and
    /// reading stops when it says no.
    pub fn read_all(
        &mut self,
        languages: &mut Languages,
        wanted: &[(String, String)],
        text_of: &(dyn Fn(&str) -> Option<String> + Sync),
        kept: &mut Kept,
        go_on: &(dyn Fn() -> bool + Sync),
    ) -> Read {
        // What was kept is of the rules as they were then.
        let rules = number_of(&format!("{:?}", self.catalogs));
        if kept.rules != rules {
            kept.files.clear();
            kept.rules = rules;
        }
        for (_, pack) in wanted {
            self.make_ready(languages, pack);
        }
        let (ready, catalogs) = (&self.ready, &self.catalogs);
        let before = &*kept;
        let next = AtomicUsize::new(0);
        let stopped = AtomicBool::new(false);
        // Each file as it was read, and whether it was read through.
        let one = |index: usize| -> Option<(Held, bool)> {
            let (path, pack) = &wanted[index];
            let text = text_of(path)?;
            let number = (number_of(&text), text.len());
            if let Some(held) = before.files.get(path)
                && held.text == number
                && held.language == *pack
            {
                let same = Held {
                    text: number,
                    language: pack.clone(),
                    file: held.file.clone(),
                };
                return Some((same, false));
            }
            let file = if text.len() > MOST_BYTES {
                None
            } else {
                ready
                    .get(pack)
                    .and_then(Option::as_ref)
                    .zip(catalogs.family(pack))
                    .and_then(|((language, reader), family)| {
                        parsed(language, reader, family, path, &text)
                    })
            };
            let held = Held {
                text: number,
                language: pack.clone(),
                file: file.map(Arc::new),
            };
            Some((held, true))
        };
        let work = || {
            let mut read: Vec<(usize, Option<(Held, bool)>)> = Vec::new();
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= wanted.len() || stopped.load(Ordering::Relaxed) {
                    return read;
                }
                read.push((index, one(index)));
                if !go_on() {
                    stopped.store(true, Ordering::Relaxed);
                }
            }
        };
        let threads = if wanted.len() < FEWEST_FOR_THREADS {
            1
        } else {
            thread::available_parallelism()
                .map_or(1, usize::from)
                .min(MOST_THREADS)
        };
        let mut read: Vec<(usize, Option<(Held, bool)>)> = if threads == 1 {
            work()
        } else {
            thread::scope(|scope| {
                let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
                let mut read = work();
                for other in others {
                    // One that could not finish read nothing that
                    // anyone has: its files are as if unreadable.
                    read.extend(other.join().unwrap_or_default());
                }
                read
            })
        };
        if stopped.load(Ordering::Relaxed) {
            return Read {
                stopped: true,
                ..Read::default()
            };
        }
        read.sort_by_key(|(index, _)| *index);
        let mut all = Read::default();
        let mut now: HashMap<String, Held> = HashMap::with_capacity(read.len());
        for (index, one) in read {
            let Some((held, parsed)) = one else {
                continue;
            };
            if let Some(file) = &held.file {
                all.files.push(file.clone());
                all.parsed += usize::from(parsed);
            }
            now.insert(wanted[index].0.clone(), held);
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

    /// What has been wrong with the catalogs' queries since this was
    /// last asked.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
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
