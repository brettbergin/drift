//! Which picture the folder tree shows beside a name (docs/icons.md), as
//! the Mac's `FileIcons` (Sources/DriftCore/FileIcons.swift) says.
//!
//! A file's is looked for by its whole name, then by its extensions,
//! longest first, then by the language a pack knows it as; a folder's by
//! its name. The table that says so, and the pictures, are in `icons/`:
//! Material Icon Theme's (`icons/NOTICE.md`), which `Scripts/icons.py`
//! writes. This says only which picture, by its name; drawing it is the
//! tree's.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::tree::{Entry, Kind};

#[derive(Deserialize)]
struct Table {
    file: String,
    folder: String,
    names: HashMap<String, String>,
    extensions: HashMap<String, String>,
    folders: HashMap<String, String>,
    languages: HashMap<String, String>,
    light: Vec<String>,
}

/// The table of which picture a name gets.
pub struct FileIcons {
    table: Table,
    light: HashSet<String>,
}

/// Why the table could not be read.
#[derive(Debug)]
pub struct Unreadable(pub String);

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl FileIcons {
    /// Reads the table: what `icons.json` holds.
    ///
    /// # Errors
    /// When `text` is not such a table.
    pub fn parse(text: &str) -> Result<Self, Unreadable> {
        let table: Table =
            serde_json::from_str(text).map_err(|error| Unreadable(error.to_string()))?;
        let light = table.light.iter().cloned().collect();
        Ok(Self { table, light })
    }

    /// Reads the table in `folder`, where the pictures are too.
    ///
    /// # Errors
    /// When there is no table there, or it is not one.
    pub fn read(folder: &Path) -> Result<Self, Unreadable> {
        let text = std::fs::read_to_string(folder.join("icons.json"))
            .map_err(|error| Unreadable(error.to_string()))?;
        Self::parse(&text)
    }

    /// The picture of a file called `name`, in a folder called `parent`
    /// if that is known, that a pack knows as `language` if one does.
    #[must_use]
    pub fn file(&self, name: &str, parent: Option<&str>, language: Option<&str>) -> &str {
        let name = name.to_lowercase();
        // Some names are known only in a folder: `.github/FUNDING.yml`.
        if let Some(parent) = parent.filter(|parent| !parent.is_empty())
            && let Some(icon) = self
                .table
                .names
                .get(&format!("{}/{name}", parent.to_lowercase()))
        {
            return icon;
        }
        if let Some(icon) = self.table.names.get(&name) {
            return icon;
        }
        // Every extension the name has, longest first: `a.d.ts` is `d.ts`
        // before it is `ts`, and `.env` is `env`.
        let mut rest = name.as_str();
        while let Some(dot) = rest.find('.') {
            rest = &rest[dot + 1..];
            if let Some(icon) = self.table.extensions.get(rest) {
                return icon;
            }
        }
        if let Some(icon) = language.and_then(|language| self.table.languages.get(language)) {
            return icon;
        }
        &self.table.file
    }

    /// The picture of a folder called `name`, open or closed. `.name`,
    /// `_name`, `-name`, and `__name__` are `name`.
    #[must_use]
    pub fn folder(&self, name: &str, open: bool) -> String {
        let name = name.to_lowercase();
        let count = name.chars().count();
        let mut tries = vec![name.clone()];
        if count > 1 && name.starts_with(['.', '_', '-']) {
            tries.push(name[1..].to_owned());
        }
        if count > 4 && name.starts_with("__") && name.ends_with("__") {
            tries.push(name[2..name.len() - 2].to_owned());
        }
        let icon = tries
            .iter()
            .find_map(|each| self.table.folders.get(each))
            .unwrap_or(&self.table.folder);
        if open {
            format!("{icon}-open")
        } else {
            icon.clone()
        }
    }

    /// The picture of an entry of a tree: a folder's as it is `open` or
    /// not, a file's by its name, the folder it is in, and its language.
    #[must_use]
    pub fn icon(&self, entry: &Entry, open: bool) -> String {
        if entry.kind == Kind::Folder {
            return self.folder(&entry.name, open);
        }
        let mut parts: Vec<&str> = entry.path.split('/').collect();
        parts.pop();
        self.file(
            &entry.name,
            parts.last().copied(),
            entry.language.as_deref(),
        )
        .to_owned()
    }

    /// The picture to draw for `icon` on a light background or a dark
    /// one: some have one drawn for a light background.
    #[must_use]
    pub fn picture(&self, icon: &str, light: bool) -> String {
        if light && self.light.contains(icon) {
            format!("{icon}_light")
        } else {
            icon.to_owned()
        }
    }

    /// Where the picture called `picture` is, in the icons folder `folder`.
    #[must_use]
    pub fn path(folder: &Path, picture: &str) -> PathBuf {
        folder.join("svg").join(format!("{picture}.svg"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../icons")
    }

    fn icons() -> FileIcons {
        FileIcons::read(&folder()).expect("the repository's icon table")
    }

    #[test]
    fn a_whole_name_gets_its_picture() {
        let icons = icons();
        for (name, icon) in [
            ("Dockerfile", "docker"),
            ("Makefile", "makefile"),
            ("LICENSE", "license"),
            ("README.md", "readme"),
            ("go.sum", "go-mod"),
            ("Cargo.toml", "rust"),
            ("Cargo.lock", "lock"),
            ("package.json", "nodejs"),
            (".gitignore", "git"),
            ("NOTICE", "license"),
        ] {
            assert_eq!(icons.file(name, None, None), icon, "{name}");
        }
    }

    #[test]
    fn a_name_is_known_in_any_case() {
        let icons = icons();
        assert_eq!(icons.file("readme.MD", None, None), "readme");
        assert_eq!(icons.file("MAKEFILE", None, None), "makefile");
        assert_eq!(icons.file("PHOTO.PNG", None, None), "image");
    }

    #[test]
    fn failing_its_name_a_file_gets_its_extensions_picture() {
        let icons = icons();
        for (name, icon) in [
            ("main.py", "python"),
            ("lib.rs", "rust"),
            ("notes.md", "markdown"),
            ("ci.yml", "yaml"),
            ("rows.csv", "table"),
            ("notes.txt", "document"),
        ] {
            assert_eq!(icons.file(name, None, None), icon, "{name}");
        }
    }

    #[test]
    fn the_longest_extension_wins() {
        let icons = icons();
        assert_eq!(icons.file("types.d.ts", None, None), "typescript-def");
        assert_eq!(icons.file("app.test.ts", None, None), "test-ts");
        assert_eq!(icons.file("app.ts", None, None), "typescript");
        assert_eq!(icons.file("all.tar.gz", None, None), "zip");
        assert_eq!(icons.file(".env", None, None), "tune");
    }

    #[test]
    fn a_name_can_be_known_only_in_a_folder() {
        let icons = icons();
        assert_eq!(
            icons.file("FUNDING.yml", Some(".github"), None),
            "github-sponsors"
        );
        assert_eq!(icons.file("FUNDING.yml", Some("docs"), None), "yaml");
    }

    #[test]
    fn a_file_only_a_pack_knows_gets_the_languages_picture() {
        let icons = icons();
        assert_eq!(icons.file("deploy", None, Some("python")), "python");
        assert_eq!(icons.file("run", None, Some("bash")), "console");
        assert_eq!(icons.file("deploy", None, Some("no-such-pack")), "file");
        assert_eq!(icons.file("Cargo.toml", None, Some("toml")), "rust");
        assert_eq!(icons.file("mystery", None, None), "file");
        assert_eq!(icons.file("", None, None), "file");
    }

    #[test]
    fn a_folder_gets_its_names_picture_open_or_closed() {
        let icons = icons();
        assert_eq!(icons.folder("src", false), "folder-src");
        assert_eq!(icons.folder("src", true), "folder-src-open");
        assert_eq!(icons.folder("Tests", false), "folder-test");
        assert_eq!(icons.folder("whatever", true), "folder-open");
        assert_eq!(icons.folder(".github", false), "folder-github");
        assert_eq!(icons.folder("_scripts", false), "folder-scripts");
        assert_eq!(icons.folder("__tests__", false), "folder-test");
        assert_eq!(icons.folder(".", false), "folder");
        assert_eq!(icons.folder("____", false), "folder");
    }

    #[test]
    fn an_entry_gets_its_picture_by_name_folder_and_language() {
        let icons = icons();
        let entry = |name: &str, path: &str, kind, language: Option<&str>| Entry {
            name: name.to_owned(),
            path: path.to_owned(),
            kind,
            ignored: false,
            language: language.map(str::to_owned),
        };
        let funding = entry("FUNDING.yml", ".github/FUNDING.yml", Kind::File, None);
        assert_eq!(icons.icon(&funding, false), "github-sponsors");
        let script = entry("deploy", "bin/deploy", Kind::File, Some("python"));
        assert_eq!(icons.icon(&script, false), "python");
        let docs = entry("docs", "docs", Kind::Folder, None);
        assert_eq!(icons.icon(&docs, true), "folder-docs-open");
    }

    #[test]
    fn a_light_background_takes_a_picture_drawn_for_one() {
        let icons = icons();
        assert_eq!(icons.picture("toml", true), "toml_light");
        assert_eq!(icons.picture("toml", false), "toml");
        assert_eq!(icons.picture("python", true), "python");
    }

    #[test]
    fn the_pictures_named_are_there() {
        let icons = icons();
        for picture in ["file", "folder", "folder-open", "rust", "toml_light"] {
            let path = FileIcons::path(&folder(), &icons.picture(picture, false));
            assert!(path.is_file(), "{}", path.display());
        }
    }

    #[test]
    fn a_table_that_is_not_one_is_refused() {
        assert!(FileIcons::parse("{}").is_err());
        assert!(FileIcons::read(Path::new("/nonexistent/icons")).is_err());
    }
}
