//! Only commands from a user-selected task in workspace.profile can
//! reach this runner. Neither the chat helper nor the engine command
//! dispatcher has access to it.
use super::*;
use drift_shell::tasks;
use std::io::Read;
use std::sync::mpsc::{self, TryRecvError};

pub(crate) struct Console {
    name: String,
    folder: PathBuf,
    running: Option<Running>,
    output: String,
}
struct Running {
    child: std::process::Child,
    input: Option<mpsc::SyncSender<String>>,
    _job: std::os::windows::io::OwnedHandle,
    reader: mpsc::Receiver<Vec<u8>>,
    utf8: tasks::Joiner,
    terminal: tasks::TerminalText,
}
const LIMIT: usize = 256 * 1024;
impl Editor {
    pub fn task_running(&self) -> bool {
        self.consoles.iter().any(|c| c.running.is_some())
    }
    pub fn tasks(&mut self) -> Answer<Vec<tasks::Task>> {
        let workspace = self.workspace.ok_or("Open a project folder first.")?;
        let profile = self.run("workspace.profile", json!({"workspace":workspace}))?;
        let (list, indexing) = tasks::tasks(&profile);
        if list.is_empty() {
            return Err(if indexing {
                "Still indexing project tasks."
            } else {
                "No project tasks found."
            }
            .into());
        }
        Ok(list)
    }
    pub fn start_task(&mut self, task: &tasks::Task) -> Answer {
        if self.consoles.len() >= 16 && self.consoles.iter().all(|c| c.running.is_some()) {
            return Err("All 16 consoles are busy. Stop a task first.".into());
        }
        let folder = self
            .root
            .join(&task.folder)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !folder.starts_with(self.root.canonicalize().map_err(|e| e.to_string())?) {
            return Err("Task folder outside the project.".into());
        }
        let (mut child, job, mut pipe) =
            drift_kernel::project_task(&folder, &task.command).map_err(|e| e.to_string())?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or("Unable to open the task's input.")?;
        let (input, lines) = mpsc::sync_channel::<String>(16);
        std::thread::spawn(move || {
            use std::io::Write;
            for line in lines {
                if stdin.write_all(line.as_bytes()).is_err() {
                    break;
                }
            }
        });
        let (tx, reader) = mpsc::sync_channel(32);
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        self.cancel();
        if self.consoles.len() >= 16
            && let Some(i) = self.consoles.iter().position(|c| c.running.is_none())
        {
            self.consoles.remove(i);
        }
        self.console = self.consoles.len();
        self.consoles.push(Console {
            name: task.name.clone(),
            folder,
            output: format!("$ {}\n", task.command),
            running: Some(Running {
                child,
                _job: job,
                input: Some(input),
                reader,
                utf8: Default::default(),
                terminal: tasks::TerminalText::new(),
            }),
        });
        self.show_task();
        Ok(())
    }
    pub fn task_choices(&self, running_only: bool) -> Vec<(String, String, usize)> {
        self.consoles
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, c)| !running_only || c.running.is_some())
            .map(|(i, c)| {
                (
                    format!(
                        "{} · {}",
                        c.name,
                        if c.running.is_some() {
                            "Running"
                        } else {
                            "Finished"
                        }
                    ),
                    format!(
                        "{} · {}",
                        c.folder.display(),
                        c.output.lines().next().unwrap_or_default()
                    ),
                    i,
                )
            })
            .collect()
    }
    pub fn choose_task(&mut self, index: usize) -> Answer {
        if index >= self.consoles.len() {
            return Err("Console closed.".into());
        }
        self.console = index;
        self.show_task();
        Ok(())
    }
    fn show_task(&mut self) {
        let Some(c) = self.consoles.get(self.console) else {
            return;
        };
        let mut rows: Vec<_> = c
            .output
            .lines()
            .rev()
            .take(1200)
            .map(|line| Row::new(line, ""))
            .collect();
        rows.reverse();
        self.panel(
            format!(
                "Task output · {} · {}",
                if c.running.is_some() {
                    "Running"
                } else {
                    "Finished"
                },
                c.name
            ),
            rows,
        );
    }
    pub fn stop_task(&mut self) {
        if let Some(c) = self.consoles.get_mut(self.console)
            && c.running.take().is_some()
        {
            c.output.push_str("\n[stopped]");
            self.show_task();
        }
    }
    pub(in crate::editor) fn poll_task(&mut self) -> Answer<bool> {
        let mut dirty = false;
        for (i, c) in self.consoles.iter_mut().enumerate() {
            let changed = match c.poll() {
                Ok(changed) => changed,
                Err(e) => {
                    c.running = None;
                    c.output.push_str(&format!("\n[failed · {e}]"));
                    true
                }
            };
            if changed && c.running.is_none() {
                self.notice = format!(
                    "{} · {}",
                    c.name,
                    c.output.lines().last().unwrap_or_default()
                );
            }
            dirty |= changed && i == self.console;
        }
        if dirty && self.sidebar && self.show_results && self.heading.starts_with("Task output · ")
        {
            self.show_task();
        }
        Ok(dirty)
    }
}
impl Console {
    fn poll(&mut self) -> Answer<bool> {
        let Some(t) = self.running.as_mut() else {
            return Ok(false);
        };
        let mut changed = false;
        let mut done = false;
        for _ in 0..32 {
            match t.reader.try_recv() {
                Ok(chunk) => {
                    self.output
                        .push_str(&t.terminal.take(&t.utf8.take(&chunk)).text);
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if let Some(status) = t.child.try_wait().map_err(|e| e.to_string())? {
                        self.output
                            .push_str(&t.terminal.take(&t.utf8.finish()).text);
                        self.output.push_str(&t.terminal.finish().text);
                        let ending = tasks::ending(false, status.code().unwrap_or(1));
                        self.output.push_str(&format!("\n{ending}"));

                        done = true;
                    }
                    break;
                }
            }
        }
        if self.output.len() > LIMIT {
            let cut = self.output.ceil_char_boundary(self.output.len() - LIMIT);
            self.output.drain(..cut);
        }
        if done {
            self.running = None;
        }
        Ok(changed || done)
    }
}
impl Editor {
    pub fn task_input(&mut self, line: Option<&str>) -> Answer {
        let running = self
            .consoles
            .get_mut(self.console)
            .and_then(|c| c.running.as_mut())
            .ok_or("Choose a running task first.")?;
        if let Some(line) = line {
            if line.len() > 16384 || line.contains(['\r', '\n', '\0']) {
                return Err("Enter one line of at most 16 KiB.".into());
            }
            running
                .input
                .as_ref()
                .ok_or("Input closed.")?
                .try_send(format!("{line}\r\n"))
                .map_err(|_| "The task has closed its input or cannot accept another line yet.")?;
        } else {
            running.input = None;
        }
        Ok(())
    }
}
