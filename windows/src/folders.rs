//! Keep the folder order stable across indexing, preview, replacement
//! and undo. Folder-local tools follow the selected document.
use super::*;
use drift_shell::{
    search,
    window_folders::{self, Placement},
};

impl Editor {
    pub fn workspace_ids(&self) -> Vec<u64> {
        self.folders.iter().map(|f| f.0).collect()
    }
    pub(super) fn folder_root(&self, id: Option<u64>) -> &Path {
        self.folders
            .iter()
            .find(|f| Some(f.0) == id)
            .map_or(&self.root, |f| &f.1)
    }
    pub(super) fn folder_query(&self, mut args: Value) -> Value {
        if self.folders.len() > 1 {
            args["workspaces"] = json!(self.workspace_ids());
        } else {
            args["workspace"] = json!(self.workspace);
        }
        args
    }
    pub(super) fn search_args(&self, q: &search::Query, new: Option<&str>) -> Answer<Value> {
        Ok(if self.folders.len() > 1 {
            q.start_across(&self.workspace_ids(), new)
        } else {
            q.start(self.workspace.ok_or("Open a folder first.")?, new)
        })
    }
    fn check_folder_change(&self) -> Answer {
        #[cfg(windows)]
        if self.task_running() {
            return Err("Stop running project tasks first.".into());
        }
        Ok(())
    }
    pub fn folder(&mut self, path: &Path) -> Answer {
        self.check_folder_change()?;
        let data = self.run("workspace.open", json!({"path":path}))?;
        let id = data["id"].as_u64().ok_or("Unable to open folder.")?;
        let root = PathBuf::from(data["root"].as_str().ok_or("Missing project path.")?);
        self.cancel();
        for old in self.workspace_ids() {
            if old != id {
                self.run("workspace.close", json!({"workspace":old}))?;
            }
        }
        self.folders = vec![(id, root)];
        self.changed_folders(0)
    }
    pub fn add_folder(&mut self, path: &Path) -> Answer {
        if self.folders.is_empty() {
            return self.folder(path);
        }
        self.check_folder_change()?;
        let canonical = drift_kernel::real_path(path).map_err(|e| e.to_string())?;
        let roots = self.folders.iter().map(|f| f.1.clone()).collect::<Vec<_>>();
        match window_folders::placement(&canonical, &roots) {
            Placement::Already(i) | Placement::Inside(i, _) => {
                self.focus_folder(i);
                self.sidebar = true;
                self.show_results = false;
                return Ok(());
            }
            Placement::Holds(_) => {
                return Err("This folder contains a project that is already open.".into());
            }
            Placement::New => {}
        }
        let data = self.run("workspace.open", json!({"path":canonical}))?;
        let id = data["id"].as_u64().ok_or("Unable to add folder.")?;
        let root = PathBuf::from(data["root"].as_str().ok_or("Missing project path.")?);
        self.folders.push((id, root));
        self.changed_folders(self.folders.len() - 1)
    }
    pub fn remove_folder(&mut self) -> Answer {
        self.check_folder_change()?;
        let id = self.workspace.ok_or("No open folder.")?;
        self.cancel();
        self.run("workspace.close", json!({"workspace":id}))?;
        self.folders.retain(|f| f.0 != id);
        self.changed_folders(0)
    }
    fn changed_folders(&mut self, index: usize) -> Answer {
        self.cancel();
        self.work = Workflows::default();
        self.rows.clear();
        self.show_results = false;
        self.sidebar = true;
        self.focus_folder(index);
        if self.workspace.is_some() {
            self.note_recent(&self.root);
        }
        self.rebuild_tree()?;
        if self.tabs.is_empty() {
            self.blank()?;
        }
        Ok(())
    }
    pub(super) fn focus_folder(&mut self, index: usize) {
        let next = self.folders.get(index);
        let id = next.map(|f| f.0);
        if self.workspace != id {
            self.workspace = id;
            self.root = next.map(|f| f.1.clone()).unwrap_or_default();
            if self
                .job
                .as_ref()
                .is_some_and(|j| !matches!(j.name, "index" | "search"))
            {
                self.cancel();
            }
            self.work.graph = None;
            self.work.flow = None;
            self.work.pointed = None;
            self.work.diff = None;
            self.work.review_stack.clear();
            self.work.confirm = None;
            if self.work.replacement.is_none() && self.job.is_none() {
                self.show_results = false;
            }
        }
    }
    pub(super) fn rebuild_tree(&mut self) -> Answer {
        self.marked.clear();
        self.anchor = None;
        if self.folders.len() == 1 {
            self.tree = self.children(0, "", 0)?;
            return Ok(());
        }
        let roots = self.folders.iter().map(|f| f.1.clone()).collect::<Vec<_>>();
        self.tree.clear();
        for (folder, label) in window_folders::labels(&roots).iter().enumerate() {
            self.tree.push(Node {
                folder,
                depth: 0,
                expanded: true,
                entry: tree::Entry {
                    name: label.text(),
                    path: String::new(),
                    kind: tree::Kind::Folder,
                    ignored: false,
                    language: None,
                },
            });
            let children = self.children(folder, "", 1)?;
            self.tree.extend(children);
        }
        Ok(())
    }
    pub fn duplicate(&mut self) -> Answer {
        let path = self.tab().path.as_ref().ok_or("Save the document first.")?;
        if self.tab().dirty
            || !path.starts_with(&self.root)
            || drift_kernel::real_path(path).as_ref().ok() != Some(path)
        {
            return Err("Choose a saved file in this project.".into());
        }
        let stem = path
            .file_stem()
            .ok_or("Missing filename.")?
            .to_string_lossy();
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        for n in 1..=10000 {
            let number = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            let name = format!("{stem} copy{number}{ext}");
            let target = path.with_file_name(&name);
            let mut input = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut output = match std::fs::File::create_new(&target) {
                Ok(f) => f,
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err.to_string()),
            };
            std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
            self.notice = format!("Created {name}");
            return self.refresh();
        }
        Err("Choose a new filename.".into())
    }
}

impl Editor {
    pub(super) fn note_recent(&self, path: &Path) {
        if let Some(store) = &self.recents {
            let _ = store.note(path);
        }
    }
    pub fn recent(&self) -> Vec<drift_shell::recent::Row> {
        self.recents
            .as_ref()
            .map(|s| {
                s.load()
                    .existing()
                    .rows(&std::env::var("USERPROFILE").unwrap_or_default())
            })
            .unwrap_or_default()
    }
}
