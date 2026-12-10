//! A fixture folder's `expected.txt` held against what the engine
//! finds: every sure effect site, one a line, as
//! `<file>:<line>:<effect>:<module>:<name>`, and `# not: <file>:<line>`
//! for a line that must have no sure site. `# later: ` begins a line
//! the engine cannot do yet, with why: it is held to nothing.

use std::collections::BTreeSet;
use std::path::Path;

use drift_flow::File;

/// A line of `expected.txt` that names a site, apart: the file, the
/// line, the effect, the door's module (empty for the language's own
/// names) and its name. The module and the name are apart at the one
/// colon that is not part of a `::`.
fn apart(line: &str) -> (String, u32, String, String, String) {
    let mut parts = line.splitn(4, ':');
    let mut next = || {
        parts
            .next()
            .unwrap_or_else(|| panic!("{line}: too few parts"))
    };
    let (file, at, effect, rest) = (next(), next(), next(), next());
    let at = at.parse().unwrap_or_else(|_| panic!("{line}: no line"));
    let (module, name) = match rest.strip_prefix(':') {
        Some(name) => ("", name),
        None => {
            let bytes = rest.as_bytes();
            let colon = (0..bytes.len())
                .find(|&at| {
                    bytes[at] == b':'
                        && bytes.get(at + 1) != Some(&b':')
                        && (at == 0 || bytes[at - 1] != b':')
                })
                .unwrap_or_else(|| panic!("{line}: no name"));
            (&rest[..colon], &rest[colon + 1..])
        }
    };
    (
        file.to_string(),
        at,
        effect.to_string(),
        module.to_string(),
        name.to_string(),
    )
}

/// Holds `files`, the fixture folder `folder` as the engine read it,
/// to the folder's `expected.txt`: the sure sites are those it lists
/// and no others, and no line it says is none has one. Answers with
/// how many sites it listed.
pub fn held(folder: &Path, files: &[File]) -> usize {
    let expected = std::fs::read_to_string(folder.join("expected.txt")).expect("it is there");
    let mut wanted = BTreeSet::new();
    let mut none = Vec::new();
    for line in expected.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("# not:") {
            let place = rest.split_whitespace().next().expect("a place");
            let (file, at) = place.rsplit_once(':').expect("a file and a line");
            none.push((file.to_string(), at.parse::<u32>().expect("a line")));
        } else if !line.is_empty() && !line.starts_with('#') {
            wanted.insert(apart(line));
        }
    }
    let mut found = BTreeSet::new();
    for file in files {
        for site in file.facts.effects.iter().filter(|site| site.sure) {
            found.insert((
                file.path.clone(),
                site.at.line + 1,
                site.effect.clone(),
                site.module.clone(),
                site.name.clone(),
            ));
        }
    }
    let missed: Vec<_> = wanted.difference(&found).collect();
    let more: Vec<_> = found.difference(&wanted).collect();
    assert!(
        missed.is_empty() && more.is_empty(),
        "not found: {missed:#?}\nfound and not expected: {more:#?}"
    );
    for (file, at) in none {
        assert!(
            !found.iter().any(|site| site.0 == file && site.1 == at),
            "{file}:{at} is a sure site"
        );
    }
    wanted.len()
}
