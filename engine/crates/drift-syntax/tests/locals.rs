//! A name is colored by where it was declared, where its pack says how
//! to tell (`queries/locals.scm`): a use of a parameter is a parameter,
//! whatever it is called, and the same name outside the function is
//! what it would have been anyway.
//!
//! A parameter has a role of its own. The names here are ones that, by
//! their spelling alone, would be something else (all capitals is a
//! constant), so that what is not the parameter shows as that.
//!
//! They need the packs' grammars built: `make grammars`.

mod common;

use common::{languages, role_at, spans_of};
use drift_rope::Rope;
use drift_syntax::{Role, Span, Syntax};

/// What the `nth` (from 0) `needle` in `source` is colored as. All of
/// it must be one color.
fn nth(spans: &[Span], source: &str, needle: &str, nth: usize) -> Role {
    let start = source
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("there are not {} of {needle:?}", nth + 1))
        .0;
    let role = role_at(spans, start);
    for offset in start..start + needle.len() {
        assert_eq!(role_at(spans, offset), role, "{needle:?} is not one color");
    }
    role
}

#[test]
fn a_parameter_used_in_a_function_inside_its_own_is_still_the_parameter() {
    let source = "\
def outer(LIMIT):
    def inner():
        return LIMIT
    return inner

def other():
    return LIMIT
";
    let spans = spans_of("python", source);
    assert_eq!(nth(&spans, source, "LIMIT", 0), Role::Parameter, "declared");
    assert_eq!(nth(&spans, source, "LIMIT", 1), Role::Parameter, "inner");
    assert_eq!(
        nth(&spans, source, "LIMIT", 2),
        Role::Constant,
        "in another function it is not the parameter"
    );
}

#[test]
fn every_kind_of_python_parameter_is_one() {
    let source = "\
def f(A_ONE, B_TWO: int, C_THREE=1, D_FOUR: int = 2, *E_FIVE, **F_SIX):
    return A_ONE, B_TWO, C_THREE, D_FOUR, E_FIVE, F_SIX

g = lambda G_SEVEN: G_SEVEN
";
    let spans = spans_of("python", source);
    for name in [
        "A_ONE", "B_TWO", "C_THREE", "D_FOUR", "E_FIVE", "F_SIX", "G_SEVEN",
    ] {
        assert_eq!(nth(&spans, source, name, 1), Role::Parameter, "{name}");
    }
}

#[test]
fn a_stretch_colored_alone_knows_a_parameter_declared_above_it() {
    let mut source = String::from("def long(LIMIT):\n");
    for line in 0..40 {
        source.push_str(&format!("    x{line} = {line}\n"));
    }
    source.push_str("    return LIMIT\n\nprint(LIMIT)\n");
    let mut languages = languages();
    let python = languages.get("python").expect("the python pack");
    let rope = Rope::from(source.as_str());
    let mut syntax = Syntax::new(python);
    assert!(syntax.parse(&rope));
    // Only the last lines, as a screen scrolled to the bottom asks.
    let from = source.find("    return LIMIT").unwrap();
    let spans = syntax.highlight(&rope, from..rope.len_bytes(), &mut languages);
    assert_eq!(nth(&spans, &source, "LIMIT", 1), Role::Parameter);
    assert_eq!(nth(&spans, &source, "LIMIT", 2), Role::Constant);
}

#[test]
fn a_javascript_parameter_is_known_by_its_uses_and_a_global_is_not() {
    let source = "\
const LIMIT = 3;
const f = (LIMIT) => LIMIT + 1;
function g({ a }, [LIMIT]) {
  if (a) {
    return LIMIT;
  }
}
console.log(LIMIT);
";
    let spans = spans_of("javascript", source);
    assert_eq!(nth(&spans, source, "LIMIT", 0), Role::Constant);
    assert_eq!(nth(&spans, source, "LIMIT", 2), Role::Parameter, "arrow");
    assert_eq!(
        nth(&spans, source, "LIMIT", 4),
        Role::Parameter,
        "in a block"
    );
    assert_eq!(nth(&spans, source, "LIMIT", 5), Role::Constant, "global");
}

#[test]
fn a_name_taken_for_a_builtin_is_not_one_where_it_is_a_parameter() {
    // `require` is the builtin only where it is not local.
    let source = "\
function load(require) {
  return require;
}
const fs = require;
";
    let spans = spans_of("javascript", source);
    assert_eq!(nth(&spans, source, "require", 1), Role::Parameter);
    assert_eq!(nth(&spans, source, "require", 2), Role::Function);
}

#[test]
fn typescript_and_tsx_parameters_are_known_by_their_uses() {
    let source = "\
function f(LIMIT: number, OTHER?: string): number {
  return LIMIT + (OTHER ? 1 : 0);
}
const n = LIMIT;
";
    for language in ["typescript", "tsx"] {
        let spans = spans_of(language, source);
        assert_eq!(
            nth(&spans, source, "LIMIT", 1),
            Role::Parameter,
            "{language}"
        );
        assert_eq!(
            nth(&spans, source, "OTHER", 1),
            Role::Parameter,
            "{language}"
        );
        assert_eq!(
            nth(&spans, source, "LIMIT", 2),
            Role::Constant,
            "{language}"
        );
    }
}

#[test]
fn a_rust_parameter_is_known_by_its_uses_in_its_function_and_closures() {
    let source = "\
fn f(LIMIT: u32) -> u32 {
    let g = |STEP: u32| LIMIT + STEP;
    g(LIMIT)
}

fn h() -> u32 {
    LIMIT + STEP
}
";
    let spans = spans_of("rust", source);
    assert_eq!(
        nth(&spans, source, "LIMIT", 1),
        Role::Parameter,
        "in a closure"
    );
    assert_eq!(
        nth(&spans, source, "STEP", 1),
        Role::Parameter,
        "closure's own"
    );
    assert_eq!(
        nth(&spans, source, "LIMIT", 2),
        Role::Parameter,
        "an argument"
    );
    assert_eq!(nth(&spans, source, "LIMIT", 3), Role::Constant, "elsewhere");
    assert_eq!(nth(&spans, source, "STEP", 2), Role::Constant, "elsewhere");
}
