//! A look's calls put to the language servers (`[look] servers`, or
//! `flow.start`'s `servers`).
//!
//! Flow follows a call by the name it calls, which can lead to the
//! wrong function of that name, or to one of the folder's when the call
//! is a library's. A server knows better. Once a look is done, each call
//! on its paths that was followed by name or by import is put to the
//! server of its file (`textDocument/definition`), and the look is made
//! again with what they said (`calls`): a call then goes where its
//! server says and nowhere else, and one the server says goes out of
//! the folder is not followed. A call the server could not answer is
//! still followed by name.
//!
//! The servers are the main thread's, so this is done there, a step
//! each time the look is asked how it is getting on (`flow.poll`). The
//! look is not done until every answer is in or the servers have had
//! [`WAIT`]. A file that is not open is opened for the asking and
//! closed after; one that is open is asked about as it is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use drift_flow::{Found, HopKind, Resolved};
use serde_json::{Value, json};

use crate::{CommandError, Engine};

/// How long the servers have, from the first question.
const WAIT: Duration = Duration::from_secs(30);
/// The most calls put to them for one look.
const MOST_ASKED: usize = 400;

/// Where a look is in putting its calls to the servers.
pub(crate) enum Pass {
    /// Once the look is done: started again from `args`.
    Wanted { args: Value },
    /// The questions are out.
    Asking {
        args: Value,
        root: PathBuf,
        /// Each request, and the call it is about, by its whole path.
        asked: BTreeMap<u64, (String, u32, u32)>,
        /// The documents opened to ask about, to close.
        opened: Vec<u64>,
        since: Instant,
        calls: Vec<Value>,
        count: usize,
        answered: usize,
    },
    /// The look there is now was made with what they said.
    Done { asked: usize, answered: usize },
}

impl Pass {
    /// Whether the look is still to wait for it.
    pub(crate) fn pending(&self) -> bool {
        !matches!(self, Self::Done { .. })
    }

    /// As `flow.poll` says it.
    pub(crate) fn described(&self) -> Value {
        match self {
            Self::Wanted { .. } => json!({"asking": true, "asked": 0, "answered": 0}),
            Self::Asking {
                count, answered, ..
            } => json!({"asking": true, "asked": count, "answered": answered}),
            Self::Done { asked, answered } => {
                json!({"asking": false, "asked": asked, "answered": answered})
            }
        }
    }
}

/// Takes look `flow`'s pass a step on, if it has one.
pub(crate) fn advance(engine: &mut Engine, flow: u64) -> Result<(), CommandError> {
    let Some((_, look)) = engine.flows.get_mut(&flow) else {
        return Ok(());
    };
    let Some(pass) = look.servers.take() else {
        return Ok(());
    };
    let pass = match pass {
        Pass::Wanted { args } => {
            let done = look
                .shared
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .done;
            if done {
                let root = look.root.clone();
                let sites = {
                    let progress = look
                        .shared
                        .progress
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if progress.cancelled {
                        Vec::new()
                    } else {
                        sites(&progress.found)
                    }
                };
                ask(engine, args, &root, &sites)
            } else {
                Pass::Wanted { args }
            }
        }
        Pass::Asking {
            args,
            root,
            mut asked,
            opened,
            since,
            mut calls,
            count,
            mut answered,
        } => {
            engine.lsp_pump_now();
            let requests: Vec<u64> = asked.keys().copied().collect();
            for request in requests {
                let Some(answer) = engine.lsp_kept_answer(request) else {
                    continue;
                };
                let Some((path, line, column)) = asked.remove(&request) else {
                    continue;
                };
                let Some(places) = answer.filter(|places| !places.is_empty()) else {
                    continue;
                };
                answered += 1;
                for (to, to_line, to_column) in places {
                    let inside = Path::new(&to).starts_with(&root);
                    calls.push(json!({
                        "path": path,
                        "line": line,
                        "column": column,
                        "to": inside.then(|| json!({"path": to, "line": to_line, "column": to_column})),
                    }));
                }
            }
            if asked.is_empty() || since.elapsed() >= WAIT {
                let left: Vec<u64> = asked.keys().copied().collect();
                engine.lsp_forget_kept(&left);
                close(engine, &opened);
                if !calls.is_empty() {
                    let mut again = args;
                    again["calls"] = Value::Array(calls);
                    again["servers"] = json!(false);
                    let (_, mut made, _) = crate::flow::begin(engine, again)?;
                    made.servers = Some(Pass::Done {
                        asked: count,
                        answered,
                    });
                    if let Some((_, look)) = engine.flows.get_mut(&flow) {
                        *look = made;
                    }
                    return Ok(());
                }
                Pass::Done {
                    asked: count,
                    answered,
                }
            } else {
                Pass::Asking {
                    args,
                    root,
                    asked,
                    opened,
                    since,
                    calls,
                    count,
                    answered,
                }
            }
        }
        done @ Pass::Done { .. } => done,
    };
    if let Some((_, look)) = engine.flows.get_mut(&flow) {
        look.servers = Some(pass);
    }
    Ok(())
}

/// The calls on `found`'s paths that were followed by name or by
/// import: each file's, with the line and the column of the name called.
fn sites(found: &Found) -> Vec<(String, u32, u32)> {
    let mut sites: Vec<(String, u32, u32)> = Vec::new();
    for path in &found.paths {
        for hop in &path.hops {
            if !matches!(hop.kind, HopKind::Calls | HopKind::Returns)
                || !matches!(
                    hop.resolved,
                    Resolved::Name { .. } | Resolved::Import { .. }
                )
            {
                continue;
            }
            let names = [hop.to.as_deref(), hop.from.as_deref()];
            let Some(column) = names
                .into_iter()
                .flatten()
                .filter(|name| !name.is_empty())
                .find_map(|name| name_column(&hop.text, hop.indent, hop.at.column, name))
            else {
                continue;
            };
            let site = (hop.file.clone(), hop.at.line, column);
            if !sites.contains(&site) {
                sites.push(site);
            }
            if sites.len() >= MOST_ASKED {
                return sites;
            }
        }
    }
    sites
}

/// Where on its line `name` is called, in UTF-16 units: the first time
/// it is, at or after `column`, in `text`, which is the line from
/// `indent` on.
pub(crate) fn name_column(text: &str, indent: u32, column: u32, name: &str) -> Option<u32> {
    // From the call's own place on.
    let mut units = 0;
    let mut start = text.len();
    for (at, character) in text.char_indices() {
        if indent + units >= column {
            start = at;
            break;
        }
        units += u32::try_from(character.len_utf16()).unwrap_or(1);
    }
    let word =
        |character: char| character.is_alphanumeric() || character == '_' || character == '$';
    let mut from = start;
    while let Some(found) = text[from..].find(name) {
        let at = from + found;
        let end = at + name.len();
        let before = text[..at].chars().next_back();
        let after = text[end..].trim_start().chars().next();
        if !before.is_some_and(word)
            && !text[end..].chars().next().is_some_and(word)
            && matches!(after, Some('(' | '!' | '<' | '`'))
        {
            let units = text[..at].encode_utf16().count();
            return Some(indent + u32::try_from(units).ok()?);
        }
        from = end;
    }
    None
}

/// Puts `sites` to their servers, and says where that leaves the pass.
fn ask(engine: &mut Engine, args: Value, root: &Path, sites: &[(String, u32, u32)]) -> Pass {
    let mut asked = BTreeMap::new();
    let mut opened = Vec::new();
    let mut by_file: BTreeMap<&str, Vec<(u32, u32)>> = BTreeMap::new();
    for (file, line, column) in sites {
        by_file.entry(file).or_default().push((*line, *column));
    }
    for (file, places) in by_file {
        let Ok(path) = drift_buffer::file::real_path(root.join(file)) else {
            continue;
        };
        let open = engine
            .documents
            .values()
            .find(|document| document.path() == Some(path.as_path()))
            .map(|document| document.id);
        let id = match open {
            Some(id) => id,
            None => {
                let Ok(info) =
                    crate::commands::doc_open(engine, json!({"path": path.to_string_lossy()}))
                else {
                    continue;
                };
                let Some(id) = info["id"].as_u64() else {
                    continue;
                };
                opened.push(id);
                id
            }
        };
        let served = engine
            .lsp_attach(id)
            .is_ok_and(|attached| !attached["server"].is_null());
        if !served {
            continue;
        }
        let whole = path.to_string_lossy().into_owned();
        for (line, column) in places {
            if let Ok(request) = engine.lsp_ask_definition(id, u64::from(line), u64::from(column)) {
                asked.insert(request, (whole.clone(), line, column));
            }
        }
    }
    if asked.is_empty() {
        close(engine, &opened);
        return Pass::Done {
            asked: 0,
            answered: 0,
        };
    }
    Pass::Asking {
        args,
        root: drift_buffer::file::real_path(root).unwrap_or_else(|_| root.to_path_buf()),
        count: asked.len(),
        asked,
        opened,
        since: Instant::now(),
        calls: Vec::new(),
        answered: 0,
    }
}

/// Closes the documents opened to ask about.
fn close(engine: &mut Engine, opened: &[u64]) {
    for id in opened {
        engine.lsp_closing(*id);
        engine.remove(*id);
    }
}

#[cfg(test)]
mod tests {
    use super::name_column;

    #[test]
    fn the_name_called_is_found_after_the_call_begins() {
        // `    rows = db.search(term)`, shown from column 4.
        assert_eq!(
            name_column("rows = db.search(term)", 4, 11, "search"),
            Some(14)
        );
        assert_eq!(
            name_column("search = db.search(term)", 0, 9, "search"),
            Some(12)
        );
        assert_eq!(name_column("x = researcher(1)", 0, 4, "search"), None);
        assert_eq!(name_column("é = run (1)", 0, 4, "run"), Some(4));
    }
}
