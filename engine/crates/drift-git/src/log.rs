//! Commits as the log lists them, and the shape of their graph.

use serde::Serialize;

/// One commit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Commit {
    /// Its id, whole.
    pub id: String,
    /// The commits it was made on top of: none for the first, two or
    /// more for a merge.
    pub parents: Vec<String>,
    /// Who wrote it.
    pub author: String,
    /// Their address.
    pub email: String,
    /// When it was written, in seconds since 1970.
    pub time: i64,
    /// The names that point at it, as git writes them: `HEAD -> main`,
    /// `tag: v1`, `origin/main`.
    pub refs: Vec<String>,
    /// The first line of its message.
    pub subject: String,
}

/// What separates the parts of a commit, and one commit from the next,
/// in what git is asked to print: characters no message holds.
pub(crate) const PART: char = '\u{1f}';
pub(crate) const END: char = '\u{1e}';

/// What `git log` is told to print for each commit.
pub(crate) const FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e";

/// Reads what `git log` printed when told [`FORMAT`].
pub(crate) fn parse(printed: &[u8]) -> Vec<Commit> {
    String::from_utf8_lossy(printed)
        .split(END)
        .filter_map(|record| {
            let mut parts = record.trim_start_matches('\n').split(PART);
            let id = parts.next().filter(|id| !id.is_empty())?.to_string();
            let words = |text: &str, between: &str| -> Vec<String> {
                text.split(between)
                    .filter(|word| !word.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            Some(Commit {
                id,
                parents: words(parts.next()?, " "),
                author: parts.next()?.to_string(),
                email: parts.next()?.to_string(),
                time: parts.next()?.parse().unwrap_or(0),
                refs: words(parts.next()?, ", "),
                subject: parts.next()?.to_string(),
            })
        })
        .collect()
}

/// Where one commit sits in a drawing of the graph, and the lines at
/// its row. A column is a line of history; columns count from 0 at the
/// left.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct GraphRow {
    /// The column the commit is drawn in.
    pub column: usize,
    /// The columns whose lines come down into the commit.
    pub joins: Vec<usize>,
    /// The columns whose lines pass the commit by, top to bottom.
    pub through: Vec<usize>,
    /// The columns lines go on down in from the commit: one for each
    /// of its parents.
    pub forks: Vec<usize>,
}

/// The graph of `commits`, which are in the order they are listed in:
/// every commit before its parents. A row to a commit.
///
/// A line keeps its column from where it starts to the commit it is
/// waiting for. A commit's first parent carries its line straight on
/// down; another parent takes the line already waiting for it, or a
/// free column. Lines waiting for the same commit meet at it, and it is
/// drawn in the leftmost of them.
#[must_use]
pub fn graph(commits: &[Commit]) -> Vec<GraphRow> {
    graph_from(&[], commits).0
}

/// The graph of `commits` where they follow others already drawn:
/// `waiting` is the commit each column's line was waiting for under the
/// last of those, none for a column with no line in it. With the rows,
/// what is waited for under the last of these, to go on from: so a log
/// read a page at a time is drawn as it would be read at once.
#[must_use]
pub fn graph_from(
    waiting: &[Option<String>],
    commits: &[Commit],
) -> (Vec<GraphRow>, Vec<Option<String>>) {
    // The commit each column's line is waiting for.
    let mut waiting: Vec<Option<&str>> = waiting.iter().map(Option::as_deref).collect();
    // The first column with no line in it, made if need be.
    fn free(waiting: &mut Vec<Option<&str>>) -> usize {
        waiting.iter().position(Option::is_none).unwrap_or_else(|| {
            waiting.push(None);
            waiting.len() - 1
        })
    }
    let rows = commits
        .iter()
        .map(|commit| {
            let joins: Vec<usize> = (0..waiting.len())
                .filter(|column| waiting[*column] == Some(commit.id.as_str()))
                .collect();
            let column = joins.first().copied().unwrap_or_else(|| free(&mut waiting));
            for join in &joins {
                waiting[*join] = None;
            }
            let through: Vec<usize> = (0..waiting.len())
                .filter(|other| waiting[*other].is_some())
                .collect();
            let mut forks = Vec::new();
            for (which, parent) in commit.parents.iter().enumerate() {
                let already = waiting
                    .iter()
                    .position(|awaited| *awaited == Some(parent.as_str()));
                let goes = match (which, already) {
                    // Straight on down, whoever else is waiting for it.
                    (0, _) => column,
                    (_, Some(already)) => already,
                    (_, None) => free(&mut waiting),
                };
                waiting[goes] = Some(parent.as_str());
                forks.push(goes);
            }
            forks.sort_unstable();
            forks.dedup();
            GraphRow {
                column,
                joins,
                through,
                forks,
            }
        })
        .collect();
    // Columns at the right with no line in them are not kept.
    while waiting.last() == Some(&None) {
        waiting.pop();
    }
    let waiting = waiting
        .into_iter()
        .map(|awaited| awaited.map(str::to_string))
        .collect();
    (rows, waiting)
}
