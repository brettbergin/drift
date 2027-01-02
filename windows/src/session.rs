//! Share the Linux session format. Only paths and layout go into the
//! session. Opted-in untitled documents use separate private files.
use crate::editor::{Answer, Editor};
use drift_shell::session::{Folder, Session, Tab, Window};
use std::path::{Path, PathBuf};

pub fn path() -> Option<PathBuf> {
    std::env::var_os("DRIFT_SESSION_FILE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|base| PathBuf::from(base).join("Drift/session.json"))
        })
        .filter(|p| p.is_absolute())
}

pub fn store(file: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = file.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".drift-session-{}.tmp", std::process::id()));
    let mut writer = std::fs::File::create_new(&tmp)?;
    let result = (|| {
        writer.write_all(text.as_bytes())?;
        writer.sync_all()?;
        drop(writer);
        std::fs::rename(&tmp, file)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

impl Editor {
    #[cfg(test)]
    pub fn session(&mut self) -> String {
        self.describe_session(&[])
    }
    fn describe_session(&mut self, drafts: &[(usize, String)]) -> String {
        let mut w = Window {
            side_shown: self.sidebar,
            assistant_width: Some(self.assistant_width),
            ..Window::default()
        };
        w.set_folders(
            self.folders
                .iter()
                .enumerate()
                .map(|(folder, (_, root))| Folder {
                    path: root.to_string_lossy().into_owned(),
                    open: self
                        .tree
                        .iter()
                        .filter(|n| n.folder == folder && n.expanded)
                        .map(|n| n.entry.path.clone())
                        .collect(),
                })
                .collect(),
        );
        let mut included = vec![];
        for (i, t) in self.tabs.iter().enumerate() {
            let saved = t
                .path
                .as_ref()
                .map(|p| Tab::Path(p.to_string_lossy().into_owned()))
                .or_else(|| {
                    drafts
                        .iter()
                        .find(|(tab, _)| *tab == i)
                        .map(|(_, name)| Tab::Draft(name.clone()))
                });
            if let Some(saved) = saved {
                included.push(i);
                w.tabs.push(saved);
            }
        }
        self.describe_grid(&mut w, &included);
        Session {
            windows: vec![w],
            ..Session::default()
        }
        .write()
    }

    #[cfg(test)]
    pub fn restore(&mut self, text: &str) -> Answer {
        self.read_session(None, text)
    }
    pub fn restore_at(&mut self, file: &Path, text: &str) -> Answer {
        self.read_session(Some(file), text)
    }
    fn read_session(&mut self, file: Option<&Path>, text: &str) -> Answer {
        let session = Session::read(text).ok_or("Could not read the saved session")?;
        let Some(w) = session.windows.first() else {
            return Ok(());
        };
        self.assistant_width = w.assistant_width.unwrap_or(500).clamp(400, 760);
        let mut to_open = vec![];
        for folder in w.all_folders().into_iter().take(64) {
            let path = Path::new(&folder.path);
            if path.is_absolute() && path.is_dir() && self.add_folder(path).is_ok() {
                to_open.push((self.workspace, folder.open));
            }
        }
        for (workspace, dirs) in to_open {
            let Some(folder) = self.folders.iter().position(|f| Some(f.0) == workspace) else {
                continue;
            };
            for dir in dirs.iter().filter(|d| !d.is_empty()).take(256) {
                if let Some(i) = self.tree.iter().position(|n| {
                    n.folder == folder
                        && !n.expanded
                        && n.entry.path == *dir
                        && n.entry.kind == drift_shell::tree::Kind::Folder
                }) {
                    let _ = self.expand(i);
                }
            }
            if !dirs.iter().any(String::is_empty)
                && let Some(i) = self
                    .tree
                    .iter()
                    .position(|n| n.folder == folder && n.entry.path.is_empty() && n.expanded)
            {
                let _ = self.expand(i);
            }
        }
        let mut opened = std::collections::BTreeMap::new();
        for (index, tab) in w.tabs.iter().take(128).enumerate() {
            match tab {
                Tab::Path(name) => {
                    let path = Path::new(name);
                    if !path.is_absolute() || !path.is_file() || self.open(path).is_err() {
                        continue;
                    }
                }
                Tab::Draft(name) => {
                    let Some(file) = file else { continue };
                    if !drift_shell::session::is_draft_name(name) {
                        continue;
                    }
                    let root = drift_shell::session::drafts_folder(file);
                    let path = root.join(name);
                    #[cfg(windows)]
                    {
                        use drift_kernel::win_file::private;
                        if private::directory(&root, true).is_err() || private::file(&path).is_err()
                        {
                            continue;
                        }
                    }
                    if !path
                        .symlink_metadata()
                        .is_ok_and(|meta| meta.is_file() && meta.len() <= DRAFT_LIMIT)
                    {
                        continue;
                    }
                    let Ok(data) = std::fs::read_to_string(&path) else {
                        continue;
                    };
                    if self.tabs.len() != 1 || self.tab().dirty || self.tab().path.is_some() {
                        self.blank()?;
                    }
                    self.insert(&data)?;
                    self.recovered.push(path);
                }
            }
            opened.insert(index, self.tab().document);
        }
        self.restore_grid(w, &opened)?;
        self.sidebar = w.side_shown;
        Ok(())
    }
}
const DRAFT_LIMIT: u64 = 16 * 1024 * 1024;
impl Editor {
    pub fn keep_session(&mut self, file: &Path, keep: bool) -> Answer {
        use drift_shell::session::{drafts_folder, new_draft_name};
        use std::io::Write;
        let root = drafts_folder(file);
        let mut drafts = vec![];
        let mut paths = vec![];
        let result = (|| -> Answer {
            if keep {
                #[cfg(windows)]
                drift_kernel::win_file::private::directory(&root, true)
                    .map_err(|e| e.to_string())?;
                #[cfg(not(windows))]
                std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                for i in 0..self.tabs.len() {
                    let tab = &self.tabs[i];
                    if tab.path.is_some() || !tab.dirty {
                        continue;
                    }
                    let text = self.run(
                        "doc.text",
                        serde_json::json!({"view":tab.view,"start":0,"end":DRAFT_LIMIT+1}),
                    )?;
                    let body = text
                        .as_str()
                        .filter(|v| v.len() <= DRAFT_LIMIT as usize)
                        .ok_or("Save untitled documents larger than 16 MiB to a file.")?;
                    let id = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos();
                    let name =
                        new_draft_name((id << 32) ^ u128::from(std::process::id()) ^ (i as u128));
                    let path = root.join(&name);
                    #[cfg(windows)]
                    let mut writer = drift_kernel::win_file::private::create_file(&path)
                        .map_err(|e| e.to_string())?;
                    #[cfg(not(windows))]
                    let mut writer = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
                    paths.push(path);
                    writer
                        .write_all(body.as_bytes())
                        .and_then(|()| writer.sync_all())
                        .map_err(|e| e.to_string())?;
                    drafts.push((i, name));
                }
            }
            let state = self.describe_session(&drafts);
            if !drafts.is_empty() && (self.tabs.len() > 128 || state.len() >= 1024 * 1024) {
                return Err("Save untitled documents before closing a large session.".into());
            }
            store(file, &state).map_err(|e| e.to_string())
        })();
        if result.is_ok() {
            std::mem::swap(&mut paths, &mut self.recovered);
        }
        // Only remove files created here or actually restored by this
        // window. Other windows may still be writing their sessions.
        for path in paths {
            if path.parent() == Some(root.as_path()) {
                #[cfg(windows)]
                if drift_kernel::win_file::private::file(&path).is_err() {
                    continue;
                }
                let _ = std::fs::remove_file(path);
            }
        }
        result
    }
}

#[path = "recovery.rs"]
mod recovery;
pub use recovery::Recovery;
