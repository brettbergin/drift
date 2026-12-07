#!/usr/bin/env python3
"""Writes icons/ again: the pictures the folder tree shows beside each
name, and the table that says which name gets which.

The pictures and the table are Material Icon Theme's (MIT; see
icons/NOTICE.md), taken from the npm package at the version and
checksum pinned below. `make icons` runs this; it needs the network.
What it writes is committed, so nothing else does.

    icons/svg/<icon>.svg   every picture the table names, with its
                           open-folder and light-background forms
    icons/icons.json       the table (Sources/DriftCore/FileIcons.swift
                           reads it; docs/icons.md describes it)

To take a newer version: change VERSION and SHA256, run `make icons`,
then `make test`, and look at the diff.
"""

import hashlib
import io
import json
import shutil
import sys
import tarfile
import urllib.request
from pathlib import Path

VERSION = "5.41.0"
SHA256 = "4cea1bd14637a465c01c1dcc11ffdf2b953de73e30d5e3215c3e828e0218bf6f"
URL = f"https://registry.npmjs.org/material-icon-theme/-/material-icon-theme-{VERSION}.tgz"

# The picture for each of drift's language packs that is not simply
# the pack's name: what a file gets when only the pack knows what it
# is (a script with no extension, by its `#!` line).
PACK_ICONS = {
    "bash": "console",
    "dockerfile": "docker",
    "make": "makefile",
    "markdown_inline": "markdown",
    "tsx": "react_ts",
}

# Names the theme has no line for and drift does, in lower case.
EXTRA_NAMES = {
    "cargo.toml": "rust",
    "rust-toolchain.toml": "rust",
    "rust-toolchain": "rust",
    ".dockerignore": "docker",
    "containerfile": "docker",
    "notice": "license",
    "notice.md": "license",
    "third_party_notices.txt": "license",
}


# Pictures macOS draws as nothing (FileIconImagesTests draws every
# one): the names that would get them are left out, and get what
# their extension or language gives.
UNDRAWN = {"bithound"}


def folder_candidates(name):
    """The names a folder's picture is looked up by after its own:
    `.name`, `_name`, `-name`, and `__name__` are `name`. The same
    rule is in FileIcons.swift."""
    found = []
    if name[:1] in "._-" and len(name) > 1:
        found.append(name[1:])
    if name.startswith("__") and name.endswith("__") and len(name) > 4:
        found.append(name[2:-2])
    return found


def folder_icon(table, name):
    for candidate in [name, *folder_candidates(name)]:
        if candidate in table:
            return table[candidate]
    return None


def lowered(table):
    """`table` with its keys in lower case. Two keys that differ only
    in case must agree."""
    out = {}
    for key, icon in table.items():
        key = key.lower()
        assert out.get(key, icon) == icon, f"{key} is two icons"
        out[key] = icon
    return out


def main():
    repository = Path(__file__).resolve().parent.parent
    out = repository / "icons"

    with urllib.request.urlopen(URL) as response:
        archive = response.read()
    digest = hashlib.sha256(archive).hexdigest()
    if digest != SHA256:
        sys.exit(f"icons: the package is not the one pinned: {digest}")

    files = {}
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
        for member in tar:
            if member.isfile():
                files[member.name] = tar.extractfile(member).read()
    theme = json.loads(files["package/dist/material-icons.json"])
    # Each icon's picture, by the icon's name: the theme says which
    # file that is (a recoloured copy of another is `name.clone.svg`).
    pictures = {
        icon: files["package/icons/" + Path(definition["iconPath"]).name]
        for icon, definition in theme["iconDefinitions"].items()
    }

    names = lowered(theme["fileNames"])
    for name, icon in EXTRA_NAMES.items():
        names.setdefault(name, icon)
    extensions = lowered(theme["fileExtensions"])
    names = {name: icon for name, icon in names.items() if icon not in UNDRAWN}
    extensions = {name: icon for name, icon in extensions.items() if icon not in UNDRAWN}

    # A folder's open picture is its closed one's name and "-open".
    all_folders = lowered(theme["folderNames"])
    for name, icon in lowered(theme["folderNamesExpanded"]).items():
        assert icon == all_folders[name] + "-open", name
    assert theme["folderExpanded"] == theme["folder"] + "-open"
    # `.name` and the like are left out where the rule finds them.
    folders = dict(all_folders)
    for name in sorted(all_folders):
        rest = {k: v for k, v in folders.items() if k != name}
        if folder_icon(rest, name) == all_folders[name]:
            folders = rest
    for name, icon in all_folders.items():
        assert folder_icon(folders, name) == icon, name

    languages = {}
    for pack in sorted(p.name for p in (repository / "packs").iterdir() if p.is_dir()):
        languages[pack] = PACK_ICONS.get(pack, pack)

    used = {theme["file"], theme["folder"]}
    used.update(names.values(), extensions.values(), languages.values())
    used.update(folders.values())
    closed = set(folders.values()) | {theme["folder"]}
    used.update(icon + "-open" for icon in closed)
    missing = sorted(icon for icon in used if icon not in pictures)
    assert not missing, f"no picture for {missing}"
    # A picture drawn for a light background, where there is one.
    light = sorted(icon for icon in used if icon + "_light" in pictures)
    used.update(icon + "_light" for icon in light)

    svg = out / "svg"
    if svg.exists():
        shutil.rmtree(svg)
    svg.mkdir(parents=True)
    for icon in sorted(used):
        (svg / f"{icon}.svg").write_bytes(pictures[icon])

    table = {
        "source": f"material-icon-theme {VERSION}",
        "file": theme["file"],
        "folder": theme["folder"],
        "names": names,
        "extensions": extensions,
        "folders": folders,
        "languages": languages,
        "light": light,
    }
    text = json.dumps(table, indent=1, sort_keys=True, ensure_ascii=True)
    (out / "icons.json").write_text(text + "\n")
    print(f"icons: {len(used)} pictures, {len(names)} names, "
          f"{len(extensions)} extensions, {len(folders)} folders")


if __name__ == "__main__":
    main()
