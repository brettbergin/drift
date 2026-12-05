//! What a query's capture names mean. Queries say `@keyword.function`
//! or `@string.special.url`; drift paints with a small set of roles, and
//! a name is the role of the longest beginning of it that drift knows.

use drift_syntax::Role;

#[test]
fn a_capture_is_the_role_of_its_longest_known_beginning() {
    let cases = [
        ("keyword", Role::Keyword),
        ("keyword.function", Role::Keyword),
        ("keyword.control.import", Role::Keyword),
        ("string", Role::String),
        ("string.special", Role::String),
        ("string.escape", Role::Escape),
        ("escape", Role::Escape),
        ("string.special.url", Role::Link),
        ("number", Role::Number),
        ("float", Role::Number),
        ("comment", Role::Comment),
        ("comment.documentation", Role::Comment),
        ("function", Role::Function),
        ("function.builtin", Role::Function),
        ("function.method.call", Role::Function),
        ("method", Role::Function),
        ("constructor", Role::Type),
        ("type", Role::Type),
        ("type.builtin", Role::Type),
        ("module", Role::Type),
        ("namespace", Role::Type),
        ("constant", Role::Constant),
        ("constant.builtin", Role::Constant),
        ("boolean", Role::Constant),
        ("variable", Role::Variable),
        ("variable.parameter", Role::Parameter),
        ("variable.parameter.builtin", Role::Parameter),
        ("variable.builtin", Role::Variable),
        ("variable.member", Role::Property),
        ("property", Role::Property),
        ("field", Role::Property),
        ("operator", Role::Operator),
        ("punctuation", Role::Punctuation),
        ("punctuation.bracket", Role::Punctuation),
        ("punctuation.delimiter", Role::Punctuation),
        ("punctuation.special", Role::Operator),
        ("tag", Role::Tag),
        ("tag.builtin", Role::Tag),
        ("attribute", Role::Attribute),
        ("label", Role::Constant),
        ("text.title", Role::Heading),
        ("markup.heading", Role::Heading),
        ("markup.heading.1", Role::Heading),
        ("text.uri", Role::Link),
        ("markup.link.url", Role::Link),
        ("text.emphasis", Role::Emphasis),
        ("markup.italic", Role::Emphasis),
        ("text.strong", Role::Strong),
        ("markup.bold", Role::Strong),
        ("text.literal", Role::String),
        ("markup.raw", Role::String),
        ("markup.quote", Role::Comment),
        ("markup.list", Role::Punctuation),
    ];
    for (capture, role) in cases {
        assert_eq!(Role::for_capture(capture), role, "{capture}");
    }
}

#[test]
fn a_capture_drift_does_not_know_is_plain() {
    for capture in [
        "",
        "nonsense",
        "none",
        "embedded",
        "spell",
        "_internal",
        "conceal.x",
    ] {
        assert_eq!(Role::for_capture(capture), Role::Plain, "{capture}");
    }
}

#[test]
fn roles_keep_their_numbers_and_names() {
    // The shell paints by number. This list is the one in
    // Sources/DriftCore/ThemeRoles.swift, in the same order.
    let names: Vec<&str> = Role::ALL.iter().map(|role| role.name()).collect();
    assert_eq!(
        names,
        vec![
            "plain",
            "keyword",
            "string",
            "number",
            "comment",
            "function",
            "type",
            "constant",
            "variable",
            "operator",
            "punctuation",
            "property",
            "tag",
            "attribute",
            "escape",
            "heading",
            "link",
            "emphasis",
            "strong",
            "parameter",
        ]
    );
    for (number, role) in Role::ALL.iter().enumerate() {
        assert_eq!(*role as usize, number);
    }
}
