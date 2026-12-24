# Settings

Open **Settings**, choose a category and press **Apply** to save changes.
**Revert** discards pending edits. **Restore Defaults** resets the
selected category. Changes reach other windows and processes within a
second.

Use **Appearance** for persistent font and theme choices. The View menu
changes text size temporarily across the editor, sidebar, tabs and
status line. Reset Font Size or quit to restore `appearance.font_size`.
See [keys](keys.md) and [syntax colors](theme.md) for their own editors.

## The settings database

drift stores user overrides separately from the defaults it seeds on
startup. Updates replace defaults and preserve overrides.

| Platform | Database |
| --- | --- |
| macOS | `~/Library/Application Support/drift/drift.sqlite` |
| Linux | `$XDG_DATA_HOME/drift/drift.sqlite` or `~/.local/share/drift/drift.sqlite` |

Set `DRIFT_CONFIG_DIR` to put the database and imports in one custom
directory. Repository rules under `.drift/` stay in the project.
Export overrides as JSON with `drift ctl config.export`. See the
[config commands](commands.md#config) for loading and editing entries.

### Import TOML

Put `config.toml`, `keys.toml`, `theme.toml` or `themes/NAME.toml` in
`~/.config/drift/` (or `$XDG_CONFIG_HOME/drift/` when set). For example,
to turn on soft wrap, put this in `config.toml`.

```toml
[editor]
soft_wrap = true
```

drift renames imported files with an `.imported` suffix. To import a
revision, use the original filename again. Invalid entries appear in
the log and on standard error. Valid settings still apply. If the
database cannot open, drift logs the failure and reads the files
directly. Mac smoke tests and benchmarks also read files directly.

## Every setting

| Setting | Effect | Default |
|---|---|---|
| `ai.provider` | [Chat provider](chat.md#choosing-a-model) across windows. Use `"copilot"`, `"anthropic"`, `"openai"` or `"local"`. | `"copilot"` |
| `ai.local_port` | Loopback server port for Local only, a whole number from 1 to 65535. | `1234` |
| `updates.check` | Check for updates on startup and at the interval below. Manual checks remain available. | `true` |
| `languages.servers` | Start servers for open files. Disabling this stops running servers. Local definition and reference search remain available. | `true` |
| `languages.get_servers` | [Install supported servers](packs.md#servers-drift-gets-itself) when missing. Disable to show manual installation instructions. | `true` |
| `control.socket` | Enable [local control](extending.md#the-socket). Disabling this disconnects clients and removes their features. | `true` |
| `control.require_token` | Require [authentication](extending.md#permissions) on every connection. By default a local client without a token has full access. | `false` |
| `git.enabled` | Enable Git commands, status, change markers and views. Disabling closes Git views and stops repository queries. | `true` |
| `editor.soft_wrap` | Wrap long lines in new windows. View > Soft Wrap overrides one window. Restored windows retain their choice. | `false` |
| `updates.interval_minutes` | Minutes between automatic checks, 5 to 10080. | `60` |
| `appearance.theme_dark` | [Theme](#themes) in dark mode. An unknown name is logged and falls back to the other mode. | `"Drift Dark"` |
| `appearance.theme_light` | Theme in light mode. | `"Drift Dark"` |
| `appearance.font_family` | Font name or list in preference order, for all editor controls. Falls back to the system fixed-width font. | `"JetBrainsMono NF"` |
| `appearance.font_size` | Text size in points, 6 to 72. | `14` |
| `appearance.line_height` | Adjustment relative to the font line height, -50% to 300%. | `10` |
| `appearance.padding_x` | Left and right padding in points, 0 to 200. | `12` |
| `appearance.padding_y` | Top and bottom padding in points, 0 to 200. | `10` |
| `appearance.background_opacity` | Window opacity, 0 (transparent) to 1. | `0.92` |
| `appearance.cursor` | Cursor shape. Choose `"bar"`, `"block"`, `"underline"` or `"block_hollow"`. | `"bar"` |
| `appearance.unfocused_pane_opacity` | Inactive pane opacity, 0.15 to 1. | `0.7` |
| `appearance.divider_color` | Pane separator as `"#rrggbb"` or empty to follow the theme. | `""` |
| `flow.auto_look` | Repeat the last scan when files or rules change. Disable for manual refresh with Find Flows. | `true` |
| `flow.group_by` | Initial grouping by `"kind"`, `"sink"`, destination `"file"` or `"none"`. Group By overrides one window. | `"kind"` |

## Themes

drift comes with Drift Dark, Drift Light, Catppuccin Mocha, Catppuccin
Latte, Dracula, Gruvbox Dark, Gruvbox Light, Nord, One Dark, Tokyo
Night, and GitHub Light. To override a built-in theme, give yours
the same name. Import a file like this one.

```toml
# ~/.config/drift/themes/Mine.toml
background = "#101418"
foreground = "#d0d6de"
cursor = "#7aa2f7"
selection_background = "#2a3340"
selection_foreground = "#d0d6de"
palette = [
  "#1b2026", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
  "#5c6370", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#ffffff",
]
```

- `palette` is the sixteen colors source text is painted from
  ([theme.md](theme.md)): black, red, green, yellow, blue, magenta,
  cyan, white, and then the bright eight.
- What a theme leaves out is as it is in a plain theme of its kind.

## Language servers

Use the server name from the [language pack](packs.md#its-language-server).
In the database each server is one entry of kind `server` with its
`command` and `settings`. For example, import these settings to change
how clangd starts and enable strict checking in Pyright.

```toml
[servers.clangd]
command = ["clangd", "--offset-encoding=utf-8", "--background-index"]

[servers.pyright.settings.python.analysis]
typeCheckingMode = "strict"
```

- `command` overrides the pack's executable and arguments. Changing it
  restarts an active server with the same documents.
- For `settings`, drift merges pack defaults, user values and then
  `.drift/servers.toml` one key at a time. Use the same
  `[servers.<name>.settings]` layout in that file. A project's
  `command` is ignored with a status warning.
- Servers receive the merged table as `initializationOptions` and on
  changes via `workspace/didChangeConfiguration`. A `workspace/configuration`
  request receives the named section, such as `python.analysis`, or
  the whole table when no section is specified.

## A feature's settings

To override a feature's defaults, use its registered ID in `config.toml`.

```toml
[features.todo]
item = "Task"
mark_saved = false
```

In the settings database use kind `feature` and name `<feature>.<name>`
(for example, `todo.item`). See [feature registration and updates](extending.md#settings)
for validation and delivery.
