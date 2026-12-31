//! Small, read-only excerpts from the commit under review. Discovery
//! never reads a working file, follows a link, or expands the edit set.
use super::workspace::files;
use drift_chat::{Context, Request};
use drift_gate::{agent, git::Repo};
use std::cmp::Reverse;

const EACH: usize = 4096;
const README: usize = 8192;
const TOTAL: usize = 24 * 1024;
const MAX: usize = 6;

pub(super) fn discover(
    repo: &Repo,
    rev: &str,
    scope: &str,
    goal: &str,
    selected: &str,
) -> Vec<Context> {
    let Ok(names) = agent::scoped_catalog(repo, rev, scope) else {
        // A partial checkout or a very large listing must not prevent
        // a question with explicit attachments.
        return Vec::new();
    };
    collect(repo, rev, scope, goal, selected, &names)
}

pub(super) fn collect(
    repo: &Repo,
    rev: &str,
    scope: &str,
    goal: &str,
    selected: &str,
    names: &[String],
) -> Vec<Context> {
    let selected: Vec<_> = selected
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .take(8)
        .collect();
    let query = goal.to_lowercase();
    let mut words: Vec<_> = query
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| {
            w.len() >= 3
                && w.len() <= 128
                && ![
                    "what", "does", "this", "repo", "project", "the", "and", "for", "how", "can",
                    "are", "with", "from", "that", "file", "explain", "code", "where", "why",
                    "which", "please",
                ]
                .contains(w)
        })
        .take(24)
        .collect();
    words.sort_by_key(|w| Reverse(w.len()));
    let mut ranked = Vec::new();
    for path in names {
        if !files::inside(path, scope) || path.contains(',') || selected.contains(&path.as_str()) {
            continue;
        }
        let relative = path
            .strip_prefix(scope)
            .and_then(|s| s.strip_prefix('/'))
            .unwrap_or(path);
        let lower = relative.to_ascii_lowercase();
        let name = lower.rsplit('/').next().unwrap_or_default();
        let depth = lower.matches('/').count();
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        let readme = matches!(
            name,
            "readme" | "readme.md" | "readme.rst" | "readme.txt" | "readme.adoc"
        );
        let manifest = [
            "cargo.toml",
            "pyproject.toml",
            "package.json",
            "package.swift",
            "go.mod",
            "pom.xml",
            "build.gradle",
            "build.gradle.kts",
            "composer.json",
            "gemfile",
            "pubspec.yaml",
            "mix.exs",
            "cmakelists.txt",
            "setup.py",
        ]
        .contains(&name)
            || extension == "csproj";
        let source = [
            "rs", "swift", "m", "mm", "py", "js", "ts", "tsx", "jsx", "mjs", "cjs", "vue",
            "svelte", "go", "java", "kt", "scala", "cpp", "cc", "c", "h", "cs", "dart", "lua",
            "rb", "php", "ex", "exs", "zig", "sh", "html", "css", "sql",
        ]
        .contains(&extension);
        let matched = words.iter().any(|w| stem.contains(w));
        if !(readme || manifest || source || (matched && matches!(extension, "md" | "rst"))) {
            continue;
        }
        if name.contains(".min.") || name.ends_with(".d.ts") || name.ends_with(".generated.swift") {
            continue;
        }
        let priority = if name.len() > 3 && query.contains(name) {
            100
        } else if readme && depth == 0 {
            95
        } else if manifest && depth == 0 {
            90
        } else if matched {
            85
        } else if source
            && matches!(
                stem,
                "main" | "__main__" | "app" | "index" | "cli" | "lib" | "server" | "program"
            )
        {
            75
        } else if selected.iter().any(|p| {
            p.rsplit_once('/').is_some_and(|(dir, _)| {
                path.starts_with(dir) && path.as_bytes().get(dir.len()) == Some(&b'/')
            })
        }) {
            65
        } else if readme || manifest {
            55
        } else if words.iter().any(|w| lower.contains(w)) {
            50
        } else if lower.starts_with("src/") {
            40
        } else if lower.starts_with("test") || name.contains("test") {
            5
        } else {
            10
        };
        ranked.push((Reverse(priority), depth, path.len(), path, readme));
    }
    // Avoid sorting the whole tree. Leave room for invalid or oversized blobs.
    if ranked.len() > MAX * 2 {
        ranked.select_nth_unstable(MAX * 2);
        ranked.truncate(MAX * 2);
    }
    ranked.sort_unstable();
    let mut remaining = TOTAL;
    let mut result = Vec::new();
    for (_, _, _, path, readme) in ranked {
        if result.len() == MAX || remaining < 256 {
            break;
        }
        let Some(bytes) = repo.committed_file(rev, path, 256 * 1024) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        if text.contains('\0')
            || text.trim().is_empty()
            || text.starts_with("version https://git-lfs.github.com/spec/")
        {
            continue;
        }
        let limit = remaining.min(if readme { README } else { EACH });
        let text = excerpt(text, limit, &words);
        remaining -= text.len();
        result.push(Context {
            path: path.clone(),
            text,
        });
    }
    result
}

// Prefer the longest specific search term. Preserve original byte offsets
// by folding ASCII only. Unrelated excerpts start at the top of the file.
fn excerpt(text: String, limit: usize, terms: &[&str]) -> String {
    if text.len() <= limit {
        return text;
    }
    let lower = text.to_ascii_lowercase();
    let hit = terms
        .iter()
        .filter(|word| word.len() >= 4)
        .find_map(|word| lower.find(word))
        .unwrap_or(0);
    let mut start = 0;
    if hit >= limit - 132 {
        start = text.floor_char_boundary(hit.saturating_sub(limit / 3));
        if let Some(line) = text[start..hit].find('\n') {
            start += line + 1;
        }
    }
    let mut result = String::new();
    if start > 0 {
        result.push_str("...\n");
    }
    let body = &text[start..];
    let room = limit - result.len();
    if body.len() <= room {
        result.push_str(body);
    } else {
        let end = body.floor_char_boundary(room - 4);
        let line = body[..end]
            .rfind('\n')
            .filter(|i| *i > end / 2 && start + *i > hit)
            .unwrap_or(end);
        result.push_str(&body[..line]);
        result.push_str("\n...");
    }
    result
}

/// Keep explicit attachments ahead of automatic excerpts, including
/// when history or a repair fills most of the serialized request.
pub(super) fn fit(request: &mut Request) {
    while !request.project.is_empty()
        && serde_json::to_vec(request).is_ok_and(|bytes| bytes.len() > drift_chat::REQUEST_LIMIT)
    {
        request.project.pop();
    }
}

pub(super) fn label(project: &[Context]) -> Option<String> {
    (!project.is_empty()).then(|| {
        format!(
            "Project · {}",
            project
                .iter()
                .map(|c| c.path.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}
