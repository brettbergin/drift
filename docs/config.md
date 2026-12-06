# Settings

drift's own settings go in `~/.config/drift/config.toml`, beside
`keys.toml`. There is no need for the file: without it, or without a
line in it, a setting has the value in the table below.
(`$XDG_CONFIG_HOME/drift` is used when that is set, and
`DRIFT_CONFIG_DIR` names the folder outright.)

```toml
[editor]
soft_wrap = true
```

- drift reads the file again the moment you save it. A setting you
  change takes effect at once, in every open window.
- A mistake is reported with its line, in the system log (`make logs`)
  and on standard error, and changes nothing else: the other lines
  still apply.
- The look (font, colors, padding, cursor) is not here. It comes from
  your Ghostty config. View > Increase and Decrease Font Size (Cmd+=,
  Cmd+-) change the editor's text size, and the side's, the tabs', and
  the status line's with it, until drift quits, and Reset Font Size
  (Cmd+0) puts it back to the config's. Keys are in `keys.toml`; see
  [keys.md](keys.md).

The file is TOML, of which drift reads tables, dotted keys, strings,
numbers, booleans, and arrays.

## Every setting

| Setting | Does | Without it |
|---|---|---|
| `updates.check` | Whether drift asks for a newer release by itself, when it starts and once an hour. With `false` it asks only when you choose drift > Check for Updates. A build that was not made as a release never asks. | `true` |
| `languages.servers` | Whether drift starts the language servers its packs name, for the files of a folder a window is on. With `false` none is started and those running are let go; going to a definition and finding references still work, from drift's own index of names. drift never fetches a server: one that is not installed is named in the status line with the command to get it. | `true` |
| `control.socket` | Whether drift listens on its socket, `~/Library/Application Support/drift/ctl.sock`, for programs that drive it and add to it: `drift ctl`, and features ([extending.md](extending.md)). Only you can open the socket. With `false` drift stops listening and lets go of every program that was connected, and what they had added goes. | `true` |
| `control.require_token` | Whether a program that connects to the socket must give a token before anything else it sends is done. drift gives each feature it starts a token of its own, and leaves yours in `ctl.token` beside the socket, where only you can read it and `drift ctl` finds it. With `false` a program that gives no token can do whatever you can do in drift, as before. What this does and does not keep out is in [extending.md](extending.md#permissions). | `false` |
| `git.enabled` | Whether drift uses git: says where the checkout is in the status line, marks what has changed in the tree and beside the lines, lists the changes, and does what the Git menu offers. With `false` drift asks git nothing, every window forgets what it was showing of its repository and closes git's views, and the Git menu is off. Saving `true` again brings it all back. | `true` |
| `editor.soft_wrap` | Whether a window wraps lines too long for its panes. A window you open starts this way; View > Soft Wrap then switches that window alone, and a window that comes back from your last session comes back as it was. | `false` |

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
- These are not in the table above: they have no value of their own
  without the file.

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
feature is told as soon as the file is saved.
