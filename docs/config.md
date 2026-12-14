# Settings

What you set in drift is kept in drift's settings database, on the Mac
and on Linux, apart from what drift comes with (see The settings
database, below). It is set in drift's Settings window: drift >
Settings... (Cmd+,), or File > Settings.... Pick a kind of setting in
its side, change what is on the right, and press Apply: nothing takes
effect until you do. Revert drops what you have not applied, and
Restore Defaults puts the kind you are looking at back to how drift
comes.

This page names each setting as `config.toml` does, which is still a
way to hand drift settings: put one in drift's settings folder,
`~/.config/drift` (`$XDG_CONFIG_HOME/drift` when that is set, and the
folder `DRIFT_CONFIG_DIR` names outright), and drift takes it into the
database and renames it `config.toml.imported`. A setting you have not
set has the value in the table below.

```toml
[editor]
soft_wrap = true
```

- A setting you change takes effect at once, in every open window, and
  in every drift that is running within a second.
- A mistake is reported in the system log (`make logs`) and on
  standard error, and changes nothing else: the other settings still
  apply.
- The look (theme, font, padding, cursor) is the `appearance` table.
  View > Increase and Decrease Font Size (Cmd+=, Cmd+-) change the
  editor's text size, and the side's, the tabs', and the status line's
  with it, until drift quits, and Reset Font Size (Cmd+0) puts it back
  to `appearance.font_size`. The color of each kind of source text is
  a syntax color; see [theme.md](theme.md). Keys are in
  [keys.md](keys.md).
- drift does not read your Ghostty config, as it did up to 0.1.18.

A file taken in is TOML, of which drift reads tables, dotted keys,
strings, numbers, booleans, and arrays.

## The settings database

Both drifts, the Mac's and Linux's, keep what you set in one
database, `drift.sqlite`, which drift seeds with what it comes with
each time it starts, and no longer in `config.toml`, `keys.toml`,
`theme.toml` and a file a theme.

- Where: `~/.local/share/drift/drift.sqlite` on Linux
  (`$XDG_DATA_HOME/drift` when that is set),
  `~/Library/Application Support/drift/drift.sqlite` on the Mac. With
  `DRIFT_CONFIG_DIR` set it is in that folder, so a drift given a
  folder of its own keeps everything there.
- What you set is kept apart from what drift comes with. An update
  changes only drift's side; Restore Defaults takes yours away.
- The files you had are taken in the first time, and each is renamed
  `<name>.imported`: `config.toml`, `keys.toml`, `theme.toml`, and
  every theme in `themes/`. One put in the folder later is taken in
  the same way, so a file is still a way to hand drift settings; it is
  no longer where they live.
- Every window, and every drift that is running, takes in a change
  within a second of its being made.
- If the database cannot be opened, drift says so in the system log
  and reads the files in the settings folder, as it did before.
- On the Mac a smoke check or a benchmark (`make smoke`, `make bench`)
  does not open the database: it reads the files, and changes nothing.
- `drift ctl config.export` writes out what you have set, as JSON, and
  `drift ctl config.load` takes it in, on this machine or another.
  `config.get`, `config.set` and `config.reset` read and change one
  entry ([commands.md](commands.md)).
- A folder's own `.drift` files are not in the database. They belong
  to the repository, and the gate holds them as git has them
  ([gate.md](gate.md)).

## Every setting

| Setting | Does | Without it |
|---|---|---|
| `ai.provider` | Provider for Ask Drift across all windows. Choose `"copilot"`, `"anthropic"`, `"openai"` or `"local"` in Settings > AI. Load models and select one in chat. | `"copilot"` |
| `ai.local_port` | Loopback server port for Local only, a whole number from 1 to 65535. | `1234` |
| `updates.check` | Whether drift asks for a newer release by itself, when it starts and then as often as `updates.interval_minutes` says. With `false` it asks only when you choose drift > Check for Updates. A build that was not made as a release never asks. | `true` |
| `languages.servers` | Whether drift starts the language servers its packs name, for the files of a folder a window is on. With `false` none is started and those running are let go; going to a definition and finding references still work, from drift's own index of names. A server that is not installed is got by drift if it ships with it (`languages.get_servers`), and otherwise named in the status line with the command to get it. | `true` |
| `languages.get_servers` | Whether drift gets a language server it ships with when a file of its language is opened and the server is found nowhere: pyright for Python, typescript-language-server for TypeScript and JavaScript, the HTML, CSS, and JSON servers, gopls for Go (with the Go you have), and ruby-lsp for Ruby (with the Ruby 3 you have). Each is got once, at the version drift pins, into `~/Library/Application Support/drift/servers`; one you installed yourself is used before it. With `false` drift gets none and says how to get each. | `true` |
| `control.socket` | Whether drift listens on its socket, `~/Library/Application Support/drift/ctl.sock` on the Mac and `$XDG_RUNTIME_DIR/drift/ctl.sock` on Linux (`~/.local/state/drift/ctl.sock` without a runtime folder), for programs that drive it and add to it: `drift ctl`, and features ([extending.md](extending.md)). Only you can open the socket. With `false` drift stops listening and lets go of every program that was connected, and what they had added goes. | `true` |
| `control.require_token` | Whether a program that connects to the socket must give a token before anything else it sends is done. drift gives each feature it starts a token of its own, and leaves yours in `ctl.token` beside the socket, where only you can read it and `drift ctl` finds it. With `false` a program that gives no token can do whatever you can do in drift, as before. What this does and does not keep out is in [extending.md](extending.md#permissions). | `false` |
| `git.enabled` | Whether drift uses git: says where the checkout is in the status line, marks what has changed in the tree and beside the lines, lists the changes, and does what the Git menu offers. With `false` drift asks git nothing, every window forgets what it was showing of its repository and closes git's views, and the Git menu is off. Saving `true` again brings it all back. | `true` |
| `editor.soft_wrap` | Whether a window wraps lines too long for its panes. A window you open starts this way; View > Soft Wrap then switches that window alone, and a window that comes back from your last session comes back as it was. | `false` |
| `updates.interval_minutes` | How many minutes pass between the times drift asks for a newer release by itself: a whole number from 5 to 10080, which is a week. | `60` |
| `appearance.theme_dark` | The theme drift is shown in when the Mac is in dark mode: one drift comes with, or one of yours ([below](#themes)). A name drift has no theme for is said in the log, and drift is shown in the other mode's theme. | `"Drift Dark"` |
| `appearance.theme_light` | The theme drift is shown in when the Mac is in light mode. | `"Drift Dark"` |
| `appearance.font_family` | The font drift is drawn in, the editor's text and the side, the tabs, the panels and the status line alike: a name, or a list of names of which the first that is installed is used. With none of them installed, the Mac's own fixed-width font. | `"JetBrainsMono NF"` |
| `appearance.font_size` | The size of the text, in points, from 6 to 72. | `14` |
| `appearance.line_height` | How much taller than the font's own a line is, in percent, from -50 to 300. | `10` |
| `appearance.padding_x` | The space left and right of a pane's text, in points, from 0 to 200. | `12` |
| `appearance.padding_y` | The space above and below a pane's text, in points, from 0 to 200. | `10` |
| `appearance.background_opacity` | How opaque a window's background is, from 0, which is clear, to 1. | `0.92` |
| `appearance.cursor` | The cursor's shape: `"bar"`, `"block"`, `"underline"`, or `"block_hollow"`. | `"bar"` |
| `appearance.unfocused_pane_opacity` | How opaque a pane without the keyboard is, from 0.15 to 1. | `0.7` |
| `appearance.divider_color` | The color of the line between panes, as `"#rrggbb"`. Empty, drift picks one from the theme. | `""` |
| `flow.auto_look` | Whether a look for flows that has been made is made again by itself when the folder's files or its rules change, the Flow Console's changes among them. With `false` the list stays as it was until Flow > Find Flows. | `true` |
| `flow.group_by` | How a window's list of flows is grouped when it opens: `"kind"` (the rule at each end), `"sink"`, `"file"` (the file the path ends in), or `"none"`. The list's own Group By still changes one window. | `"kind"` |

## Themes

drift comes with Drift Dark, Drift Light, Catppuccin Mocha, Catppuccin
Latte, Dracula, Gruvbox Dark, Gruvbox Light, Nord, One Dark, Tokyo
Night, and GitHub Light. A theme of your own is kept in the settings
database, an entry of kind `theme` under its name. Hand drift one as a
file in `~/.config/drift/themes`, named for the theme: it is taken in
and renamed `Mine.toml.imported`.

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
- A theme of yours with the name of a theme drift comes with is used
  instead of it.
- A file put in the folder is taken in the moment it is saved.

## Language servers

A language server has a table of its own, under the name its language's
pack gives it (`packs/<language>/language.toml`; Project > Show
Language Servers... lists the ones that are running by that name):

```toml
[servers.clangd]
command = ["clangd", "--offset-encoding=utf-8", "--background-index"]

[servers.pyright.settings.python.analysis]
typeCheckingMode = "strict"
```

- `command` is how the server is started, instead of how its pack
  says: the program, then what it is started with. The program is
  looked for where a pack's is, in the project and then on your search
  path. A server that is running when you save another `command` for it
  is let go and started that way, with the files it had been shown.
- `settings` is the server's own to read, and whatever tables and keys
  it documents go under it. The server is told all of it when it
  starts and again whenever you save a change to it
  (`workspace/didChangeConfiguration`), and when it asks for a part of
  it by name (`workspace/configuration`, a section such as
  `python.analysis`) it is answered with that part. A server with no
  settings is told there are none.
- A language's pack may keep settings for its server too
  ([packs.md](packs.md)). Yours are laid over those, a setting at a
  time, and all of it is also given to the server as its options when
  it starts.
- A folder can have settings of its own, in `.drift/servers.toml`,
  written the same way (`[servers.<name>.settings]`). They are laid
  over yours a setting at a time for the servers of that folder, and
  reach a running server when you save the file in drift. A folder's
  file cannot say how a server is started: a `command` in it is
  ignored, and said to have been in the status line, so that opening
  someone else's folder does not choose what is run on your machine.
- In the settings database a server is one entry of kind `server`,
  under its name, holding its `command` and `settings`.
- These are not in the table above: they have no value of their own
  until you set them.

## A feature's settings

A feature that declares settings ([extending.md](extending.md)) has
them changed here, in a table named for it:

```toml
[features.todo]
item = "Task"
mark_saved = false
```

What it may hold is the feature's to say, in its `feature.toml`. A
value that is not the kind of thing the feature's own is, and a name
the feature does not declare, is left out and said in the log. The
feature is told as soon as a change is applied. In the settings
database each is an entry of kind `feature`, named
`<feature>.<name>`: `todo.item`.
