//! Searching a folder's files for text. A search runs on threads of its
//! own and is asked, as it goes, for what it has found since the last
//! time it was asked. What it finds comes in the order of the files and
//! then of their lines, whichever thread found it, so that a list of
//! results does not jump about; and every file git would leave out is
//! left out.

mod common;

use std::collections::HashMap;

use common::Tree;
use drift_workspace::{FileHits, Hit, Query, Workspace};

fn literal(pattern: &str) -> Query {
    Query {
        pattern: pattern.to_string(),
        case_sensitive: true,
        ..Query::default()
    }
}

/// Everything `query` finds in `workspace`, once it is done.
fn found(workspace: &Workspace, query: Query) -> Vec<FileHits> {
    workspace.wait_indexed();
    let search = workspace.search(query).expect("the search starts");
    search.wait();
    let progress = search.poll(0);
    assert!(progress.done);
    progress.files
}

/// What was found, as `path:line:column:length` for each hit (lines
/// counted from 1, as a person reads them).
fn places(files: &[FileHits]) -> Vec<String> {
    files
        .iter()
        .flat_map(|file| {
            file.hits.iter().map(move |hit| {
                format!(
                    "{}:{}:{}:{}",
                    file.path,
                    hit.line + 1,
                    hit.column,
                    hit.length
                )
            })
        })
        .collect()
}

fn sample() -> Tree {
    Tree::new(&[
        (".gitignore", "build/\n"),
        ("build/out.txt", "needle in what git ignores\n"),
        (
            "a.txt",
            "first needle\nnothing here\nNeedle again, and a needle\n",
        ),
        ("src/b.rs", "fn needle() {}\n\n// needles\n"),
        ("c.txt", "no match at all\n"),
    ])
}

#[test]
fn text_is_found_with_its_line_and_where_on_the_line() {
    let tree = sample();
    let hits = found(&tree.open(), literal("needle"));
    assert_eq!(
        places(&hits),
        vec![
            "a.txt:1:6:6",
            "a.txt:3:20:6",
            "src/b.rs:1:3:6",
            "src/b.rs:3:3:6",
        ]
    );
    // Each hit carries its line, to show.
    assert_eq!(hits[0].hits[0].text, "first needle");
    assert_eq!(hits[0].hits[1].text, "Needle again, and a needle");
    assert_eq!(hits[0].hits[1].text_column, 20);
}

#[test]
fn what_git_ignores_is_not_searched() {
    let tree = sample();
    let hits = found(&tree.open(), literal("needle"));
    assert!(hits.iter().all(|file| !file.path.starts_with("build/")));
}

#[test]
fn case_can_be_left_out_of_it() {
    let tree = sample();
    let query = Query {
        pattern: "NEEDLE".to_string(),
        ..Query::default()
    };
    assert_eq!(
        places(&found(&tree.open(), query)),
        vec![
            "a.txt:1:6:6",
            "a.txt:3:0:6",
            "a.txt:3:20:6",
            "src/b.rs:1:3:6",
            "src/b.rs:3:3:6",
        ]
    );
}

#[test]
fn a_whole_word_is_not_part_of_a_longer_one() {
    let tree = sample();
    let query = Query {
        whole_word: true,
        ..literal("needle")
    };
    assert_eq!(
        places(&found(&tree.open(), query)),
        vec!["a.txt:1:6:6", "a.txt:3:20:6", "src/b.rs:1:3:6"],
        "not the needles of the comment"
    );
    // A pattern that does not start or end with a letter is whole
    // wherever it is.
    let tree = Tree::new(&[("a.txt", "a->b a ->b\n")]);
    let query = Query {
        whole_word: true,
        ..literal("->")
    };
    assert_eq!(
        places(&found(&tree.open(), query)),
        vec!["a.txt:1:1:2", "a.txt:1:7:2"]
    );
}

#[test]
fn a_pattern_can_be_a_regular_expression() {
    let tree = Tree::new(&[(
        "a.py",
        "def one(x):\n    return x\n\ndef  two(y, z):\n    pass\nundefined = 1\n",
    )]);
    let query = Query {
        regex: true,
        ..literal(r"^def\s+(\w+)\(")
    };
    let hits = found(&tree.open(), query);
    assert_eq!(places(&hits), vec!["a.py:1:0:8", "a.py:4:0:9"]);
}

#[test]
fn a_match_does_not_run_into_the_next_line_unless_it_says_where_the_line_ends() {
    let tree = Tree::new(&[("a.txt", "foo  \nbar\nfoo bar\n")]);
    // `\s*` would take the line ending and the spaces of the next line
    // with it if it were allowed to.
    let query = Query {
        regex: true,
        ..literal(r"foo\s*")
    };
    assert_eq!(
        places(&found(&tree.open(), query)),
        vec!["a.txt:1:0:5", "a.txt:3:0:4"]
    );
    // And what could only match across lines does not match.
    let query = Query {
        regex: true,
        ..literal(r"foo\s+bar")
    };
    assert_eq!(places(&found(&tree.open(), query)), vec!["a.txt:3:0:7"]);
}

#[test]
fn a_match_that_says_where_a_line_ends_runs_on_into_the_next() {
    let tree = Tree::new(&[("a.rs", "start one\ntwo end\none\nthree\n")]);
    let query = Query {
        regex: true,
        ..literal(r"one\ntwo")
    };
    let hits = found(&tree.open(), query);
    // A hit is on the line it starts on, as much of it as is there.
    assert_eq!(places(&hits), vec!["a.rs:1:6:3"]);
    let hit = &hits[0].hits[0];
    assert_eq!(hit.text, "start one");
    assert_eq!(hit.end, Some((1, 3)), "and it says where it ends");
    // Plain text with a line's end in it, pasted in, does the same,
    // whatever its case.
    let pasted = Query {
        case_sensitive: false,
        ..literal("ONE\nTWO")
    };
    let hits = found(&tree.open(), pasted);
    assert_eq!(places(&hits), vec!["a.rs:1:6:3"]);
    assert_eq!(hits[0].hits[0].end, Some((1, 3)));
    // A hit on one line has no end of its own to say.
    let hits = found(&tree.open(), literal("three"));
    assert_eq!(hits[0].hits[0].end, None);
}

#[test]
fn a_line_end_in_the_pattern_is_either_kind_of_line_end_in_a_file() {
    let tree = Tree::new(&[
        ("unix.txt", "one\ntwo\n"),
        ("windows.txt", "one\r\ntwo\r\n"),
    ]);
    // Typed or pasted as text: a file with Windows line endings matches
    // as well, and the match on its first line stops before the `\r`.
    for query in [
        literal("one\ntwo"),
        Query {
            case_sensitive: false,
            ..literal("ONE\nTWO")
        },
        Query {
            regex: true,
            ..literal(r"one\ntwo")
        },
        Query {
            regex: true,
            ..literal(r"one\n+two")
        },
    ] {
        let hits = found(&tree.open(), query);
        assert_eq!(places(&hits), vec!["unix.txt:1:0:3", "windows.txt:1:0:3"]);
        assert_eq!(hits[1].hits[0].end, Some((1, 3)));
    }
    // In a class, `\n` still is one character: a `\r` before it is
    // taken too, and nothing else is.
    let query = Query {
        regex: true,
        ..literal(r"one[\n]+two")
    };
    assert_eq!(places(&found(&tree.open(), query)).len(), 2);
    let query = Query {
        regex: true,
        ..literal(r"one[\n]?x")
    };
    assert!(found(&tree.open(), query).is_empty());
}

#[test]
fn places_are_counted_in_utf16_units() {
    // An e with an acute is two bytes and one unit; the clef is four
    // bytes and two units.
    let tree = Tree::new(&[("a.txt", "caf\u{e9} \u{1d11e} needle \u{e9}\n")]);
    let hits = found(&tree.open(), literal("needle"));
    assert_eq!(places(&hits), vec!["a.txt:1:8:6"]);
    let hits = found(&tree.open(), literal("\u{1d11e} n"));
    assert_eq!(places(&hits), vec!["a.txt:1:5:4"]);
}

#[test]
fn only_the_files_asked_for_are_searched() {
    let tree = Tree::new(&[
        ("src/a.rs", "needle\n"),
        ("src/b.py", "needle\n"),
        ("docs/c.md", "needle\n"),
        ("tests/d.rs", "needle\n"),
    ]);
    let workspace = tree.open();
    let only = |include: &[&str], exclude: &[&str]| {
        let query = Query {
            include: include.iter().map(|glob| (*glob).to_string()).collect(),
            exclude: exclude.iter().map(|glob| (*glob).to_string()).collect(),
            ..literal("needle")
        };
        found(&workspace, query)
            .into_iter()
            .map(|file| file.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(only(&["*.rs"], &[]), vec!["src/a.rs", "tests/d.rs"]);
    assert_eq!(only(&["src/**"], &[]), vec!["src/a.rs", "src/b.py"]);
    assert_eq!(
        only(&["*.rs", "*.md"], &["tests/**"]),
        vec!["docs/c.md", "src/a.rs"]
    );
    assert_eq!(only(&[], &["*.rs"]), vec!["docs/c.md", "src/b.py"]);
}

#[test]
fn what_is_not_text_is_not_searched() {
    let tree = Tree::new(&[("a.txt", "needle\n")]);
    std::fs::write(tree.path().join("image.bin"), b"\x89PNG\0\0needle\0").unwrap();
    // Bytes that are not UTF-8 but are text all the same (Latin-1).
    std::fs::write(tree.path().join("latin.txt"), b"caf\xe9 needle\n").unwrap();
    let hits = found(&tree.open(), literal("needle"));
    assert_eq!(places(&hits), vec!["a.txt:1:0:6", "latin.txt:1:5:6"]);
    assert_eq!(hits[1].hits[0].text, "café needle");
    let accented = found(&tree.open(), literal("café"));
    assert_eq!(places(&accented), vec!["latin.txt:1:0:4"]);
}

#[test]
fn a_long_line_is_shown_around_its_match() {
    let line = format!("{}needle{}", "x".repeat(5000), "y".repeat(5000));
    let tree = Tree::new(&[("min.js", &line)]);
    let hits = found(&tree.open(), literal("needle"));
    let hit = &hits[0].hits[0];
    assert_eq!(hit.column, 5000, "where it is on the whole line");
    assert!(hit.text.len() < 400, "{} bytes of the line", hit.text.len());
    let shown: Vec<u16> = hit.text.encode_utf16().collect();
    let at = hit.text_column;
    assert_eq!(
        String::from_utf16_lossy(&shown[at..at + hit.length]),
        "needle",
        "and where it is in what is shown"
    );
}

#[test]
fn a_replacement_is_shown_for_each_match_before_anything_is_written() {
    let tree = Tree::new(&[("a.py", "name = get_name(user)\nget_id(user)\n")]);
    let query = Query {
        regex: true,
        replacement: Some("fetch_$1".to_string()),
        ..literal(r"get_(\w+)")
    };
    let hits = found(&tree.open(), query);
    let replaced: Vec<Option<&str>> = hits[0]
        .hits
        .iter()
        .map(|hit| hit.replaced.as_deref())
        .collect();
    assert_eq!(replaced, vec![Some("fetch_name"), Some("fetch_id")]);
    // Plain text is put in as it is: a dollar is a dollar.
    let query = Query {
        replacement: Some("$1 user".to_string()),
        ..literal("user")
    };
    let hits = found(&tree.open(), query);
    assert_eq!(hits[0].hits[0].replaced.as_deref(), Some("$1 user"));
    assert_eq!(
        std::fs::read_to_string(tree.path().join("a.py")).unwrap(),
        "name = get_name(user)\nget_id(user)\n",
        "nothing was written"
    );
}

#[test]
fn text_that_has_not_been_saved_is_searched_as_it_is_now() {
    let tree = Tree::new(&[("a.txt", "old needle\n"), ("b.txt", "needle\n")]);
    let workspace = tree.open();
    let query = Query {
        unsaved: HashMap::from([("a.txt".to_string(), "new text\nand a needle\n".to_string())]),
        ..literal("needle")
    };
    assert_eq!(
        places(&found(&workspace, query)),
        vec!["a.txt:2:6:6", "b.txt:1:0:6"]
    );
}

#[test]
fn a_pattern_that_cannot_be_read_is_refused_with_the_reason() {
    let tree = sample();
    let workspace = tree.open();
    let query = Query {
        regex: true,
        ..literal("(unclosed")
    };
    let refused = workspace.search(query).err().expect("no search starts");
    assert!(refused.contains("unclosed"), "{refused}");
    assert!(
        workspace.search(literal("")).is_err(),
        "nothing to look for"
    );
    let query = Query {
        include: vec!["[".to_string()],
        ..literal("needle")
    };
    assert!(workspace.search(query).is_err(), "a glob that is not one");
}

#[test]
fn a_search_says_how_far_it_got_and_hands_over_only_what_is_new() {
    let files: Vec<(String, String)> = (0..300)
        .map(|n| (format!("f{n:03}.txt"), format!("needle {n}\n")))
        .collect();
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let tree = Tree::new(&borrowed);
    let workspace = tree.open();
    workspace.wait_indexed();
    let search = workspace.search(literal("needle")).unwrap();
    search.wait();
    let all = search.poll(0);
    assert!(all.done);
    assert_eq!(all.files.len(), 300);
    assert_eq!(all.matches, 300);
    assert_eq!(all.matched_files, 300);
    assert_eq!(all.searched_files, 300);
    assert!(!all.truncated);
    // In the order of the files, whichever thread found what.
    let paths: Vec<&str> = all.files.iter().map(|file| file.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort_unstable();
    assert_eq!(paths, sorted);
    // Asked again from where it had got to: nothing new.
    assert!(search.poll(300).files.is_empty());
    assert_eq!(search.poll(290).files.len(), 10);
    assert_eq!(search.poll(290).files[0].path, "f290.txt");
}

#[test]
fn a_search_stops_at_a_limit_and_says_so() {
    let text = "needle\n".repeat(1000);
    let tree = Tree::new(&[("a.txt", &text), ("b.txt", &text), ("c.txt", &text)]);
    let query = Query {
        limit: 1500,
        ..literal("needle")
    };
    let workspace = tree.open();
    workspace.wait_indexed();
    let search = workspace.search(query).unwrap();
    search.wait();
    let progress = search.poll(0);
    assert!(progress.truncated);
    assert_eq!(progress.matches, 1500);
    let listed: usize = progress.files.iter().map(|file| file.hits.len()).sum();
    assert_eq!(listed, 1500);
}

#[test]
fn a_search_that_is_called_off_ends() {
    let text = "needle\n".repeat(2000);
    let files: Vec<(String, String)> = (0..200)
        .map(|n| (format!("f{n:03}.txt"), text.clone()))
        .collect();
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let tree = Tree::new(&borrowed);
    let workspace = tree.open();
    workspace.wait_indexed();
    let search = workspace.search(literal("needle")).unwrap();
    search.cancel();
    search.wait();
    let progress = search.poll(0);
    assert!(progress.done, "a search that was called off is over");
    assert!(progress.cancelled);
}

#[test]
fn hits_know_nothing_they_were_not_asked_for() {
    let tree = sample();
    let hits = found(&tree.open(), literal("needle"));
    let hit: &Hit = &hits[0].hits[0];
    assert_eq!(hit.replaced, None, "no replacement was asked for");
}

// MARK: Windows line endings and a byte order mark

/// What `query` would make of each match, as a search shows it.
fn previews(files: &[FileHits]) -> Vec<String> {
    files
        .iter()
        .flat_map(|file| file.hits.iter())
        .map(|hit| hit.replaced.clone().expect("a replacement was asked for"))
        .collect()
}

fn pattern(pattern: &str, with: &str) -> Query {
    Query {
        regex: true,
        replacement: Some(with.to_string()),
        ..literal(pattern)
    }
}

#[test]
fn the_end_of_a_line_is_before_a_windows_line_end() {
    let tree = Tree::new(&[
        ("unix.txt", "test\ntest\n"),
        ("windows.txt", "test\r\ntest\r\n"),
    ]);
    let hits = found(&tree.open(), pattern("test$", "ok"));
    assert_eq!(
        places(&hits),
        vec![
            "unix.txt:1:0:4",
            "unix.txt:2:0:4",
            "windows.txt:1:0:4",
            "windows.txt:2:0:4"
        ]
    );
    assert_eq!(previews(&hits), vec!["ok"; 4]);
    // A dot stops where the line is seen to stop.
    let tree = Tree::new(&[("windows.txt", "aa\r\nbb\r\n")]);
    let hits = found(&tree.open(), pattern("(.+)$", "<$1>"));
    assert_eq!(
        places(&hits),
        vec!["windows.txt:1:0:2", "windows.txt:2:0:2"]
    );
    assert_eq!(previews(&hits), vec!["<aa>", "<bb>"]);
    assert_eq!(hits[0].hits[0].text, "aa");
}

#[test]
fn the_start_of_a_file_is_after_its_byte_order_mark() {
    let tree = Tree::new(&[
        ("marked.txt", "\u{feff}abc abc\nabc\n"),
        ("plain.txt", "abc abc\nabc\n"),
    ]);
    let hits = found(&tree.open(), pattern("^abc", "x"));
    assert_eq!(
        places(&hits),
        vec![
            "marked.txt:1:0:3",
            "marked.txt:2:0:3",
            "plain.txt:1:0:3",
            "plain.txt:2:0:3"
        ]
    );
    assert_eq!(previews(&hits), vec!["x"; 4]);
    // The mark is not part of the line shown, or of where on it a
    // match is.
    assert_eq!(hits[0].hits[0].text, "abc abc");
    assert_eq!(hits[0].hits[0].text_column, 0);
    let hits = found(&tree.open(), literal("abc"));
    assert_eq!(
        places(&hits)[..3],
        ["marked.txt:1:0:3", "marked.txt:1:4:3", "marked.txt:2:0:3"]
    );
}

#[test]
fn a_line_end_in_a_class_is_found_once_for_each_line_end() {
    let tree = Tree::new(&[
        ("both.txt", "aa\r\nbb\ncc\n"),
        ("unix.txt", "aa\nbb\n"),
        ("windows.txt", "aa\r\nbb\r\n"),
    ]);
    for class in [r"[\n]", r"\n", r"[\n\t]"] {
        let hits = found(&tree.open(), pattern(class, "|"));
        assert_eq!(
            places(&hits),
            vec![
                "both.txt:1:2:0",
                "both.txt:2:2:0",
                "both.txt:3:2:0",
                "unix.txt:1:2:0",
                "unix.txt:2:2:0",
                "windows.txt:1:2:0",
                "windows.txt:2:2:0"
            ],
            "{class}"
        );
        assert_eq!(previews(&hits), vec!["|"; 7]);
    }
    // One that leaves a line end out takes no half of one either.
    let hits = found(&tree.open(), pattern(r"[^\n]+", "|"));
    assert_eq!(
        places(&hits),
        vec![
            "both.txt:1:0:2",
            "both.txt:2:0:2",
            "both.txt:3:0:2",
            "unix.txt:1:0:2",
            "unix.txt:2:0:2",
            "windows.txt:1:0:2",
            "windows.txt:2:0:2"
        ]
    );
}

#[test]
fn a_preview_across_lines_is_what_the_replace_writes_but_for_the_kind_of_line_end() {
    let tree = Tree::new(&[("windows.txt", "aaa\r\nbbb\r\n")]);
    let hits = found(&tree.open(), pattern(r"(\w+)\n(\w+)", "$2\n$1"));
    assert_eq!(places(&hits), vec!["windows.txt:1:0:3"]);
    assert_eq!(hits[0].hits[0].end, Some((1, 3)));
    assert_eq!(previews(&hits), vec!["bbb\naaa"]);
}

#[test]
fn an_unmatched_file_replaced_with_the_same_timestamp_can_now_match() {
    let tree = Tree::new(&[("a", "old")]);
    let ws = tree.open();
    ws.wait_indexed();
    let search = ws.search(literal("new")).unwrap();
    search.wait();
    let path = tree.path().join("a");
    let when = std::fs::metadata(&path).unwrap().modified().unwrap();
    tree.write("b", "new");
    let b = tree.path().join("b");
    std::fs::File::options()
        .write(true)
        .open(&b)
        .unwrap()
        .set_modified(when)
        .unwrap();
    std::fs::rename(&b, &path).unwrap();
    assert_eq!(search.unmatched_changed(&HashMap::new()), ["a"]);
}

#[test]
fn utf16_search_decodes_both_orders_before_testing_for_binary_data() {
    let tree = Tree::new(&[("be", ""), ("le", "")]);
    std::fs::write(tree.path().join("le"), b"\xff\xfeaabb").unwrap();
    std::fs::write(tree.path().join("be"), b"\xfe\xff\0xaa").unwrap();
    let ws = tree.open();
    assert!(found(&ws, literal("aa")).is_empty());
    assert_eq!(
        places(&found(&ws, literal("慡"))),
        vec!["be:1:1:1", "le:1:0:1"]
    );
}

#[test]
fn repeated_unicode_prefixes_keep_utf16_columns_excerpts_and_exclusions() {
    let input = "🙂éx".repeat(2000);
    let tree = Tree::new(&[("wide.txt", &input)]);
    let ws = tree.open();
    let hits = found(&ws, literal("x"));
    assert_eq!(hits[0].hits.len(), 2000);
    for (i, hit) in hits[0].hits.iter().enumerate() {
        assert_eq!(hit.column, 4 * i + 3);
        assert_eq!(
            hit.text.encode_utf16().nth(hit.text_column),
            Some(u16::from(b'x'))
        );
        assert!(!hit.text.contains('\u{fffd}'));
    }
    let q = Query {
        replacement: Some("y".into()),
        left_out: HashMap::from([("wide.txt".into(), Some(vec![(0, 7999), (0, 3)]))]),
        ..literal("x")
    };
    let result = ws
        .replace(q, None, &std::collections::HashSet::new())
        .unwrap();
    assert_eq!(result.replacements, 1998);
    assert_eq!(
        std::fs::read_to_string(tree.path().join("wide.txt")).unwrap(),
        format!("🙂éx{}🙂éx", "🙂éy".repeat(1998))
    );
}
