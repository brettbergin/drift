//! The folders and files opened lately, the most recent first: what Open
//! Recent offers. A port of the Mac's `RecentItems` and `RecentStore`
//! (Sources/DriftCore/RecentItems.swift), kept in the same file format:
//! `recents.json` in drift's state folder (`places::state_dir`), an
//! object of two lists of whole paths, `folders` and `files`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How many of each are kept.
pub const LIMIT: usize = 30;

/// The folders and files opened lately.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentItems {
    /// Folders, the most recent first.
    #[serde(default)]
    pub folders: Vec<String>,
    /// Files, the most recent first.
    #[serde(default)]
    pub files: Vec<String>,
}

/// A recent as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Its own name.
    pub title: String,
    /// Where it is, and for a folder that it is one.
    pub detail: String,
    /// Its whole path.
    pub path: String,
    /// Whether it is a folder.
    pub folder: bool,
}

fn note(path: &str, list: &mut Vec<String>) {
    list.retain(|kept| kept != path);
    list.insert(0, path.to_owned());
    list.truncate(LIMIT);
}

impl RecentItems {
    /// A folder was opened.
    pub fn note_folder(&mut self, path: &str) {
        note(path, &mut self.folders);
    }

    /// A file was opened.
    pub fn note_file(&mut self, path: &str) {
        note(path, &mut self.files);
    }

    /// The ones that are still there: folders that are folders, files
    /// that are files.
    #[must_use]
    pub fn existing(&self) -> Self {
        Self {
            folders: self
                .folders
                .iter()
                .filter(|path| Path::new(path).is_dir())
                .cloned()
                .collect(),
            files: self
                .files
                .iter()
                .filter(|path| Path::new(path).is_file())
                .cloned()
                .collect(),
        }
    }

    /// The recents as rows of a list: folders first, then files. A path
    /// under `home` is written from `~`.
    #[must_use]
    pub fn rows(&self, home: &str) -> Vec<Row> {
        let short = |path: &str| -> String {
            if path == home {
                return "~".to_owned();
            }
            let prefix = if home.ends_with('/') {
                home.to_owned()
            } else {
                format!("{home}/")
            };
            match path.strip_prefix(&prefix) {
                Some(rest) if !home.is_empty() => format!("~/{rest}"),
                _ => path.to_owned(),
            }
        };
        let row = |path: &String, folder: bool| {
            let whole = Path::new(path);
            let place = short(
                &whole
                    .parent()
                    .map(|parent| parent.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
            Row {
                title: whole
                    .file_name()
                    .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
                detail: if folder {
                    format!("folder in {place}")
                } else {
                    place
                },
                path: path.clone(),
                folder,
            }
        };
        self.folders
            .iter()
            .map(|path| row(path, true))
            .chain(self.files.iter().map(|path| row(path, false)))
            .collect()
    }
}

/// Where the recents are kept between runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentStore {
    /// The file.
    pub file: PathBuf,
}

impl RecentStore {
    /// `recents.json` in drift's state folder (`places::state_dir`).
    #[must_use]
    pub fn standard(env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        crate::places::state_dir(env).map(|dir| Self {
            file: dir.join("recents.json"),
        })
    }

    /// The recents kept, or none if there is no file or it is not one of
    /// these.
    #[must_use]
    pub fn load(&self) -> RecentItems {
        let Some(kept) = std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| serde_json::from_str::<RecentItems>(&text).ok())
        else {
            return RecentItems::default();
        };
        // A file is outside input: only whole paths, and no more of them
        // than are ever kept.
        let mut recents = RecentItems::default();
        let keep = |list: &[String]| -> Vec<String> {
            let mut kept: Vec<String> = list
                .iter()
                .take(LIMIT)
                .filter(|path| Path::new(path).is_absolute())
                .cloned()
                .collect();
            kept.reverse();
            kept
        };
        for path in keep(&kept.folders) {
            recents.note_folder(&path);
        }
        for path in keep(&kept.files) {
            recents.note_file(&path);
        }
        recents
    }

    /// Replaces what is kept, in one step.
    ///
    /// # Errors
    /// What the system said, when it could not be written.
    pub fn save(&self, recents: &RecentItems) -> std::io::Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(recents).map_err(std::io::Error::other)?;
        let partial = self.file.with_extension("json.partial");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &self.file)
    }

    /// Notes `path`, a folder or a file by what is there, in the kept
    /// recents.
    ///
    /// # Errors
    /// What the system said, when they could not be written.
    pub fn note(&self, path: &Path) -> std::io::Result<()> {
        let mut recents = self.load();
        let whole = path.to_string_lossy();
        if path.is_dir() {
            recents.note_folder(&whole);
        } else {
            recents.note_file(&whole);
        }
        self.save(&recents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_is_first_once_and_the_list_is_kept_short() {
        let mut recents = RecentItems::default();
        recents.note_file("/a");
        recents.note_file("/b");
        recents.note_file("/a");
        assert_eq!(recents.files, vec!["/a", "/b"]);
        for index in 0..40 {
            recents.note_folder(&format!("/f{index}"));
        }
        assert_eq!(recents.folders.len(), LIMIT);
        assert_eq!(recents.folders[0], "/f39");
    }

    #[test]
    fn rows_are_folders_then_files_from_home() {
        let mut recents = RecentItems::default();
        recents.note_file("/home/me/src/drift/main.rs");
        recents.note_folder("/home/me/src/drift");
        recents.note_folder("/opt/x");
        let rows = recents.rows("/home/me");
        assert_eq!(
            rows.iter()
                .map(|row| (row.title.as_str(), row.detail.as_str(), row.folder))
                .collect::<Vec<_>>(),
            vec![
                ("x", "folder in /opt", true),
                ("drift", "folder in ~/src", true),
                ("main.rs", "~/src/drift", false),
            ]
        );
    }

    #[test]
    fn the_store_reads_what_it_wrote_in_the_mac_s_format() {
        let dir = std::env::temp_dir().join(format!("drift-recents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = RecentStore {
            file: dir.join("recents.json"),
        };
        assert_eq!(store.load(), RecentItems::default());
        let mut recents = RecentItems::default();
        recents.note_folder("/b");
        recents.note_folder("/a");
        recents.note_file("/a/x");
        store.save(&recents).unwrap();
        assert_eq!(store.load(), recents);
        // The Mac's file, with a path that is not whole left out.
        std::fs::write(
            &store.file,
            r#"{"files": ["relative", "/x/y"], "folders": ["/p", "/q"]}"#,
        )
        .unwrap();
        let loaded = store.load();
        assert_eq!(loaded.files, vec!["/x/y"]);
        assert_eq!(loaded.folders, vec!["/p", "/q"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_store_is_beside_the_session() {
        let env = |name: &str| (name == "XDG_STATE_HOME").then(|| "/s".to_owned());
        assert_eq!(
            RecentStore::standard(env).map(|store| store.file),
            Some(PathBuf::from("/s/drift/recents.json"))
        );
    }
}
