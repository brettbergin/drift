//! What a piece of source text is, for coloring.

/// What a piece of source text is. The shell paints by these, and a
/// theme gives each one a color.
///
/// The numbers are part of the seam: the shell's `SyntaxRole`
/// (Sources/DriftCore/ThemeRoles.swift) lists the same roles in the same
/// order, and a test on each side holds the two lists together. Add a
/// role at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Role {
    /// Text nothing claims.
    Plain,
    /// `if`, `def`, `import`.
    Keyword,
    /// Text in quotes.
    String,
    /// A number.
    Number,
    /// A comment.
    Comment,
    /// A function or method, where it is defined and where it is called.
    Function,
    /// A type, a class, a module.
    Type,
    /// A constant: `None`, `true`, `MAX_SIZE`.
    Constant,
    /// A name that is none of the above.
    Variable,
    /// `+`, `==`, `and`.
    Operator,
    /// Brackets, commas, semicolons.
    Punctuation,
    /// A field of something: `point.x`, a key in JSON.
    Property,
    /// A tag in markup: `div`.
    Tag,
    /// An attribute in markup or a decorator's name.
    Attribute,
    /// An escape in a string: `\n`.
    Escape,
    /// A heading in prose.
    Heading,
    /// An address.
    Link,
    /// Prose with emphasis.
    Emphasis,
    /// Prose with strong emphasis.
    Strong,
    /// A parameter, where it is declared and where it is used.
    Parameter,
}

/// Capture names, and beginnings of capture names, that drift knows.
/// Sorted, for the lookup.
const CAPTURES: &[(&str, Role)] = &[
    ("attribute", Role::Attribute),
    ("boolean", Role::Constant),
    ("character", Role::String),
    ("class", Role::Type),
    ("comment", Role::Comment),
    ("conditional", Role::Keyword),
    ("constant", Role::Constant),
    ("constructor", Role::Type),
    ("define", Role::Keyword),
    ("delimiter", Role::Punctuation),
    ("escape", Role::Escape),
    ("exception", Role::Keyword),
    ("field", Role::Property),
    ("float", Role::Number),
    ("function", Role::Function),
    ("include", Role::Keyword),
    ("keyword", Role::Keyword),
    ("label", Role::Constant),
    ("markup.bold", Role::Strong),
    ("markup.heading", Role::Heading),
    ("markup.italic", Role::Emphasis),
    ("markup.link", Role::Link),
    ("markup.list", Role::Punctuation),
    ("markup.quote", Role::Comment),
    ("markup.raw", Role::String),
    ("markup.strong", Role::Strong),
    ("method", Role::Function),
    ("module", Role::Type),
    ("namespace", Role::Type),
    ("number", Role::Number),
    ("numeric", Role::Number),
    ("operator", Role::Operator),
    ("preproc", Role::Keyword),
    ("property", Role::Property),
    ("punctuation", Role::Punctuation),
    ("punctuation.special", Role::Operator),
    ("repeat", Role::Keyword),
    ("storageclass", Role::Keyword),
    ("string", Role::String),
    ("string.escape", Role::Escape),
    ("string.special.path", Role::Link),
    ("string.special.url", Role::Link),
    ("tag", Role::Tag),
    ("tag.attribute", Role::Attribute),
    ("text.emphasis", Role::Emphasis),
    ("text.literal", Role::String),
    ("text.reference", Role::Link),
    ("text.strong", Role::Strong),
    ("text.title", Role::Heading),
    ("text.uri", Role::Link),
    ("type", Role::Type),
    ("variable", Role::Variable),
    ("variable.member", Role::Property),
    ("variable.parameter", Role::Parameter),
];

impl Role {
    /// Every role, by number.
    pub const ALL: [Role; 20] = [
        Role::Plain,
        Role::Keyword,
        Role::String,
        Role::Number,
        Role::Comment,
        Role::Function,
        Role::Type,
        Role::Constant,
        Role::Variable,
        Role::Operator,
        Role::Punctuation,
        Role::Property,
        Role::Tag,
        Role::Attribute,
        Role::Escape,
        Role::Heading,
        Role::Link,
        Role::Emphasis,
        Role::Strong,
        Role::Parameter,
    ];

    /// The role's name, as a theme file writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Role::Plain => "plain",
            Role::Keyword => "keyword",
            Role::String => "string",
            Role::Number => "number",
            Role::Comment => "comment",
            Role::Function => "function",
            Role::Type => "type",
            Role::Constant => "constant",
            Role::Variable => "variable",
            Role::Operator => "operator",
            Role::Punctuation => "punctuation",
            Role::Property => "property",
            Role::Tag => "tag",
            Role::Attribute => "attribute",
            Role::Escape => "escape",
            Role::Heading => "heading",
            Role::Link => "link",
            Role::Emphasis => "emphasis",
            Role::Strong => "strong",
            Role::Parameter => "parameter",
        }
    }

    /// What a query's capture named `capture` is painted as: the role of
    /// the longest beginning of the name, up to a dot, that drift knows.
    /// `keyword.function` is a keyword and `string.escape` an escape. A
    /// name drift knows no beginning of is plain.
    #[must_use]
    pub fn for_capture(capture: &str) -> Role {
        let mut name = capture;
        loop {
            if let Ok(index) = CAPTURES.binary_search_by(|(known, _)| known.cmp(&name)) {
                return CAPTURES[index].1;
            }
            match name.rfind('.') {
                Some(dot) => name = &name[..dot],
                None => return Role::Plain,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CAPTURES;

    #[test]
    fn the_table_is_sorted_for_its_lookup() {
        for pair in CAPTURES.windows(2) {
            assert!(pair[0].0 < pair[1].0, "{} is out of place", pair[1].0);
        }
    }
}
