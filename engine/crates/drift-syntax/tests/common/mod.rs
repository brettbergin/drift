//! What the syntax tests share: the repository's packs and their built
//! grammars, and reading colors back.
#![allow(dead_code)]

use std::path::PathBuf;

use drift_rope::Rope;
use drift_syntax::{Languages, Packs, Role, Span, Syntax};

/// The top of the repository.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The repository's packs, with the grammars `make grammars` built.
pub fn languages() -> Languages {
    let root = root();
    let (packs, problems) = Packs::load(&root.join("packs"), &root.join("build/grammars"));
    assert!(problems.is_empty(), "{problems:?}");
    Languages::new(packs)
}

/// All of `source`, parsed as `language` and colored.
pub fn spans_of(language: &str, source: &str) -> Vec<Span> {
    let mut languages = languages();
    let loaded = languages.get(language);
    let problems = languages.take_problems();
    let loaded =
        loaded.unwrap_or_else(|| panic!("the {language} pack does not load: {problems:?}"));
    let rope = Rope::from(source);
    let mut syntax = Syntax::new(loaded);
    assert!(syntax.parse(&rope));
    let spans = syntax.highlight(&rope, 0..rope.len_bytes(), &mut languages);
    let problems = languages.take_problems();
    assert!(problems.is_empty(), "{problems:?}");
    spans
}

/// What the byte at `offset` is colored as.
pub fn role_at(spans: &[Span], offset: usize) -> Role {
    spans
        .iter()
        .find(|span| span.start <= offset && offset < span.end)
        .map_or(Role::Plain, |span| span.role)
}

/// What the first `needle` in `source` is colored as. All of it must be
/// one color.
pub fn role_of(spans: &[Span], source: &str, needle: &str) -> Role {
    let start = source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} is not in the text"));
    let end = start + needle.len();
    let role_at = |offset: usize| {
        spans
            .iter()
            .find(|span| span.start <= offset && offset < span.end)
            .map_or(Role::Plain, |span| span.role)
    };
    let role = role_at(start);
    for offset in start..end {
        assert_eq!(
            role_at(offset),
            role,
            "{needle:?} is not one color: byte {} of it differs",
            offset - start
        );
    }
    role
}
