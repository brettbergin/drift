# File icons

Each row of the folder tree has a picture of what it is: a language's
or a tool's mark for a file, a marked folder for a folder whose name
says what it holds. The pictures and the table of names are Material
Icon Theme's, under the MIT License (`icons/NOTICE.md`); drift decides
only the order things are looked up in.

![The folder tree of a small project: each file with its language's or tool's mark, and marked folders for assets, docs, scripts, src and tests](images/icons.png)

## Which picture a file gets

The first of these that the table has a line for:

1. Its whole name, in any case: `Dockerfile`, `Makefile`, `LICENSE`,
   `README.md`, `go.mod`, `Cargo.toml`, `package.json`, `.gitignore`.
   Some names count only in a folder of a given name:
   `.github/FUNDING.yml`.
2. Its extensions, longest first: `types.d.ts` is `d.ts` before it is
   `ts`, and `.env` is `env`.
3. The language a pack knows it as (`docs/packs.md`): by the pack's
   `[detect]` table, and for a name with no extension by how the file
   begins, so a script that starts `#!/usr/bin/env python3` is Python.
   The engine says so in each entry of `workspace.children`
   (`language`).
4. Failing all three, a plain page.

A folder gets the picture of its name (`src`, `tests`, `docs`,
`node_modules`), open or closed; `.name`, `_name`, `-name`, and
`__name__` count as `name`. Any other folder is a plain one.

On a light background a picture that has a form drawn for one is shown
in that form.

## Where it is

| What | Where |
|---|---|
| The pictures, as SVG | `icons/svg` |
| The table: names, extensions, folders, packs | `icons/icons.json` |
| Whose they are | `icons/NOTICE.md`, and in `THIRD_PARTY_NOTICES.txt` |
| What writes `icons/` | `Scripts/icons.py` (`make icons`) |
| Which picture a name gets | `Sources/DriftCore/FileIcons.swift` |
| Drawing them, each once for a size | `Sources/DriftUI/Editor/FileIconImages.swift` |
| In the app | `Contents/Resources/icons` (`Scripts/bundle.sh`) |

## Changing it

- **A newer version of the theme:** change `VERSION` and `SHA256` in
  `Scripts/icons.py`, run `make icons`, then `make test` and
  `make notices`, and say the version in `icons/NOTICE.md`. The script
  needs the network; nothing else does, because what it writes is
  committed.
- **A name the theme has no line for:** add it to `EXTRA_NAMES` in the
  script, with a picture the theme has, and run `make icons`. Do not
  edit `icons/icons.json` by hand: the next run would lose it.
- **A new language pack:** it gets the picture of its own name. If the
  theme calls it something else, say so in `PACK_ICONS`. A test fails
  for a pack with no picture.
- **A picture from anywhere else** needs its license looked at first:
  only what a public repository may carry (MIT, Apache, CC-BY and the
  like), credited in `icons/NOTICE.md`. Not another editor's own icons.

A test draws every picture and fails for one that comes out empty;
macOS draws one of the theme's as nothing, and the script leaves it out
(`UNDRAWN`).
