//! A bracket's partner. With a tree, the partner is the token beside it
//! in the same node, so a bracket in a string is never the partner of
//! one in code; inside a string, a comment, or prose, brackets pair by
//! counting within that piece of text. Text in no language pairs by
//! counting too, leaving out what any text's colors call a string or a
//! comment.
//!
//! In these, `~` is written just before the bracket asked about and `!`
//! just before the one expected back; with no `!`, none is expected.
//!
//! The tree's half needs the packs' grammars built: `make grammars`.

mod common;

use common::languages;
use drift_rope::Rope;
use drift_syntax::{Syntax, generic};

/// `marked` without its marks, where the bracket asked about is, and
/// the pair expected: the opening one's place and the closing one's.
fn unmark(marked: &str) -> (String, usize, Option<(usize, usize)>) {
    let mut source = String::new();
    let (mut asked, mut partner) = (None, None);
    for character in marked.chars() {
        match character {
            '~' => asked = Some(source.len()),
            '!' => partner = Some(source.len()),
            other => source.push(other),
        }
    }
    let asked = asked.expect("a ~ before the bracket asked about");
    let pair = partner.map(|partner| (asked.min(partner), asked.max(partner)));
    (source, asked, pair)
}

/// Holds that in `language`, the bracket after `~` has the partner after
/// `!`, or none.
fn pairs(language: &str, marked: &str) {
    let (source, asked, expected) = unmark(marked);
    let mut languages = languages();
    let loaded = languages
        .get(language)
        .unwrap_or_else(|| panic!("the {language} pack does not load"));
    let rope = Rope::from(source.as_str());
    let mut syntax = Syntax::new(loaded);
    assert!(syntax.parse(&rope));
    assert_eq!(
        syntax.bracket_pair(&rope, asked),
        expected,
        "{language}: {marked}"
    );
}

/// The same for text in no language.
fn pairs_in_any_text(marked: &str) {
    let (source, asked, expected) = unmark(marked);
    let rope = Rope::from(source.as_str());
    assert_eq!(generic::bracket_pair(&rope, asked), expected, "{marked}");
}

#[test]
fn a_bracket_s_partner_is_the_one_that_closes_it() {
    pairs("python", "f~(a, [b], {c: d}!)\n");
    pairs("python", "f(a, ~[b!], {c: d})\n");
    pairs("python", "f(a, [b], ~{c: d!})\n");
    pairs("json", "~{\"a\": [1, 2]!}\n");
    pairs("rust", "fn main() ~{\n    let x = [1, 2];\n!}\n");
}

#[test]
fn a_closing_bracket_s_partner_is_the_one_that_opened_it() {
    pairs("python", "f!(a, [b], {c: d}~)\n");
    pairs("python", "f(a, ![b~], {c: d})\n");
    pairs("rust", "fn main() !{\n    let x = [1, 2];\n~}\n");
}

#[test]
fn brackets_of_the_same_kind_nest() {
    pairs("python", "f~((a), (b)!)\n");
    pairs("python", "f(~(a!), (b))\n");
    pairs("python", "f((a), !(b~))\n");
    pairs("javascript", "if (a) ~{ if (b) { c(); } !}\n");
}

#[test]
fn a_bracket_in_a_string_is_not_the_partner_of_one_in_code() {
    pairs("python", "f~(\"(\", \")\"!)\n");
    pairs("python", "f!(\"(\", \")\"~)\n");
    pairs("javascript", "call~(')', \"((\"!);\n");
    pairs("python", "f~(a!)  # )\n");
}

#[test]
fn inside_a_string_or_a_comment_brackets_pair_within_it() {
    pairs("python", "x = \"a ~(b!) c\"\n");
    pairs("python", "x = \"a !(b~) c\"\n");
    pairs("python", "# see ~(this [one]!)\nx = 1\n");
    // Not across two strings.
    pairs("python", "x = \"a ~( b\"; y = \")\"\n");
}

#[test]
fn prose_pairs_within_its_paragraph() {
    pairs("markdown", "Some ~(prose [with] more!) here.\n");
    pairs("markdown", "One ~( here.\n\nAnother ) there.\n");
}

#[test]
fn a_bracket_with_no_partner_has_none() {
    pairs("python", "f~(a\n");
    pairs("python", "x = a~)\n");
    pairs("json", "~[1, 2\n");
}

#[test]
fn what_is_not_a_bracket_has_no_partner() {
    pairs("python", "~x = (1)\n");
    pairs("rust", "let v: Vec~<u8> = Vec::new();\n");
    pairs("python", "x = (1)~\n");
}

#[test]
fn an_opening_token_that_ends_in_a_bracket_pairs_too() {
    // A template's `${` is one token.
    pairs("javascript", "const s = `a $~{x!} b`;\n");
    pairs("javascript", "const s = `a $!{x~} b`;\n");
    pairs("bash", "echo $~(ls -l!)\n");
}

#[test]
fn before_the_first_parse_nothing_pairs() {
    let mut languages = languages();
    let syntax = Syntax::new(languages.get("python").unwrap());
    assert_eq!(syntax.bracket_pair(&Rope::from("f(a)\n"), 1), None);
}

// MARK: Text in no language

#[test]
fn any_text_pairs_by_counting() {
    pairs_in_any_text("call~(a, [b]!)\n");
    pairs_in_any_text("call!(a, [b]~)\n");
    pairs_in_any_text("call(a, ~[b!])\n");
    pairs_in_any_text("f~(\n  a,\n  (b)\n!)\n");
    pairs_in_any_text("f!(\n  a,\n  (b)\n~)\n");
    pairs_in_any_text("{ a: ~{ b: {} !} }\n");
}

#[test]
fn any_text_leaves_out_brackets_in_quotes_and_comments() {
    pairs_in_any_text("f~(\"(\", \")\"!)\n");
    pairs_in_any_text("f!(\"(\", \")\"~)\n");
    pairs_in_any_text("f~(a,  # not this )\n  b!)\n");
}

#[test]
fn in_any_text_a_bracket_in_quotes_pairs_within_them() {
    pairs_in_any_text("x = \"a ~(b!) c\"\n");
    pairs_in_any_text("x = \"a ~( b\" + \")\"\n");
}

#[test]
fn any_text_with_no_partner_has_none() {
    pairs_in_any_text("f~(a\n");
    pairs_in_any_text("a~)\n");
    pairs_in_any_text("~x(1)\n");
    pairs_in_any_text("f~(a]\n");
}

#[test]
fn any_text_gives_up_on_a_partner_too_far_away() {
    let near = format!("~({}!)\n", "word \n".repeat(1000));
    pairs_in_any_text(&near);
    let filler = "word \n".repeat(generic::BRACKET_SCAN_BYTES / 6 + 10);
    pairs_in_any_text(&format!("~({filler})\n"));
    pairs_in_any_text(&format!("({filler}~)\n"));
}
