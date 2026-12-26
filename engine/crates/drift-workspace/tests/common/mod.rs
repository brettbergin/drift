//! What the workspace tests share: a folder of files made for one test
//! and removed after it.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_workspace::Workspace;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
pub struct Tree(PathBuf);

impl Tree {
    /// A folder holding `files`: each a path under it and its text. A
    /// path that ends in a slash is an empty folder.
    pub fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-workspace-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let tree = Self(root);
        for (path, text) in files {
            tree.write(path, text);
        }
        tree
    }

    /// Where it is, as the system would name it (no links on the way).
    pub fn path(&self) -> PathBuf {
        drift_buffer::file::real_path(&self.0).unwrap()
    }

    /// Writes `text` to `path` under the folder, making the folders on
    /// the way.
    pub fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        if path.ends_with('/') {
            fs::create_dir_all(&whole).unwrap();
            return;
        }
        if let Some(parent) = whole.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(whole, text).unwrap();
    }

    pub fn remove(&self, path: &str) {
        fs::remove_file(self.0.join(path)).unwrap();
    }

    /// The folder, opened.
    pub fn open(&self) -> Workspace {
        Workspace::open(&self.0).expect("the folder opens")
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every file the workspace knows, once it has looked.
pub fn files(workspace: &Workspace) -> Vec<String> {
    workspace.wait_indexed();
    workspace.files().iter().cloned().collect()
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}
