# Theme

drift takes its colors from the theme you pick (Settings > Appearance,
or `appearance.theme_dark` and `appearance.theme_light` in
[config.md](config.md), which also says how to write a theme of your
own): the foreground, the background, and the sixteen colors of the
palette. Source text is painted by role (a keyword, a string, a
comment), and each role takes one of those colors, so drift follows the
theme through light and dark with nothing to set.

To give a role another color, pick it in Settings > Syntax Colors. What
you pick is kept in drift's settings database with the rest of your
settings, on the Mac and on Linux ([config.md](config.md), The settings
database). A `theme.toml` put in drift's settings folder
(`~/.config/drift`) is still taken in, and renamed
`theme.toml.imported`; it is written like this:

```toml
[syntax]
keyword = "#ff79c6"     # a color
comment = 8             # one of the palette's sixteen, 0 to 15
string = "foreground"   # or "background"
```

- Every window takes a change in at once.
- A color you name stays that color when the theme changes; a palette
  number follows the theme.
- A mistake is reported in the system log (`make logs`) and on
  standard error, and changes nothing else.

A parameter is told from any other variable by its slant, not its
color: it is drawn in your font's italic, or in the font leaned over if
the font has none. Which roles are slanted is yours to say as well:

```toml
[italic]
parameter = false       # upright, like any other variable
comment = true          # and comments slanted
```

A parameter has the color `variable` has, also when you give
`variable` another, until you give `parameter` one of its own.

## Every role

| Role | What it is | Unless you give it another |
|---|---|---|
| `plain` | Text nothing claims | the foreground |
| `keyword` | `if`, `def`, `import` | 5, magenta |
| `string` | Text in quotes | 2, green |
| `number` | A number | 11, bright yellow |
| `comment` | A comment | 8, bright black |
| `function` | A function or method, defined or called | 4, blue |
| `type` | A type, a class, a module | 3, yellow |
| `constant` | `None`, `true`, `MAX_SIZE` | 11, bright yellow |
| `variable` | A name that is none of the above | the foreground |
| `operator` | `+`, `==`, `and` | 6, cyan |
| `punctuation` | Brackets, commas, semicolons | the foreground, a third of the way to the background |
| `property` | A field: `point.x`, a key in JSON | 12, bright blue |
| `tag` | A tag in markup | 1, red |
| `attribute` | An attribute in markup, a decorator | 3, yellow |
| `escape` | An escape in a string: `\n` | 6, cyan |
| `heading` | A heading in prose, bold | 4, blue |
| `link` | An address | 6, cyan |
| `emphasis` | Prose with emphasis, slanted | the foreground |
| `strong` | Prose with strong emphasis, bold | the foreground |
| `parameter` | A parameter, where it is declared and where it is used, slanted | what `variable` is |

A file in a language drift has no pack for is still painted: strings,
numbers, comments, and brackets, found a line at a time.
