# Language packs

A language is a folder under `packs/`, named for the language. Adding a
language is adding its folder; no Rust and no Swift changes. `make
grammars` builds its grammar, the tests find it, and the app carries it.

```
packs/python/
  language.toml        how to tell its files, how it comments, its grammar
  queries/
    highlights.scm     what each piece of text is
    injections.scm     where another language starts (optional)
    tags.scm           what a file defines (optional)
  tests/
    sample.py          a sample, named as such a file would be
    expect.txt         what a person would say its pieces are
    sample.snap        all of its colors, as last accepted
```

## language.toml

```toml
name = "python"          # the folder's name
title = "Python"         # what a person calls it

[detect]
extensions = ["py", "pyi"]
filenames = ["SConstruct"]            # whole names
prefixes = ["Dockerfile."]            # how a name can begin
interpreters = ["python", "python3"]  # what a #! line can run
modes = ["python"]                    # what a vim or emacs modeline says
first_line = ["<?xml"]                # how the text can begin

[comment]
line = "#"
block = ["/*", "*/"]

[indent]
after = [":"]            # a line ending in this indents the next

[grammar]
source = "https://github.com/tree-sitter/tree-sitter-python"
rev = "293fdc02038ee2bf0e2e206711b69c90ac0d413f"   # a whole commit id
path = ""                # where src/parser.c is, in a shared repository
symbol = "tree_sitter_python"         # this is the default
```

Only `name` is needed. A file is known by its whole name, then how its
name begins, then its extension, then how its text begins. A pack with
no grammar still names its files and comments; its text gets the colors
any text has. `hidden = true` is for a pack no file is by itself, which
another pack brings in.

`make grammars` fetches exactly `rev`, checks that is what it got, and
builds `src/parser.c` and `src/scanner.c`. The repository must carry
the generated parser; a C++ scanner is not built.

## Queries

A pack's queries are its own files of the usual names. To use others,
or another pack's, list them:

```toml
[queries]
highlights = ["javascript/highlights.scm", "highlights.scm"]
```

**Where two patterns take the same node, the later one wins**, and a
node inside another paints over it. So put what any identifier is
first and what a call or a definition makes of it after. Grammar
repositories differ on this: some order their queries the other way
round, and those need reordering here. The pack's tests say when.

Capture names become roles by the longest beginning drift knows:
`keyword.function` is a keyword, `string.escape` an escape. The roles
are in [theme.md](theme.md). A name drift knows no beginning of paints
nothing; `@none` clears what is under it.

An injection (`@injection.content`, with `@injection.language` or
`#set! injection.language`) is parsed in place and painted over what
the outer language made of it; where it paints nothing, the outer color
stays. The content's named children are left out of it unless the
pattern sets `injection.include-children`.

## Tests

`expect.txt` is written by hand, from the language and before looking
at what the queries do. One line each, `role: text`: the first `text`
in the sample is all of that role. `before{{text}}after` picks an
occurrence by what is around it. At least five must hold.

```
keyword: def
function: greet
string: """Says hello."""
function: static int {{greet}}(
```

`sample.snap` is every color in the sample. Make it, read it, and keep
it if it is right:

```bash
DRIFT_SNAPSHOTS=write make test
```

Queries copied from a grammar's repository keep that repository's
license; add the pack to `packs/NOTICE.md`.
