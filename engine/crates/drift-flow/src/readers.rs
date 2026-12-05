//! Reading files of whatever language has a catalog.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use drift_rope::Rope;
use drift_syntax::{Language, Languages, Syntax};

use crate::{Catalogs, File, Reader};

/// The largest file that is read, in bytes. One larger is made by a
/// program, not written, and reading it would hold everything else up.
const MOST_BYTES: usize = 2 * 1024 * 1024;

/// How much of a file's start is looked at to tell its language, where
/// its name does not say.
const START_BYTES: usize = 512;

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
        let mut start = text.len().min(START_BYTES);
        while !text.is_char_boundary(start) {
            start -= 1;
        }
        let pack = languages
            .packs()
            .detect(Some(Path::new(path)), &text[..start])?
            .name
            .clone();
        if !self.ready.contains_key(&pack) {
            let mut made = None;
            if let Some(catalog) = self.catalogs.get(&pack)
                && let Some(language) = languages.get(&pack)
            {
                let (reader, problems) = Reader::new(&language, catalog);
                self.problems.extend(
                    problems
                        .into_iter()
                        .map(|problem| format!("{pack}/flow.toml: {problem}")),
                );
                made = Some((language, reader));
            }
            self.ready.insert(pack.clone(), made);
        }
        let (language, reader) = self.ready.get(&pack)?.as_ref()?;
        let rope = Rope::from(text);
        let mut syntax = Syntax::new(language.clone());
        if !syntax.parse(&rope) {
            return None;
        }
        Some(File {
            path: path.to_string(),
            family: self.catalogs.family(&pack)?.to_string(),
            facts: reader.read(&syntax, &rope),
        })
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
