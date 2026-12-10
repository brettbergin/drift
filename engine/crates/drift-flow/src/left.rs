//! What a folder leaves out of its ways: code kept in it that is not
//! its own.
//!
//! A folder often holds someone else's code beside its own: packages
//! copied in (`vendor/`, `thirdparty/`), or installed in place
//! (`node_modules/`). Counted as the folder's, each is a crowd of ways
//! of doing everything, and the packages it imports are read as if
//! the folder asked for them. So three things leave it out, and only
//! these: the census over capabilities (`crate::ways`: such a file has
//! no way, and is counted in no capability), the functions an effect
//! summary lists and counts, and the finding of the packages a folder
//! imports (`crate::packages`).
//!
//! Nothing else does. Such a file is read like any other; a look
//! follows data into it and out of it; a call into it is a call; and
//! a requirement is checked in it as anywhere, unless the requirement
//! itself says where it holds (`only_in`). To leave a file out of a
//! look is another thing, and is not said here.
//!
//! The rule, in the order it is asked:
//!
//! 1. A path the folder says is its own is never left out: an entry
//!    of `ignore` that starts with `!` (`"!app/vendor/**"`).
//! 2. A path an entry of `ignore` names is left out: a glob from the
//!    folder, as `only_in` writes one (`"thirdparty/**"`,
//!    `"lib/generated"`).
//! 3. A path under a directory called `node_modules`, `vendor`,
//!    `third_party` or `thirdparty`, at any depth, is left out: drift
//!    takes a directory of such a name to be someone else's code
//!    unless the folder says it is its own (1).

use crate::catalog::Project;
use crate::only::glob;

/// The names of directories taken to hold someone else's code.
pub const KEPT_FOR_OTHERS: [&str; 4] = ["node_modules", "vendor", "third_party", "thirdparty"];

/// What a folder leaves out of its ways. The default leaves nothing
/// out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// The globs the folder says to leave out.
    ignore: Vec<String>,
    /// The globs the folder says are its own.
    own: Vec<String>,
    /// Whether directories of the usual names are left out.
    usual: bool,
}

impl Left {
    /// What the folder whose rules are `project` leaves out: what it
    /// says (`ignore`), and the directories of the usual names. A
    /// folder with no rules leaves out those directories.
    #[must_use]
    pub fn of(project: Option<&Project>) -> Self {
        let mut left = Self {
            usual: true,
            ..Self::default()
        };
        for entry in project.map(Project::ignore).unwrap_or_default() {
            let entry = entry.trim();
            match entry.strip_prefix('!') {
                Some(own) => left.own.push(own.trim().to_string()),
                None => left.ignore.push(entry.to_string()),
            }
        }
        left
    }

    /// Whether `path`, from the folder, is left out.
    #[must_use]
    pub fn out(&self, path: &str) -> bool {
        if self.own.iter().any(|pattern| glob(pattern, path)) {
            return false;
        }
        if self.ignore.iter().any(|pattern| glob(pattern, path)) {
            return true;
        }
        self.usual && {
            let mut names: Vec<&str> = path.split(['/', '\\']).collect();
            // The last is the file's own name.
            names.pop();
            names.iter().any(|name| KEPT_FOR_OTHERS.contains(name))
        }
    }

    /// Whether anything can be left out.
    #[must_use]
    pub fn any(&self) -> bool {
        self.usual || !self.ignore.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(text: &str) -> Left {
        let project = Project::parse(text).unwrap();
        Left::of(Some(&project))
    }

    #[test]
    fn a_folder_leaves_out_what_it_says_and_directories_kept_for_others() {
        let left = left("ignore = [\"thirdparty/**\", \"lib/generated\"]\n");
        assert!(left.out("thirdparty/six.py"));
        assert!(left.out("lib/generated/api.py"));
        assert!(!left.out("lib/app.py"));
        // The usual names, at any depth, with nothing said.
        assert!(left.out("web/node_modules/left-pad/index.js"));
        assert!(left.out("vendor/github.com/acme/kit/kit.go"));
        assert!(left.out("src/third_party/zlib/inflate.c"));
        // A file of such a name is a file.
        assert!(!left.out("app/vendor.py"));
        assert!(!left.out("vendor"));
    }

    #[test]
    fn a_directory_the_folder_says_is_its_own_stays_whatever_it_is_called() {
        let left = left("ignore = [\"!app/vendor/**\", \"app/vendor/old/**\"]\n");
        assert!(!left.out("app/vendor/models.py"));
        // Its own first: nothing under it is left out after.
        assert!(!left.out("app/vendor/old/models.py"));
        assert!(left.out("vendor/six.py"));
    }

    #[test]
    fn an_entry_that_names_nothing_is_refused() {
        for text in ["ignore = [\"\"]\n", "ignore = [\" ! \"]\n"] {
            let Err(why) = Project::parse(text) else {
                panic!("{text} is read");
            };
            assert!(why.contains("ignore"), "{why}");
        }
        assert!(Project::parse("ignore = \"vendor\"\n").is_err());
    }

    #[test]
    fn with_no_rules_the_usual_directories_are_left_out_and_by_default_nothing_is() {
        assert!(Left::of(None).out("node_modules/a/index.js"));
        assert!(!Left::of(None).out("src/a.js"));
        assert!(!Left::default().out("node_modules/a/index.js"));
        assert!(!Left::default().any());
    }
}
