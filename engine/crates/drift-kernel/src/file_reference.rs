//! Conversions at the boundary between a canonical open folder and Git.
//! These are lexical identities, not authorization to follow links.
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
/// Canonical open folder and its containing worktree.
pub struct WorkspacePaths {
    folder: PathBuf,
    checkout: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A validated path relative to the checkout root.
pub struct RepositoryPath(String);

impl RepositoryPath {
    /// Name for a Git request.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid(path: &str) -> bool {
    #[cfg(windows)]
    if !drift_buffer::win_file::safe_relative(path) {
        return false;
    }
    !path.contains('\0') && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

impl WorkspacePaths {
    /// Both roots must already have been resolved by their owners.
    #[must_use]
    pub fn new(folder: &Path, checkout: &Path) -> Option<Self> {
        let prefix = folder.strip_prefix(checkout).ok()?.to_str()?;
        #[cfg(windows)]
        let prefix = &prefix.replace('\\', "/");
        if !checkout.is_absolute() || (!prefix.is_empty() && !valid(prefix)) {
            return None;
        }
        Some(Self {
            folder: folder.into(),
            checkout: checkout.into(),
        })
    }

    /// Translate a user-selected folder-relative name for Git.
    #[must_use]
    pub fn repository_path(&self, relative: &str) -> Option<RepositoryPath> {
        if !valid(relative) {
            return None;
        }
        let full = self.folder.join(relative);
        let relative = full.strip_prefix(&self.checkout).ok()?.to_str()?;
        #[cfg(windows)]
        let relative = &relative.replace('\\', "/");
        Some(RepositoryPath(relative.to_owned()))
    }

    /// Return a display name only for entries within the opened folder.
    #[must_use]
    pub fn relative<'a>(&self, name: &'a str) -> Option<&'a str> {
        if !valid(name) {
            return None;
        }
        let prefix = self.folder.strip_prefix(&self.checkout).ok()?;
        let path = Path::new(name).strip_prefix(prefix).ok()?.to_str()?;
        (!path.is_empty()).then_some(path)
    }

    /// Blank selects the opened folder. A single slash selects the checkout.
    #[must_use]
    pub fn scope(&self, selected: &str) -> Option<String> {
        match selected {
            "/" => Some(String::new()),
            "" => {
                let prefix = self.folder.strip_prefix(&self.checkout).ok()?.to_str()?;
                #[cfg(windows)]
                let prefix = &prefix.replace('\\', "/");
                Some(prefix.to_owned())
            }
            other => Some(self.repository_path(other)?.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_integrity_nested_paths() {
        let repo = Path::new(if cfg!(windows) { "C:/repo" } else { "/repo" });
        let p = WorkspacePaths::new(&repo.join("pkg"), repo).unwrap();
        assert_eq!(p.scope("").as_deref(), Some("pkg"));
        assert_eq!(p.scope("/").as_deref(), Some(""));
        assert_eq!(p.relative("pkg/main.rs"), Some("main.rs"));
        assert_eq!(p.relative("pkg2/main.rs"), None);
        assert_eq!(
            p.repository_path("main.rs").unwrap().as_str(),
            "pkg/main.rs"
        );
        for bad in ["", "..", "./x", "a//x", "/x", "a/../x"] {
            assert!(p.repository_path(bad).is_none());
        }
    }
}
