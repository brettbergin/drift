//! Preferences and project operations, independent of the Win32 controls.
use super::*;
use std::fs;
#[derive(Default)]
pub struct Options {
    pub revision: u64,
    pub values: std::collections::BTreeMap<String, Value>,
    pub themes: Vec<theme::Theme>,
    pub light: bool,
    pub opacity: f32,
    pub inactive: f32,
    pub control: bool,
    pub features: bool,
    pub grouping: drift_shell::flow::Grouping,
    pub auto_look: bool,
    pub divider: Option<theme::Rgb>,
    pub get_servers: bool,
    pub padding_x: u32,
    pub padding_y: u32,
    pub recovery: bool,
    pub wrap: bool,
    pub cursor: String,
    pub family: String,
    pub line_height: i32,
    pub git: bool,
    pub keys: std::collections::HashMap<String, String>,
    pub wrap_start: u64,
}
impl Editor {
    pub fn wrapped(
        &self,
        view: u64,
        line: u64,
        mut column: u64,
        width: u32,
        count: usize,
    ) -> Vec<Viewport> {
        let mut rows = vec![];
        for _ in 0..count {
            let mut size = width.max(1);
            let mut end;
            let slice = loop {
                let Some(slice) = self.engine.line_slice(view, line, column, size) else {
                    return rows;
                };
                let row = &slice.lines[0];
                let mut cells = 0usize;
                let mut units = 0u32;
                for ch in slice.text(row).chars() {
                    cells += if ch == '\t' { 4 - cells % 4 } else { 1 };
                    if cells > width as usize && units != 0 {
                        break;
                    }
                    units += ch.len_utf16() as u32;
                }
                if cells > width as usize
                    && units < size
                    && units > 0
                    && units as usize != slice.text(row).encode_utf16().count()
                {
                    size = units;
                    continue;
                }
                end = row.start + u64::from(units);
                if end > column || end >= row.length || size >= 65536 {
                    break slice;
                }
                size = size.saturating_mul(2);
            };
            let last = end >= slice.lines[0].length || end <= column;
            rows.push(slice);
            if last {
                break;
            }
            column = end;
        }
        rows
    }
    fn destination(&self, relative: &str) -> Answer<PathBuf> {
        if self.workspace.is_none() {
            return Err("Open a project folder first.".into());
        }
        let path = relative.replace('\\', "/");
        #[cfg(windows)]
        if !drift_kernel::win_file::safe_relative(&path) {
            return Err("Choose a valid Windows path.".into());
        }
        if path
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git"))
            || Path::new(&path).is_absolute()
        {
            return Err("Enter a path within this project.".into());
        }
        let dest = self.root.join(path);
        let parent = dest.parent().ok_or("Missing parent folder.")?;
        if drift_kernel::real_path(parent).as_deref().ok() != Some(parent) {
            return Err("Use an existing folder without links.".into());
        }
        if dest.symlink_metadata().is_ok() {
            return Err("That name is already in use.".into());
        }
        Ok(dest)
    }
    pub fn create_item(&mut self, name: &str, directory: bool) -> Answer {
        let path = self.destination(name)?;
        if directory {
            fs::create_dir(&path).map_err(|e| e.to_string())?;
        } else {
            fs::File::create_new(&path).map_err(|e| e.to_string())?;
        }
        self.refresh()?;
        if !directory {
            self.open(&path)?;
        }
        Ok(())
    }
    pub fn rename_item(&mut self, name: &str) -> Answer {
        let before = self.tab().path.clone().ok_or("Save the file first.")?;
        if !before.starts_with(&self.root)
            || drift_kernel::real_path(&before).as_ref().ok() != Some(&before)
        {
            return Err("Open a regular file in this project.".into());
        }
        self.move_path(before, name)
    }
    fn move_path(&mut self, before: PathBuf, name: &str) -> Answer {
        let after = self.destination(name)?;
        if after.starts_with(&before) {
            return Err("A folder cannot move into itself.".into());
        }
        #[cfg(windows)]
        {
            use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};
            // SAFETY: both strings live through the synchronous call. MoveFileW
            // refuses an existing target even if it appears after the preview.
            unsafe {
                MoveFileW(
                    &HSTRING::from(before.as_os_str()),
                    &HSTRING::from(after.as_os_str()),
                )
            }
            .map_err(|e| e.to_string())?;
        }
        #[cfg(not(windows))]
        {
            if before.is_dir() {
                fs::rename(&before, &after).map_err(|e| e.to_string())?;
            } else {
                fs::hard_link(&before, &after).map_err(|e| e.to_string())?;
                fs::remove_file(&before).map_err(|e| e.to_string())?;
            }
        }
        self.run("doc.moved", json!({"from":before,"to":after}))?;
        self.sync_tabs()?;
        self.refresh()
    }
}

impl Editor {
    pub fn recyclable(&self) -> Answer<PathBuf> {
        let file = self.tab().path.as_ref().ok_or("Select a saved file.")?;
        if self.workspace.is_none()
            || self.tab().dirty
            || self.tab().loading
            || !file.starts_with(&self.root)
            || drift_kernel::real_path(file).as_ref().ok() != Some(file)
            || !file.symlink_metadata().is_ok_and(|m| m.is_file())
        {
            return Err("Select a saved, unchanged file inside this project.".into());
        }
        #[cfg(windows)]
        if drift_kernel::win_file::identity(file)
            .map_err(|e| e.to_string())?
            .2
            != 1
        {
            return Err("Select a file without additional links.".into());
        }
        Ok(file.clone())
    }
}

/// Keep transferred settings independent of local services, accounts
/// and executable paths. A shortcut must never capture ordinary typing.
fn portable_setting(name: &str, value: &Value) -> bool {
    if !matches!(
        name,
        "editor.soft_wrap"
            | "git.enabled"
            | "languages.servers"
            | "flow.auto_look"
            | "flow.group_by"
    ) && !name.starts_with("appearance.")
    {
        return false;
    }
    catalog()
        .find(|f| f.setting == name)
        .is_some_and(|f| validate(f, value))
}
impl Editor {
    pub fn preferences(&mut self) -> Answer<String> {
        let mut data = self.run("config.export", json!({}))?;
        let kinds = data["kinds"]
            .as_object_mut()
            .ok_or("Missing preferences.")?;
        kinds.retain(|name, _| matches!(name.as_str(), "setting" | "windows_key"));
        if let Some(settings) = kinds.get_mut("setting").and_then(Value::as_object_mut) {
            settings.retain(|name, value| portable_setting(name, value));
        }
        serde_json::to_string_pretty(&data).map_err(|e| e.to_string())
    }
    pub fn restore_preferences(&mut self, source: &str) -> Answer {
        let data: Value = serde_json::from_str(source).map_err(|e| e.to_string())?;
        let kinds = data["kinds"]
            .as_object()
            .ok_or("Choose an exported Windows preferences file.")?;
        for (group, entries) in kinds {
            for (name, value) in entries
                .as_object()
                .ok_or("Expected a list of preferences.")?
            {
                let allowed = match group.as_str() {
                    "windows_key" => value.as_str().is_some_and(|key| {
                        let last = key.rsplit('+').next().unwrap_or_default();
                        let function = last
                            .strip_prefix('F')
                            .and_then(|s| s.parse::<u8>().ok())
                            .is_some_and(|n| (1..=12).contains(&n));
                        key.len() <= 40
                            && !key.chars().any(char::is_control)
                            && (key.is_empty()
                                || key.starts_with("Ctrl+")
                                || key.starts_with("Alt+")
                                || key.starts_with("Shift+Alt+")
                                || function)
                    }),
                    "setting" => portable_setting(name, value),
                    _ => false,
                };
                if !allowed {
                    return Err(format!("Unsupported Windows preference · {name}"));
                }
            }
        }
        self.run("config.load", json!({"kinds":kinds}))?;
        self.read_settings()?;
        self.notice = "Windows preferences imported".into();
        Ok(())
    }
}

impl Editor {
    pub fn select_tree(&mut self, i: usize, add: bool, extend: bool) -> Answer {
        let Some(n) = self.tree.get(i) else {
            self.marked.clear();
            self.anchor = None;
            return Ok(());
        };
        let folder = n.folder;
        let first = if extend {
            self.anchor.unwrap_or(i).min(self.tree.len() - 1)
        } else {
            i
        };
        if !add {
            self.marked.clear();
        }
        for entry in &self.tree[first.min(i)..=first.max(i)] {
            if entry.entry.path.is_empty() {
                continue;
            }
            let path = self.folders[entry.folder].1.join(&entry.entry.path);
            if add && !extend && self.marked.remove(&path) {
                continue;
            }
            self.marked.insert(path);
        }
        self.anchor = Some(first);
        self.focus_folder(folder);
        Ok(())
    }
    fn checked_item(&self, p: &Path) -> Answer {
        let relative = self
            .folders
            .iter()
            .find_map(|(_, root)| p.strip_prefix(root).ok())
            .ok_or("Choose an item inside an open project.")?;
        if relative.as_os_str().is_empty()
            || relative.iter().any(|s| s.eq_ignore_ascii_case(".git"))
            || drift_kernel::real_path(p).as_deref().ok() != Some(p)
            || !p
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() || m.is_dir())
        {
            return Err("Choose a regular file or folder without links inside a project.".into());
        }
        #[cfg(windows)]
        if !drift_kernel::win_file::safe_relative(&relative.to_string_lossy().replace('\\', "/"))
            || (p.is_file()
                && drift_kernel::win_file::identity(p)
                    .map_err(|e| e.to_string())?
                    .2
                    != 1)
        {
            return Err("Choose a project item without additional links.".into());
        }
        Ok(())
    }
    pub fn selected_name(&self) -> Answer<String> {
        if self.marked.len() != 1 {
            return Err("Select one item in Explorer.".into());
        }
        let p = self.marked.first().unwrap();
        self.checked_item(p)?;
        Ok(p.strip_prefix(&self.root)
            .map_err(|_| "Select an item in the active folder.")?
            .to_string_lossy()
            .into_owned())
    }
    pub fn move_selected(&mut self, name: &str) -> Answer {
        self.selected_name()?;
        let before = self.marked.first().unwrap().clone();
        self.move_path(before, name)
    }
    pub fn selected_for_recycle(&self) -> Answer<Vec<PathBuf>> {
        if self.marked.is_empty() {
            return Err("Select files or folders in Explorer first.".into());
        }
        let mut result: Vec<PathBuf> = vec![];
        for p in &self.marked {
            self.checked_item(p)?;
            if result.iter().any(|parent| p.starts_with(parent)) {
                continue;
            }
            if self.tabs.iter().any(|t| {
                (t.dirty || t.loading) && t.path.as_ref().is_some_and(|open| open.starts_with(p))
            }) {
                return Err("Save open documents in the selection first.".into());
            }
            result.push(p.clone());
        }
        Ok(result)
    }
}

impl Editor {
    pub fn drop_plan(&self, to: usize) -> Answer<Vec<(PathBuf, String)>> {
        let node = self.tree.get(to).ok_or("Drop on a project folder.")?;
        let folder = &self.folders[node.folder].1;
        if node.entry.kind != tree::Kind::Folder || folder != &self.root {
            return Err("Choose a folder inside the same project.".into());
        }
        let plan = self
            .marked
            .iter()
            .map(|file| {
                let name = file.file_name().ok_or("Choose a file or folder.")?;
                let dest = Path::new(&node.entry.path).join(name);
                Ok((
                    file.clone(),
                    dest.to_str().ok_or("Unsupported path.")?.to_owned(),
                ))
            })
            .collect::<Answer<Vec<_>>>()?;
        self.check_drop(&plan)?;
        Ok(plan)
    }
    fn check_drop(&self, plan: &[(PathBuf, String)]) -> Answer {
        if plan.is_empty() || plan.len() != self.marked.len() {
            return Err("Select the items to move first.".into());
        }
        let mut names = std::collections::BTreeSet::new();
        for (from, name) in plan {
            self.checked_item(from)?;
            let to = self.destination(name)?;
            if !from.starts_with(&self.root)
                || !self.marked.contains(from)
                || from.ancestors().skip(1).any(|p| self.marked.contains(p))
                || to.ancestors().any(|p| self.marked.contains(p))
            {
                return Err("Move separate items within the active project. A folder cannot move into itself.".into());
            }
            if !names.insert(name.to_lowercase()) {
                return Err("Two selected items have the same name.".into());
            }
        }
        Ok(())
    }
    pub fn move_drop(&mut self, plan: &[(PathBuf, String)]) -> Answer {
        // Recheck the full batch after confirmation. Each OS move also
        // refuses replacement if a file appears during the operation.
        self.check_drop(plan)?;
        for (done, (from, name)) in plan.iter().enumerate() {
            self.move_path(from.clone(), name)
                .map_err(|why| format!("Stopped after {done} of {} moves. {why}", plan.len()))?;
        }
        self.notice = format!("Moved {} item(s)", plan.len());
        Ok(())
    }
}

use drift_shell::settings::{self, Field, FieldKind};

pub fn catalog() -> impl Iterator<Item = &'static Field> {
    settings::CATEGORIES
        .iter()
        .flat_map(|category| category.fields)
        .filter(|f| !f.setting.starts_with("updates.") && f.setting != "control.require_token")
}

fn validate(f: &Field, value: &Value) -> bool {
    match f.kind {
        FieldKind::Toggle => value.is_boolean(),
        FieldKind::Number {
            min, max, whole, ..
        } => value
            .as_f64()
            .is_some_and(|n| (min..=max).contains(&n) && (!whole || value.is_i64())),
        FieldKind::Choice(list) => list.iter().any(|(key, _)| value == *key),
        FieldKind::Color => value.as_str().is_some_and(|s| {
            s.is_empty() || (s.starts_with('#') && theme::Rgb::parse(s).is_some())
        }),
        FieldKind::Theme | FieldKind::Font => value.as_str().is_some_and(|s| {
            !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
        }),
    }
}
impl Editor {
    pub fn preference_text(&self, key: &str) -> String {
        self.options
            .values
            .get(key)
            .map(|v| v.as_str().map_or_else(|| v.to_string(), String::from))
            .unwrap_or_default()
    }
    pub fn active_theme(&self, light: bool) -> &str {
        self.options
            .values
            .get(if light {
                "appearance.theme_light"
            } else {
                "appearance.theme_dark"
            })
            .and_then(Value::as_str)
            .unwrap_or("Drift Dark")
    }
    pub fn choose_theme(&mut self, light: bool) {
        self.options.light = light;
        let name = self.active_theme(light);
        if let Some(candidate) = self.options.themes.iter().find(|t| t.name == name) {
            self.theme = candidate.colors.clone();
        } else if let Some(t) = theme::named(name) {
            self.theme = t;
        }
    }
    pub fn set_preference(&mut self, key: &str, input: Option<&str>) -> Answer {
        let f = catalog()
            .find(|f| f.setting == key)
            .ok_or("Unknown setting.")?;
        if let Some(input) = input {
            let input = input.trim();
            let value = match f.kind {
                FieldKind::Toggle | FieldKind::Number { .. } => {
                    serde_json::from_str(input).map_err(|_| "Choose a valid value.")?
                }
                _ => json!(input),
            };
            if !validate(f, &value) {
                return Err(format!("Invalid value for {}. {}", f.title, f.help));
            }
            self.setting(key, value)?;
        } else {
            self.run("config.reset", json!({"kind":"setting","name":key}))?;
        }
        self.read_settings()
    }
    pub fn poll_preferences(&mut self) -> Answer<bool> {
        if !self.config {
            return Ok(false);
        }
        let changed = self.run("config.changed", json!({"since":self.options.revision}))?;
        if items(&changed["kinds"])
            .iter()
            .any(|k| matches!(word(k), "setting" | "windows_key" | "theme"))
        {
            self.read_settings()?;
            return Ok(true);
        }
        self.options.revision = num(&changed["revision"]);
        Ok(false)
    }
    pub(super) fn load_preferences(&mut self) -> Answer {
        let values = self.run("config.list", json!({"kind":"setting"}))?;
        let o = &mut self.options;
        o.revision = num(&values["revision"]);
        o.values = items(&values["entries"])
            .iter()
            .map(|row| (word(&row["name"]).to_string(), row["value"].clone()))
            .collect();
        let get = |key: &str| o.values.get(key).unwrap_or(&Value::Null);
        let number = |key: &str, default: f64| get(key).as_f64().unwrap_or(default);
        self.size = number("appearance.font_size", 14.).clamp(6., 72.) as f32;
        self.language_servers = get("languages.servers") == true;
        o.get_servers = get("languages.get_servers") == true;
        o.control = get("control.socket") == true;
        o.features = get("windows.features") != false;
        o.wrap = get("editor.soft_wrap") == true;
        o.recovery = get("windows.recovery") == true;
        o.git = get("git.enabled") != false;
        o.family = word(get("appearance.font_family")).to_string();
        o.cursor = word(get("appearance.cursor")).to_string();
        o.line_height = number("appearance.line_height", 10.)
            .round()
            .clamp(-50., 300.) as i32;
        o.padding_x = number("appearance.padding_x", 12.).clamp(0., 200.) as u32;
        o.padding_y = number("appearance.padding_y", 10.).clamp(0., 200.) as u32;
        o.divider = theme::Rgb::parse(word(get("appearance.divider_color")));
        o.inactive = number("appearance.unfocused_pane_opacity", 0.7).clamp(0.15, 1.) as f32;
        o.opacity = number("appearance.background_opacity", 1.).clamp(0., 1.) as f32;
        o.auto_look = get("flow.auto_look") != false;
        o.grouping =
            drift_shell::flow::Grouping::named(word(get("flow.group_by"))).unwrap_or_default();
        let folder = crate::session::path().map(|f| f.with_file_name("themes"));
        o.themes = theme::all(folder.as_deref()).0;
        self.choose_theme(self.options.light);
        Ok(())
    }
    pub fn flow_saved(&mut self) {
        if self.options.auto_look
            && self.work.flow.is_some()
            && let Some(w) = self.workspace
        {
            self.work.look_again = Some((w, std::time::Instant::now()));
        }
    }
}
