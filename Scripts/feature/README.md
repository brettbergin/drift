# __TITLE__

This Python 3 feature keeps a review list in drift. From this directory
with drift running, start the feature and open **Show __TITLE__** in
the command palette.

```sh
python3 __NAME__.py
```

Use **Add to __TITLE__** or save a file to add an item. Select it in
the panel to mark it done. Try the tree, table and form views too.
The status line counts pending items. Saving a file marks its first
line until you finish the item. Ctrl+C stops the feature and removes
its UI.

## Customize the example

- In `__NAME__.py`, `Drift` manages the connection. Edit `Feature.register`
  to change the controls and `Feature.handle` to respond to events.
- Run `python3 -m unittest test___MODULE__.py` to test against a
  stand-in for drift.
- Review `feature.toml` before [enabling automatic startup](https://github.com/brettbergin/drift/blob/main/docs/extending.md#features-drift-starts).
  This manifest specifies how to run the feature, its permissions and
  the defaults for `item` and `mark_saved`.

Use [Settings > Extensions](https://github.com/brettbergin/drift/blob/main/docs/config.md#a-features-settings)
to override defaults. Bind `__NAME__.add` in
[Settings > Keys](https://github.com/brettbergin/drift/blob/main/docs/keys.md#feature-commands).
The [feature protocol](https://github.com/brettbergin/drift/blob/main/docs/extending.md)
covers commands, panels and permissions.
