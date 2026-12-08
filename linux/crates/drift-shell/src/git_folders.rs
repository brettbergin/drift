//! git in a window of several folders: which repositories the folders
//! are in, and the changes panel's list by repository. A port of the
//! Mac's `GitRepositories` (Sources/DriftCore/GitRepositories.swift) and
//! the by-repository part of its `ChangesList` (Git.swift).
//!
//! A window of one folder lists one repository's changes, as it always
//! did. With several, the panel has a heading for each repository the
//! folders are in (its top folder's name, and where its checkout is),
//! with that repository's conflicts, staged changes and changes under
//! it. One repository is chosen: the one a commit goes to. Choosing a
//! file chooses its repository, and so does a click on a heading.

use std::path::PathBuf;

use crate::git::{Changes, File};
use crate::window_folders;

/// Which section of the panel a file is listed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// In conflict, settled before it is staged.
    Conflicted,
    /// Staged: in the index.
    Staged,
    /// Not staged: in the folder only.
    Unstaged,
}

impl Section {
    /// What its heading says.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Conflicted => "Conflicts",
            Self::Staged => "Staged Changes",
            Self::Unstaged => "Changes",
        }
    }
}

/// A repository that one or more of a window's folders are in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    /// What its heading is called: its top folder's name, with the
    /// folder that is in when two are called the same.
    pub title: String,
    /// How it stands.
    pub changes: Changes,
    /// The places of the window's folders that are in it, in order.
    pub folders: Vec<usize>,
}

impl Repository {
    /// Its top folder.
    #[must_use]
    pub fn root(&self) -> &str {
        &self.changes.root
    }

    /// What its heading says after its title: where the checkout is, and
    /// "nothing changed" when nothing has.
    #[must_use]
    pub fn summary(&self) -> String {
        let summary = summary(&self.changes).unwrap_or_default();
        if self.changes.is_clean() {
            format!("{summary}, nothing changed")
        } else {
            summary
        }
    }
}

/// Where a checkout is, as the Mac's `Git.Status.summary` says it: the
/// branch, how far it is from the one it follows, and how much has
/// changed ("main, 2 ahead, 1 conflict, 3 changed"). None for a folder in
/// no repository.
#[must_use]
pub fn summary(changes: &Changes) -> Option<String> {
    if !changes.repository {
        return None;
    }
    let head = &changes.head;
    let mut parts = vec![head.branch.clone().unwrap_or_else(|| {
        format!(
            "at {}",
            head.commit
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(7)
                .collect::<String>()
        )
    })];
    if head.commit.is_none() {
        parts.push("no commits yet".to_owned());
    }
    if head.ahead > 0 {
        parts.push(format!("{} ahead", head.ahead));
    }
    if head.behind > 0 {
        parts.push(format!("{} behind", head.behind));
    }
    let conflicts = changes.conflicted.len();
    if conflicts > 0 {
        parts.push(if conflicts == 1 {
            "1 conflict".to_owned()
        } else {
            format!("{conflicts} conflicts")
        });
    }
    // A file staged in part and changed again is one file.
    let mut paths: Vec<&str> = changes
        .conflicted
        .iter()
        .chain(&changes.staged)
        .chain(&changes.unstaged)
        .map(|file| file.path.as_str())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    if !paths.is_empty() {
        parts.push(format!("{} changed", paths.len()));
    }
    Some(parts.join(", "))
}

/// The repositories of the folders whose statuses are `statuses`, a
/// folder's place to how it stands (`None` while git has not said). In
/// the order of the first folder in each; folders in none are left out.
#[must_use]
pub fn repositories(statuses: &[Option<Changes>]) -> Vec<Repository> {
    let mut found: Vec<(Changes, Vec<usize>)> = Vec::new();
    for (place, status) in statuses.iter().enumerate() {
        let Some(status) = status.as_ref().filter(|status| status.repository) else {
            continue;
        };
        match found.iter_mut().find(|(each, _)| each.root == status.root) {
            Some((_, folders)) => folders.push(place),
            None => found.push((status.clone(), vec![place])),
        }
    }
    let roots: Vec<PathBuf> = found
        .iter()
        .map(|(status, _)| PathBuf::from(&status.root))
        .collect();
    let labels = window_folders::labels(&roots);
    found
        .into_iter()
        .zip(labels)
        .map(|((changes, folders), label)| Repository {
            title: label.text(),
            changes,
            folders,
        })
        .collect()
}

/// A line of the changes panel's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The heading of the repository at this place, in a list of several.
    Repository(usize),
    /// A section's heading in a repository, and how many files it has.
    Heading {
        /// The repository's place.
        repository: usize,
        /// The section headed.
        section: Section,
        /// How many files are in it.
        count: usize,
    },
    /// A file of a repository's section.
    File {
        /// The repository's place.
        repository: usize,
        /// The section it is listed in.
        section: Section,
        /// The file, from the repository's top.
        file: File,
    },
}

impl Line {
    /// The repository the line is of.
    #[must_use]
    pub fn repository(&self) -> usize {
        match self {
            Self::Repository(repository)
            | Self::Heading { repository, .. }
            | Self::File { repository, .. } => *repository,
        }
    }
}

/// The changes panel's list: one repository's changes, or several by
/// repository, and which one is chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangesList {
    /// The repositories, in order: one in a list of one (the folder's,
    /// in a repository or not).
    pub repositories: Vec<Repository>,
    /// Whether the list is of a window of several folders, by repository.
    pub several: bool,
    /// The repository chosen, which a commit goes to: in a list of one,
    /// always the one.
    pub chosen: Option<usize>,
}

impl ChangesList {
    /// Takes in how the one folder's repository stands.
    pub fn update_one(&mut self, changes: Changes) {
        self.repositories = vec![Repository {
            title: String::new(),
            changes,
            folders: vec![0],
        }];
        self.several = false;
        self.chosen = Some(0);
    }

    /// Takes in how the repositories of a window of several folders
    /// stand. The one chosen stays chosen while it is there; with none,
    /// the repository of the folder in front (`front`, its root) is, or
    /// the first.
    pub fn update(&mut self, repositories: Vec<Repository>, front: Option<&str>) {
        let was = self
            .chosen
            .and_then(|chosen| self.repositories.get(chosen))
            .map(|repository| repository.root().to_owned())
            .filter(|_| self.several);
        self.several = true;
        self.repositories = repositories;
        let place = |root: &str| {
            self.repositories
                .iter()
                .position(|repository| repository.root() == root)
        };
        self.chosen = was
            .as_deref()
            .and_then(place)
            .or_else(|| front.and_then(place))
            .or_else(|| (!self.repositories.is_empty()).then_some(0));
    }

    /// Chooses the repository at place `index`, if there is one.
    pub fn choose(&mut self, index: usize) {
        if index < self.repositories.len() {
            self.chosen = Some(index);
        }
    }

    /// The repository chosen, if there is one.
    #[must_use]
    pub fn chosen(&self) -> Option<&Repository> {
        self.repositories.get(self.chosen?)
    }

    /// What the line over the list says: in a list of one, where the
    /// checkout is; in a list of several, which repository a commit goes
    /// to.
    #[must_use]
    pub fn head(&self) -> String {
        if self.several {
            return match self.chosen() {
                Some(chosen) => format!("Commits go to {}", chosen.title),
                None => "No folder of this window is in a git repository".to_owned(),
            };
        }
        match self.repositories.first() {
            Some(one) if one.changes.repository => one.changes.head.summary(),
            _ => "Not in a git repository".to_owned(),
        }
    }

    /// Whether nothing is listed: no repository has changes.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.repositories
            .iter()
            .all(|repository| repository.changes.is_clean())
    }

    /// The list, a line at a time: in a list of several, each
    /// repository's heading over its sections; each section that has
    /// files, under its heading.
    #[must_use]
    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for (index, repository) in self.repositories.iter().enumerate() {
            if self.several {
                lines.push(Line::Repository(index));
            }
            let changes = &repository.changes;
            for (section, files) in [
                (Section::Conflicted, &changes.conflicted),
                (Section::Staged, &changes.staged),
                (Section::Unstaged, &changes.unstaged),
            ] {
                if files.is_empty() {
                    continue;
                }
                lines.push(Line::Heading {
                    repository: index,
                    section,
                    count: files.len(),
                });
                lines.extend(files.iter().map(|file| Line::File {
                    repository: index,
                    section,
                    file: file.clone(),
                }));
            }
        }
        lines
    }

    /// The line of `lines` that a file selected before is on now: in its
    /// repository (by root), in the same section if it is still there,
    /// else in another (it was staged).
    #[must_use]
    pub fn line_of(
        lines: &[Line],
        list: &Self,
        root: &str,
        section: Section,
        path: &str,
    ) -> Option<usize> {
        let at = |same_section: bool| {
            lines.iter().position(|line| match line {
                Line::File {
                    repository,
                    section: each,
                    file,
                } => {
                    list.repositories
                        .get(*repository)
                        .is_some_and(|repository| repository.root() == root)
                        && file.path == path
                        && (!same_section || *each == section)
                }
                _ => false,
            })
        };
        at(true).or_else(|| at(false))
    }
}

/// The repository (by place in `repositories`) of the window's folder at
/// place `folder`, if it is in one.
#[must_use]
pub fn repository_of_folder(repositories: &[Repository], folder: usize) -> Option<usize> {
    repositories
        .iter()
        .position(|repository| repository.folders.contains(&folder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{Head, Kind};

    fn file(path: &str) -> File {
        File {
            path: path.to_owned(),
            from: None,
            kind: Kind::Modified,
        }
    }

    fn status(root: &str, branch: &str, unstaged: &[&str]) -> Changes {
        Changes {
            repository: true,
            root: root.to_owned(),
            head: Head {
                commit: Some("0123456789".to_owned()),
                branch: Some(branch.to_owned()),
                ..Head::default()
            },
            unstaged: unstaged.iter().map(|path| file(path)).collect(),
            ..Changes::default()
        }
    }

    #[test]
    fn folders_of_one_repository_are_one_heading() {
        let none = Changes::default();
        let found = repositories(&[
            Some(status("/w/api", "main", &["a.rs"])),
            Some(none),
            None,
            Some(status("/w/api", "main", &["a.rs"])),
            Some(status("/x/api", "dev", &[])),
        ]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].folders, vec![0, 3]);
        assert_eq!(found[0].title, "api - w");
        assert_eq!(found[1].title, "api - x");
        assert_eq!(found[1].folders, vec![4]);
        assert_eq!(found[0].summary(), "main, 1 changed");
        assert_eq!(found[1].summary(), "dev, nothing changed");
    }

    #[test]
    fn summary_is_the_macs() {
        let mut changes = status("/r", "main", &["a", "b"]);
        changes.staged = vec![file("a")];
        changes.conflicted = vec![file("c")];
        changes.head.ahead = 2;
        changes.head.behind = 1;
        assert_eq!(
            summary(&changes).unwrap(),
            "main, 2 ahead, 1 behind, 1 conflict, 3 changed"
        );
        changes.head.branch = None;
        changes.conflicted.clear();
        assert!(summary(&changes).unwrap().starts_with("at 0123456, "));
        changes.head.commit = None;
        assert!(
            summary(&changes)
                .unwrap()
                .starts_with("at , no commits yet")
        );
        assert_eq!(summary(&Changes::default()), None);
    }

    #[test]
    fn several_are_listed_by_repository_and_one_is_chosen() {
        let mut list = ChangesList::default();
        let found = repositories(&[
            Some(status("/w/api", "main", &["a.rs"])),
            Some(status("/w/web", "dev", &[])),
        ]);
        list.update(found.clone(), Some("/w/web"));
        assert_eq!(list.chosen, Some(1));
        assert_eq!(list.head(), "Commits go to web");
        let lines = list.lines();
        assert_eq!(lines[0], Line::Repository(0));
        assert_eq!(
            lines[1],
            Line::Heading {
                repository: 0,
                section: Section::Unstaged,
                count: 1
            }
        );
        assert!(matches!(&lines[2], Line::File { repository: 0, file, .. } if file.path == "a.rs"));
        assert_eq!(lines[3], Line::Repository(1));
        assert_eq!(lines.len(), 4);
        // The one chosen stays chosen, wherever it goes.
        list.choose(0);
        let mut turned = found.clone();
        turned.reverse();
        list.update(turned, Some("/w/web"));
        assert_eq!(list.chosen().unwrap().root(), "/w/api");
        // Gone, the folder in front's is.
        list.update(vec![found[1].clone()], Some("/w/web"));
        assert_eq!(list.chosen, Some(0));
        list.update(Vec::new(), None);
        assert_eq!(list.chosen, None);
        assert_eq!(
            list.head(),
            "No folder of this window is in a git repository"
        );
    }

    #[test]
    fn a_list_of_one_has_no_repository_heading() {
        let mut list = ChangesList::default();
        list.update_one(status("/w/api", "main", &["a.rs"]));
        assert_eq!(list.chosen, Some(0));
        assert_eq!(list.head(), "main");
        assert!(
            !list
                .lines()
                .iter()
                .any(|line| matches!(line, Line::Repository(_)))
        );
        list.update_one(Changes::default());
        assert_eq!(list.head(), "Not in a git repository");
        assert!(list.is_clean());
    }

    #[test]
    fn a_file_keeps_its_line_as_it_moves() {
        let mut list = ChangesList::default();
        let mut api = status("/w/api", "main", &["a.rs"]);
        api.staged = vec![file("b.rs")];
        list.update(
            repositories(&[Some(status("/w/web", "dev", &["a.rs"])), Some(api)]),
            None,
        );
        let lines = list.lines();
        let at = ChangesList::line_of(&lines, &list, "/w/api", Section::Unstaged, "a.rs");
        assert!(matches!(
            &lines[at.unwrap()],
            Line::File { repository: 1, .. }
        ));
        // Staged since: found in the other section.
        let at = ChangesList::line_of(&lines, &list, "/w/api", Section::Unstaged, "b.rs");
        assert!(matches!(
            &lines[at.unwrap()],
            Line::File {
                section: Section::Staged,
                ..
            }
        ));
        assert_eq!(
            ChangesList::line_of(&lines, &list, "/w/x", Section::Unstaged, "a.rs"),
            None
        );
    }

    #[test]
    fn a_folders_repository_is_found() {
        let found = repositories(&[
            Some(status("/w/api", "main", &[])),
            Some(status("/w/web", "dev", &[])),
            Some(status("/w/api", "main", &[])),
        ]);
        assert_eq!(repository_of_folder(&found, 2), Some(0));
        assert_eq!(repository_of_folder(&found, 1), Some(1));
        assert_eq!(repository_of_folder(&found, 5), None);
    }
}
