//! Link only locations resolved against the checked proposal or an allowed
//! committed source. Never open a path supplied by a tool on the local disk.
use regex::Regex;
use serde_json::{Value, json};
use std::{path::Path, sync::LazyLock};

#[derive(Default)]
pub(super) struct Locations(Vec<Value>);

impl Locations {
    pub fn add(&mut self, prefix: &str, label: &str, path: &str, line: usize, source: &str) {
        if line == 0 || self.0.len() >= 32 {
            return;
        }
        let first = line.saturating_sub(6).max(1);
        let lines: Vec<_> = source.lines().skip(first - 1).take(13).collect();
        if line - first >= lines.len() {
            return;
        }
        // Bound the size even for generated files with very long lines.
        let (first, text) = if lines.iter().map(|s| s.len()).sum::<usize>() > 8192 {
            (line, lines[line - first].chars().take(2048).collect())
        } else {
            (first, lines.join("\n"))
        };
        self.0.push(json!({
            "offset":prefix.encode_utf16().count(), "label":label,
            "path":path, "line":line, "first":first, "text":text
        }));
    }

    pub fn into_values(self) -> Vec<Value> {
        self.0
    }

    pub fn command(
        log: &str,
        root: &Path,
        mut resolve: impl FnMut(&str) -> Option<String>,
    ) -> Self {
        // Compiler / linter path:line[:column], Python tracebacks and
        // TypeScript path(line,column). Match whole paths, never suffixes.
        static LOCATION: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
            r#"(?m)(?:^|[\s\[\(])(?:(?:File )?"([^"\r\n]+)", line ([0-9]+)|([^\s:"'(),\[\]]+)(?::([0-9]+)(?::[0-9]+)?|\(([0-9]+),[0-9]+\)))"#
        ).unwrap()
        });
        let mut result = Self::default();
        for capture in LOCATION.captures_iter(log).take(128) {
            let Some(file) = capture.get(1).or_else(|| capture.get(3)) else {
                continue;
            };
            let Some(line) = [2, 4, 5]
                .into_iter()
                .find_map(|i| capture.get(i)?.as_str().parse::<usize>().ok())
            else {
                continue;
            };
            let name = file.as_str();
            let path = if Path::new(name).is_absolute() {
                let Some(relative) = Path::new(name)
                    .strip_prefix(root)
                    .ok()
                    .and_then(Path::to_str)
                else {
                    continue;
                };
                relative
            } else {
                name.strip_prefix("./").unwrap_or(name)
            };
            if line == 0 || line > 65537 || !super::workspace::files::safe(path) {
                continue;
            }
            if let Some(source) = resolve(path) {
                let begin = file.start();
                result.add(
                    &log[..begin],
                    &log[begin..capture.get(0).unwrap().end()],
                    path,
                    line,
                    &source,
                );
                if result.0.len() == 32 {
                    break;
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jumps_use_utf16_offsets_and_never_open_arbitrary_paths() {
        let output = "💥 ./a.py:2:4 error\n  File \"/copy/a.py\", line 1, in f\na.py(3,8): error\n../a.py:1\n/etc/a.py:1\na.py:99\na.py:0\n.env:1";
        let places = Locations::command(output, Path::new("/copy"), |p| {
            assert_eq!(p, "a.py");
            Some("a\nb\nc\n".into())
        })
        .into_values();
        assert_eq!(places.len(), 3);
        assert_eq!(places[0]["offset"], 3);
        assert_eq!(places[0]["label"], "./a.py:2:4");
        assert_eq!(places[1]["line"], 1);
        assert_eq!(places[2]["line"], 3);
    }
}
