# File icons

The folder tree uses [Material Icon Theme](../icons/NOTICE.md). Drift
selects a light variant when available on a light background.

![Files and folders with language and tool icons](images/icons.png)

## Which picture a file gets

The first matching entry in [the lookup table](../icons/icons.json) wins.

1. Match the full name, ignoring case. Some names depend on the parent
   directory, for example `.github/FUNDING.yml`.
2. Try extensions longest first. For `types.d.ts`, try `d.ts` before `ts`.
3. Use the [language pack](packs.md#languagetoml) identified by
   `workspace.children`. This covers extensionless scripts with a shebang.
4. Fall back to a plain file icon.

Folders use their name and open or closed state. The names `.name`,
`_name`, `-name` and `__name__` all match `name`. Unmatched folders
use the generic folder icon.

## Change an icon

Edit [the generator](../Scripts/icons.py). Update `VERSION` and `SHA256`
for a new theme, `EXTRA_NAMES` for missing names or `PACK_ICONS` when
a pack and its icon use different names. Run `make icons` with network
access, then `make test`. Commit the generated table and SVGs.
For a theme update, verify the version and credits in
[the notice](../icons/NOTICE.md) and run `make notices`.

Tests check that every pack has an icon and that images render.
`UNDRAWN` excludes images macOS renders blank. For lookup and rendering,
see [FileIcons](../Sources/DriftCore/FileIcons.swift) and
[FileIconImages](../Sources/DriftUI/Editor/FileIconImages.swift).
[Packaging](../Scripts/bundle.sh) copies the assets into `Contents/Resources/icons`.
