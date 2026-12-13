//! A line of JSON per proposal and one response per decision. No edits
//! are applied. A client must present any passing proposal for review.
use std::{
    collections::HashSet,
    io::{self, BufRead as _, Read as _, Write as _},
    path::Path,
};

use serde_json::json;

use crate::{
    agent_hook::{self, Event},
    git::Repo,
    sha256,
};

fn diff(path: &str, base: &str, content: &str) {
    let before = base.split_inclusive('\n').collect::<Vec<_>>();
    let after = content.split_inclusive('\n').collect::<Vec<_>>();
    let start = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let end = before[start..]
        .iter()
        .rev()
        .zip(after[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let left = &before[start..before.len() - end];
    let right = &after[start..after.len() - end];
    eprintln!(
        "--- HEAD/{path}\n+++ proposal/{path}\n@@ -{},{} +{},{} @@",
        start + 1,
        left.len(),
        start + 1,
        right.len()
    );
    for (sign, lines) in [('-', left), ('+', right)] {
        for line in lines {
            let safe: String = line
                .trim_end_matches('\n')
                .chars()
                .map(|c| {
                    if c.is_control() && c != '\t' {
                        '�'
                    } else {
                        c
                    }
                })
                .collect();
            eprintln!("{sign}{safe}");
            if !line.ends_with('\n') {
                eprintln!("\\ No newline at end of file");
            }
        }
    }
}

struct Session {
    path: String,
    revision: String,
    seen: HashSet<String>,
    remaining: u8,
    last: Option<String>,
    show: bool,
}

impl Session {
    fn stop(&self, repo: &Repo, state: &str, code: i32) -> i32 {
        println!(
            "{}",
            json!({"schema":1,"state":state,"decision":"stop","review":true})
        );
        self.escalate(repo);
        code
    }

    fn escalate(&self, repo: &Repo) {
        if self.show
            && let Some(proposal) = &self.last
        {
            let spec = format!("{}:{}", self.revision, self.path);
            if let Ok(bytes) = repo
                .local_reader()
                .run(repo.root(), &["cat-file", "blob", &spec])
                && let Ok(base) = std::str::from_utf8(&bytes)
            {
                diff(&self.path, base, proposal);
            }
        }
    }

    fn run(&mut self, repo: &Repo) -> i32 {
        let mut stdin = io::stdin().lock();
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match stdin.by_ref().take(1_048_577).read_until(b'\n', &mut buf) {
                Ok(0) => return self.stop(repo, "cancelled", 3),
                Ok(1..=1_048_576) => (),
                _ => return self.stop(repo, "invalid_input", 2),
            }
            let Ok(event) = serde_json::from_slice::<Event>(&buf) else {
                return self.stop(repo, "invalid_input", 2);
            };
            if event.event == "cancelled" {
                return self.stop(repo, "cancelled", 3);
            }
            if event.schema != 1 || event.event != "proposed" {
                return self.stop(repo, "unsupported", 2);
            }
            if self.seen.is_empty() {
                self.path.clone_from(&event.path);
                self.revision.clone_from(&event.revision);
            }
            if event.revision != self.revision
                || repo.commit_of("HEAD").as_ref() != Ok(&self.revision)
            {
                return self.stop(repo, "base_changed", 2);
            }
            if event.path != self.path {
                return self.stop(repo, "scope_changed", 2);
            }
            let Some(content) = event.content.as_ref() else {
                return self.stop(repo, "invalid_input", 2);
            };
            if !self.seen.insert(sha256::hex(content.as_bytes())) {
                return self.stop(repo, "repeated", 1);
            }
            let mut answer = match agent_hook::assess(repo, &event) {
                Ok(answer) => answer,
                Err(why) => return self.stop(repo, why, 2),
            };
            let state = if answer["decision"] == "allow" {
                "passed"
            } else if self.remaining == 0 {
                "exhausted"
            } else {
                "retry"
            };
            answer["state"] = json!(state);
            answer["retries_left"] = json!(self.remaining);
            answer["review"] = json!(state == "exhausted");
            println!("{answer}");
            if state == "passed" {
                return 0;
            }
            self.last = event.content;
            if state == "exhausted" {
                self.escalate(repo);
                return 1;
            }
            self.remaining -= 1;
            if io::stdout().flush().is_err() {
                return 2;
            }
        }
    }
}

pub(crate) fn main(args: &[String]) -> i32 {
    let [key, count, options @ ..] = args else {
        return 2;
    };
    let Ok(remaining) = count.parse::<u8>() else {
        return 2;
    };
    if key != "--retries" || remaining > 10 || !(options.is_empty() || options == ["--show-diff"]) {
        return 2;
    }
    let Some(repo) = Repo::discover(Path::new(".")) else {
        return 2;
    };
    Session {
        path: String::new(),
        revision: String::new(),
        seen: HashSet::new(),
        remaining,
        last: None,
        show: !options.is_empty(),
    }
    .run(&repo)
}
