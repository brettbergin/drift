# Syntax colors

Choose a [theme](config.md#themes) in **Settings > Appearance**.
Override individual roles in **Settings > Syntax Colors** or
[import](config.md#import-toml) a `theme.toml` file. Palette indices
follow the active theme. Hex colors stay fixed.

```toml
[syntax]
keyword = "#ff79c6"     # a color
comment = 8             # one of the palette's sixteen, 0 to 15
string = "foreground"   # or "background"
```

Parameters inherit the variable color unless overridden. By default
they use italics, synthesized when the font has no italic face.
Use the same file to change which roles are italic.

```toml
[italic]
parameter = false       # upright, like any other variable
comment = true          # and comments slanted
```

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
