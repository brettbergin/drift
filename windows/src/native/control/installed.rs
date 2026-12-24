//! Feature lifetimes belong to the editor, never to a project. An
//! executable or permission change gets a new job and a fresh token.
use super::*;
use drift_shell::feature_programs::{Backoff, Program};
use std::{
    collections::BTreeMap,
    os::windows::io::OwnedHandle,
    process::Child,
    time::{Duration, Instant},
};

struct Running {
    child: Child,
    _job: OwnedHandle,
    since: Instant,
    token: String,
    error: Receiver<String>,
}
struct Entry {
    program: Program,
    running: Option<Running>,
    next: Instant,
    wait: f64,
}
impl Entry {
    fn stop(&mut self, local: &mut LocalControl) {
        if let Some(r) = self.running.take() {
            local.server.forget(&r.token);
            // The last job handle kills any surviving descendants.
            drop(r);
        }
    }
    fn poll(&mut self, address: &str, local: &mut LocalControl) -> Option<String> {
        let now = Instant::now();
        let backoff = Backoff::default();
        if let Some(r) = self.running.as_mut() {
            if matches!(r.child.try_wait(), Ok(None)) {
                return None;
            }
            let (after, wait, failed) = backoff.after(self.wait, r.since.elapsed().as_secs_f64());
            let why = r.error.try_recv().unwrap_or_default();
            self.stop(local);
            self.next = now + Duration::from_secs_f64(after);
            let first = self.wait == backoff.first;
            self.wait = wait;
            if failed && first {
                return Some(format!("{} stopped · {why}", self.program.name));
            }
        }
        if self.next > now {
            return None;
        }
        let token = local.allow(&self.program);
        match drift_kernel::start_feature(&self.program.folder, &self.program.run, address, &token)
        {
            Ok((mut child, job)) => {
                let (tx, error) = mpsc::channel();
                if let Some(mut stream) = child.stderr.take() {
                    std::thread::spawn(move || {
                        let mut last = vec![];
                        let mut buf = [0; 1024];
                        while let Ok(n) = stream.read(&mut buf) {
                            if n == 0 {
                                break;
                            }
                            last.extend_from_slice(&buf[..n]);
                            if last.len() > 2048 {
                                last.drain(..last.len() - 2048);
                            }
                        }
                        let line = String::from_utf8_lossy(&last)
                            .lines()
                            .last()
                            .unwrap_or_default()
                            .chars()
                            .take(160)
                            .collect::<String>();
                        let _ = tx.send(line);
                    });
                }
                self.running = Some(Running {
                    child,
                    _job: job,
                    since: now,
                    token,
                    error,
                });
                None
            }
            Err(reason) => {
                local.server.forget(&token);
                let (delay, next, _) = backoff.after(self.wait, 0.);
                self.wait = next;
                self.next = now + Duration::from_secs_f64(delay);
                (delay == backoff.first)
                    .then(|| format!("Could not start {} · {reason}", self.program.name))
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Installed {
    entries: BTreeMap<String, Entry>,
    checked: Option<Instant>,
    warnings: Vec<String>,
}
impl Installed {
    pub fn reset(&mut self, local: &mut LocalControl) {
        for e in self.entries.values_mut() {
            e.stop(local);
        }
        local.settings.clear();
        *self = Self::default();
    }
    pub fn poll(&mut self, e: &mut Editor, local: &mut LocalControl, address: &str) -> bool {
        let mut dirty = false;
        if !e.options.features {
            if !self.entries.is_empty() {
                self.reset(local);
                dirty = true;
            }
            return dirty;
        }
        if self
            .checked
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(1300))
        {
            self.checked = Some(Instant::now());
            let Ok(data) = pipe::data() else {
                return false;
            };
            let dir = std::env::var_os("DRIFT_FEATURES_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| data.join("features"));
            if !dir.is_absolute() {
                return false;
            }
            let (programs, warnings) = local.discover(e, &dir, &data.join("features.toml"));
            if warnings != self.warnings {
                if let Some(why) = warnings.first() {
                    e.notice = why.clone();
                    dirty = true;
                }
                self.warnings = warnings;
            }
            self.entries.retain(|name, entry| {
                let keep = programs.iter().any(|p| {
                    p.name == *name
                        && p.id == entry.program.id
                        && p.run == entry.program.run
                        && p.permissions == entry.program.permissions
                        && p.folder == entry.program.folder
                });
                if !keep {
                    entry.stop(local);
                }
                keep
            });
            for program in programs {
                self.entries
                    .entry(program.name.clone())
                    .or_insert_with(|| Entry {
                        program,
                        running: None,
                        next: Instant::now(),
                        wait: Backoff::default().first,
                    });
            }
        }
        for entry in self.entries.values_mut() {
            if let Some(why) = entry.poll(address, local) {
                e.notice = why;
                dirty = true;
            }
        }
        dirty
    }
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = vec![];
        for entry in self.entries.values() {
            let p = &entry.program;
            let permissions = p.permissions.as_ref().map_or_else(
                || "all supported commands".to_owned(),
                |set| set.iter().map(|v| v.word()).collect::<Vec<_>>().join(", "),
            );
            rows.push(
                Row::new(
                    format!(
                        "{} · {}",
                        p.id,
                        if entry.running.is_some() {
                            "Running"
                        } else {
                            "Restart pending"
                        }
                    ),
                    permissions,
                )
                .at(p.folder.join("feature.toml"), 0, 0),
            );
        }
        for warning in &self.warnings {
            rows.push(Row::new(warning, "Feature warning"));
        }
        rows
    }
}
