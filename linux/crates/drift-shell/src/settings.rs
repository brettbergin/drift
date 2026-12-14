//! drift's own settings: what `config.toml` says, over what drift does
//! when the file says nothing (docs/config.md). The Linux twin of the
//! Mac's `Settings.swift`, `SettingsCatalog.swift` and
//! `SettingsDraft.swift`: the same file, read the same way, and written by
//! the Settings window the same way (`toml_edit`).
//!
//! Adding a setting: a field, a line in `ALL`, a case in `Settings::read`,
//! a field in `CATEGORIES`, and a row in docs/config.md, which a test holds
//! to `ALL`. The Mac's list is the same and changes first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::kept::{self, Kept};
use crate::theme::{self, RoleOverrides, Theme, ThemeColors};
use crate::toml::{Diagnostic, Document, Value};
use crate::toml_edit;

/// A setting as the file and the documentation name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// Its table and key, joined with a dot: `editor.soft_wrap`.
    pub name: &'static str,
    /// Its value when the file is silent, as the file would write it.
    pub standard: &'static str,
}

impl Setting {
    /// Its standard value, as a value.
    #[must_use]
    pub fn standard_value(&self) -> Value {
        Value::read(self.standard).unwrap_or_else(|| Value::String(self.standard.to_owned()))
    }
}

const fn setting(name: &'static str, standard: &'static str) -> Setting {
    Setting { name, standard }
}

/// Every setting there is, in the Mac's order.
pub const ALL: &[Setting] = &[
    setting("editor.soft_wrap", "false"),
    setting("ai.provider", "\"copilot\""),
    setting("ai.local_port", "1234"),
    setting("updates.check", "true"),
    setting("languages.servers", "true"),
    setting("languages.get_servers", "true"),
    setting("control.socket", "true"),
    setting("control.require_token", "false"),
    setting("git.enabled", "true"),
    setting("updates.interval_minutes", "60"),
    setting("appearance.theme_dark", "\"Drift Dark\""),
    setting("appearance.theme_light", "\"Drift Dark\""),
    setting("appearance.font_family", "\"JetBrainsMono NF\""),
    setting("appearance.font_size", "14"),
    setting("appearance.line_height", "10"),
    setting("appearance.padding_x", "12"),
    setting("appearance.padding_y", "10"),
    setting("appearance.background_opacity", "0.92"),
    setting("appearance.cursor", "\"bar\""),
    setting("appearance.unfocused_pane_opacity", "0.7"),
    setting("appearance.divider_color", "\"\""),
    setting("flow.auto_look", "true"),
    setting("flow.group_by", "\"kind\""),
];

/// The smallest and largest text, in points (the Mac's `FontSize`).
pub const FONT_SIZES: (f64, f64) = (6.0, 72.0);
/// How often drift may be told to ask for a release, in minutes.
pub const UPDATE_INTERVALS: (i64, i64) = (5, 10080);

/// The cursor's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// A thin line before the character.
    Bar,
    /// The character's whole cell.
    Block,
    /// A line under the character.
    Underline,
    /// The cell's outline.
    BlockHollow,
}

impl Cursor {
    /// Every shape, with the name the file gives it.
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Bar, "bar"),
        (Self::Block, "block"),
        (Self::Underline, "underline"),
        (Self::BlockHollow, "block_hollow"),
    ];

    fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(cursor, _)| *cursor)
    }
}

/// Provider identifiers accepted by the helper and their Settings titles.
pub const AI_PROVIDERS: &[(&str, &str)] = &[
    ("copilot", "GitHub Copilot"),
    ("anthropic", "Anthropic"),
    ("openai", "OpenAI"),
    ("local", "Local"),
];

/// What config.toml says, over the standard values.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `editor.soft_wrap`.
    pub soft_wrap: bool,
    /// Provider identifier and display name from `AI_PROVIDERS`.
    pub ai_provider: (&'static str, &'static str),
    /// Loopback port used by Local.
    pub local_port: u16,
    /// `updates.check`.
    pub checks_for_updates: bool,
    /// `languages.servers`.
    pub language_servers: bool,
    /// `languages.get_servers`.
    pub gets_servers: bool,
    /// `control.socket`.
    pub control_socket: bool,
    /// `control.require_token`.
    pub control_requires_token: bool,
    /// `git.enabled`.
    pub uses_git: bool,
    /// `updates.interval_minutes`.
    pub update_interval_minutes: i64,
    /// `appearance.theme_dark`: the theme in dark mode, by name.
    pub theme_dark: String,
    /// `appearance.theme_light`: the theme in light mode, by name.
    pub theme_light: String,
    /// `appearance.font_family`: the fonts, most preferred first.
    pub font_families: Vec<String>,
    /// `appearance.font_size`, in points.
    pub font_size: f64,
    /// `appearance.line_height`: percent on top of the font's own.
    pub line_height: f64,
    /// `appearance.padding_x`, in points.
    pub padding_x: i64,
    /// `appearance.padding_y`, in points.
    pub padding_y: i64,
    /// `appearance.background_opacity`, from 0 to 1.
    pub background_opacity: f64,
    /// `appearance.cursor`.
    pub cursor: Cursor,
    /// `appearance.unfocused_pane_opacity`, from 0.15 to 1.
    pub unfocused_pane_opacity: f64,
    /// `appearance.divider_color`; `None` is a line that suits the theme.
    pub divider_color: Option<theme::Rgb>,
    /// `flow.auto_look`: a look made is made again when the folder changes.
    pub auto_look: bool,
    /// `flow.group_by`: how a window's list of flows starts grouped.
    pub group_by: crate::flow::Grouping,
    /// What the file says of language servers, each line by its whole name.
    pub servers: BTreeMap<String, Value>,
    /// What is wrong with the file, in the order of its lines.
    pub diagnostics: Vec<Diagnostic>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            soft_wrap: false,
            ai_provider: AI_PROVIDERS[0],
            local_port: 1234,
            checks_for_updates: true,
            language_servers: true,
            gets_servers: true,
            control_socket: true,
            control_requires_token: false,
            uses_git: true,
            update_interval_minutes: 60,
            theme_dark: theme::STANDARD.to_owned(),
            theme_light: theme::STANDARD.to_owned(),
            font_families: vec!["JetBrainsMono NF".to_owned()],
            font_size: 14.0,
            line_height: 10.0,
            padding_x: 12,
            padding_y: 10,
            background_opacity: 0.92,
            cursor: Cursor::Bar,
            unfocused_pane_opacity: 0.7,
            divider_color: None,
            auto_look: true,
            group_by: crate::flow::Grouping::Kind,
            servers: BTreeMap::new(),
            diagnostics: Vec::new(),
        }
    }
}

impl Settings {
    /// The settings `file` gives, over the standard ones. `None` is no file.
    #[must_use]
    pub fn read(file: Option<&Document>) -> Self {
        let mut settings = Self::default();
        let Some(file) = file else {
            return settings;
        };
        let mut problems = file.diagnostics.clone();
        for entry in &file.entries {
            let path = entry.path.as_str();
            let mut wrong = |message: String| problems.push(Diagnostic::new(entry.line, message));
            let flag = match path {
                "editor.soft_wrap" => Some(&mut settings.soft_wrap),
                "updates.check" => Some(&mut settings.checks_for_updates),
                "languages.servers" => Some(&mut settings.language_servers),
                "languages.get_servers" => Some(&mut settings.gets_servers),
                "control.socket" => Some(&mut settings.control_socket),
                "control.require_token" => Some(&mut settings.control_requires_token),
                "git.enabled" => Some(&mut settings.uses_git),
                "flow.auto_look" => Some(&mut settings.auto_look),
                _ => None,
            };
            if let Some(flag) = flag {
                match entry.value {
                    Value::Boolean(value) => *flag = value,
                    _ => wrong(format!("{path} is true or false, without quotes")),
                }
                continue;
            }
            let number = entry.value.number();
            match path {
                "ai.provider" => match &entry.value {
                    Value::String(name)
                        if let Some(provider) = AI_PROVIDERS.iter().find(|(id, _)| id == name) =>
                    {
                        settings.ai_provider = *provider
                    }
                    _ => wrong("ai.provider must be copilot, anthropic, openai or local".into()),
                },
                "ai.local_port" => match number {
                    Some(port) if port.fract() == 0.0 && (1.0..=65535.0).contains(&port) => {
                        settings.local_port = port as u16
                    }
                    _ => wrong("ai.local_port must be a whole number from 1 to 65535".into()),
                },
                "updates.interval_minutes" => match number {
                    Some(value)
                        if value.fract() == 0.0
                            && (UPDATE_INTERVALS.0 as f64..=UPDATE_INTERVALS.1 as f64)
                                .contains(&value) =>
                    {
                        settings.update_interval_minutes = value as i64;
                    }
                    _ => wrong(format!(
                        "updates.interval_minutes is a whole number from {} to {}",
                        UPDATE_INTERVALS.0, UPDATE_INTERVALS.1
                    )),
                },
                "appearance.theme_dark" | "appearance.theme_light" => match &entry.value {
                    Value::String(name) if !name.is_empty() => {
                        if path == "appearance.theme_dark" {
                            settings.theme_dark.clone_from(name);
                        } else {
                            settings.theme_light.clone_from(name);
                        }
                    }
                    _ => wrong(format!("{path} is a theme's name, in quotes")),
                },
                "appearance.font_family" => match &entry.value {
                    Value::String(name) => {
                        settings.font_families = if name.is_empty() {
                            Vec::new()
                        } else {
                            vec![name.clone()]
                        };
                    }
                    Value::Array(values)
                        if values.iter().all(|value| matches!(value, Value::String(_))) =>
                    {
                        settings.font_families = values
                            .iter()
                            .filter_map(|value| match value {
                                Value::String(name) if !name.is_empty() => Some(name.clone()),
                                _ => None,
                            })
                            .collect();
                    }
                    _ => wrong(
                        "appearance.font_family is a font's name in quotes, or a list of them"
                            .to_owned(),
                    ),
                },
                "appearance.font_size" => match number {
                    Some(value) if (FONT_SIZES.0..=FONT_SIZES.1).contains(&value) => {
                        settings.font_size = value;
                    }
                    _ => wrong(format!(
                        "appearance.font_size is a number from {} to {}",
                        FONT_SIZES.0, FONT_SIZES.1
                    )),
                },
                "appearance.line_height" => match number {
                    Some(value) if (-50.0..=300.0).contains(&value) => {
                        settings.line_height = value;
                    }
                    _ => wrong("appearance.line_height is a number from -50 to 300".to_owned()),
                },
                "appearance.padding_x" | "appearance.padding_y" => match entry.value {
                    Value::Integer(value) if (0..=200).contains(&value) => {
                        if path == "appearance.padding_x" {
                            settings.padding_x = value;
                        } else {
                            settings.padding_y = value;
                        }
                    }
                    _ => wrong(format!("{path} is a whole number from 0 to 200")),
                },
                "appearance.background_opacity" => match number {
                    Some(value) if (0.0..=1.0).contains(&value) => {
                        settings.background_opacity = value;
                    }
                    _ => wrong("appearance.background_opacity is a number from 0 to 1".to_owned()),
                },
                "appearance.cursor" => match &entry.value {
                    Value::String(name) if Cursor::named(name).is_some() => {
                        settings.cursor = Cursor::named(name).unwrap_or(Cursor::Bar);
                    }
                    _ => {
                        let names: Vec<String> = Cursor::ALL
                            .iter()
                            .map(|(_, name)| format!("\"{name}\""))
                            .collect();
                        wrong(format!("appearance.cursor is one of {}", names.join(", ")));
                    }
                },
                "flow.group_by" => match &entry.value {
                    Value::String(name) if crate::flow::Grouping::named(name).is_some() => {
                        settings.group_by = crate::flow::Grouping::named(name)
                            .unwrap_or(crate::flow::Grouping::Kind);
                    }
                    _ => wrong(
                        "flow.group_by is one of \"kind\", \"sink\", \"file\", \"none\"".to_owned(),
                    ),
                },
                "appearance.unfocused_pane_opacity" => match number {
                    Some(value) if (0.15..=1.0).contains(&value) => {
                        settings.unfocused_pane_opacity = value;
                    }
                    _ => wrong(
                        "appearance.unfocused_pane_opacity is a number from 0.15 to 1".to_owned(),
                    ),
                },
                "appearance.divider_color" => match &entry.value {
                    Value::String(text) if text.is_empty() => settings.divider_color = None,
                    Value::String(text) if theme::Rgb::parse(text).is_some() => {
                        settings.divider_color = theme::Rgb::parse(text);
                    }
                    _ => wrong(
                        "appearance.divider_color is a color in quotes, as in \"#585b70\", or \"\""
                            .to_owned(),
                    ),
                },
                _ if path.starts_with("servers.") => {
                    // `servers.<name>.command`, or anything under
                    // `servers.<name>.settings`, which is the server's own.
                    let parts: Vec<&str> = path.split('.').collect();
                    if parts.len() >= 3
                        && (parts[2] == "command" && parts.len() == 3 || parts[2] == "settings")
                    {
                        settings
                            .servers
                            .insert(path.to_owned(), entry.value.clone());
                    } else {
                        wrong(format!(
                            "a server has command and settings: there is no {path}"
                        ));
                    }
                }
                // A feature's own setting: its feature.toml says what it may be.
                _ if path
                    .strip_prefix("features.")
                    .is_some_and(|rest| rest.contains('.')) => {}
                _ => wrong(format!("there is no setting named {path}")),
            }
        }
        problems.sort_by_key(|problem| problem.line);
        settings.diagnostics = problems;
        settings
    }

    /// The theme for dark mode when `dark`, else light mode's, from
    /// `themes`. A name there is no theme for gives the other mode's theme,
    /// and failing that drift's own; the second value then says what was
    /// missing, for the log.
    #[must_use]
    pub fn theme(&self, themes: &[Theme], dark: bool) -> (ThemeColors, Option<String>) {
        let (wanted, other) = if dark {
            (&self.theme_dark, &self.theme_light)
        } else {
            (&self.theme_light, &self.theme_dark)
        };
        let find = |name: &str| {
            themes
                .iter()
                .find(|theme| theme.name == name)
                .map(|theme| theme.colors.clone())
        };
        if let Some(colors) = find(wanted) {
            return (colors, None);
        }
        let note = Some(format!("there is no theme named {wanted}"));
        let colors = find(other)
            .or_else(|| find(theme::STANDARD))
            .or_else(|| theme::named(theme::STANDARD))
            .unwrap_or_else(ThemeColors::plain);
        (colors, note)
    }
}

/// The files the Settings window changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SettingsFile {
    /// config.toml: drift's settings.
    Config,
    /// theme.toml: the colors of syntax roles.
    Theme,
    /// keys.toml: which key each command has.
    Keys,
    /// A folder's own `.drift/servers.toml`: what its language servers
    /// are told.
    ProjectServers(PathBuf),
    /// A folder's own `.drift/flow.toml`: its flow rules.
    ProjectFlow(PathBuf),
}

impl SettingsFile {
    /// Its file's name: in the settings folder, or a folder's `.drift`.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Config => "config.toml",
            Self::Theme => "theme.toml",
            Self::Keys => "keys.toml",
            Self::ProjectServers(_) => "servers.toml",
            Self::ProjectFlow(_) => "flow.toml",
        }
    }
}

/// One change waiting in a draft.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The file it is to.
    pub file: SettingsFile,
    /// The value's whole name in its file: `editor.soft_wrap`.
    pub path: String,
    /// What it is to be; `None` takes it out, which leaves the setting at
    /// its standard value.
    pub value: Option<Value>,
}

/// What has been changed in the Settings window and not yet applied.
/// Nothing reaches a file until Apply; the window shows each file as it
/// would be with the changes made (`text_of`). Apply makes them to the
/// files as they are at that moment, so a file edited by hand while the
/// window was open keeps that edit too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    /// In the order they were made; one for each value changed.
    pub changes: Vec<Change>,
}

impl Draft {
    /// Whether nothing has been changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Sets `path` of `file` to `value`, or takes it out. A later change to
    /// the same value takes the place of an earlier one.
    pub fn set(&mut self, file: SettingsFile, path: &str, value: Option<Value>) {
        self.changes
            .retain(|change| !(change.file == file && change.path == path));
        self.changes.push(Change {
            file,
            path: path.to_owned(),
            value,
        });
    }

    /// Forgets every change.
    pub fn discard(&mut self) {
        self.changes.clear();
    }

    /// The files with a change waiting.
    #[must_use]
    pub fn files(&self) -> Vec<SettingsFile> {
        let mut files: Vec<SettingsFile> = Vec::new();
        for change in &self.changes {
            if !files.contains(&change.file) {
                files.push(change.file.clone());
            }
        }
        files
    }

    /// `disk`, the text of `file` as it is now, with the changes made.
    #[must_use]
    pub fn text_of(&self, file: &SettingsFile, disk: &str) -> String {
        self.changes
            .iter()
            .filter(|change| change.file == *file)
            .fold(disk.to_owned(), |text, change| {
                toml_edit::set(&change.path, change.value.as_ref(), &text)
            })
    }
}

/// Reads and writes what a person has set: in drift's settings
/// database when there is one (`kept`), and otherwise in the files of
/// the settings folder. A folder's own files are files either way.
#[derive(Clone)]
pub struct Store {
    /// The folder: `places::config_dir`. Where the files were before
    /// there was a database.
    pub folder: PathBuf,
    /// The settings database, if this drift keeps its settings in one.
    kept: Option<Rc<dyn Kept>>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Store")
            .field("folder", &self.folder)
            .field("kept", &self.kept.is_some())
            .finish()
    }
}

impl PartialEq for Store {
    fn eq(&self, other: &Self) -> bool {
        self.folder == other.folder
            && match (&self.kept, &other.kept) {
                (Some(one), Some(another)) => Rc::ptr_eq(one, another),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Eq for Store {}

impl Store {
    /// The settings in the files of `folder`.
    #[must_use]
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            kept: None,
        }
    }

    /// The settings in the database `kept`; `folder` is where the files
    /// were.
    #[must_use]
    pub fn kept(folder: &Path, kept: Rc<dyn Kept>) -> Self {
        Self {
            folder: folder.to_owned(),
            kept: Some(kept),
        }
    }

    /// The database, if `file` is kept in it.
    fn kept_for(&self, file: &SettingsFile) -> Option<&dyn Kept> {
        self.kept.as_deref().filter(|_| kept::holds(file))
    }

    /// Whether the settings are kept in a database.
    #[must_use]
    pub fn is_kept(&self) -> bool {
        self.kept.is_some()
    }

    /// Where `file` is.
    #[must_use]
    pub fn path(&self, file: &SettingsFile) -> PathBuf {
        match file {
            SettingsFile::ProjectServers(folder) | SettingsFile::ProjectFlow(folder) => {
                folder.join(".drift").join(file.name())
            }
            _ => self.folder.join(file.name()),
        }
    }

    /// The folder of your own themes.
    #[must_use]
    pub fn themes(&self) -> PathBuf {
        self.folder.join("themes")
    }

    /// The text of `file`: nothing if there is no such file. One kept
    /// in the database is written out as the file would be.
    #[must_use]
    pub fn read(&self, file: &SettingsFile) -> String {
        match self.kept_for(file) {
            Some(kept) => kept::text(kept, file),
            None => std::fs::read_to_string(self.path(file)).unwrap_or_default(),
        }
    }

    /// The file as it would be with `draft` applied, read.
    #[must_use]
    pub fn document(&self, file: &SettingsFile, draft: &Draft) -> Document {
        Document::parse(&draft.text_of(file, &self.read(file)))
    }

    /// Every theme there is: drift's, then yours by name, from the
    /// database or from the themes folder.
    #[must_use]
    pub fn all_themes(&self) -> (Vec<Theme>, Vec<(String, Diagnostic)>) {
        match &self.kept {
            Some(kept) => theme::all_of(
                kept.entries("theme")
                    .into_iter()
                    .map(|(name, colors)| (name, kept::theme_text(&colors)))
                    .collect(),
            ),
            None => theme::all(Some(&self.themes())),
        }
    }

    /// Makes every change of `draft`: to the database, a value at a
    /// time, or to its file, written whole and at once (a file beside
    /// it, then renamed over it). A file that would be the same is not
    /// written. Returns the files changed.
    ///
    /// # Errors
    /// When the database cannot be written, the folder cannot be made,
    /// or a file cannot be written.
    pub fn apply(&self, draft: &Draft) -> std::io::Result<Vec<SettingsFile>> {
        let mut written = Vec::new();
        for file in draft.files() {
            let disk = self.read(&file);
            let text = draft.text_of(&file, &disk);
            if text == disk {
                continue;
            }
            if let Some(kept) = self.kept_for(&file) {
                for change in draft.changes.iter().filter(|change| change.file == file) {
                    kept::change(kept, &file, &change.path, change.value.as_ref())
                        .map_err(std::io::Error::other)?;
                }
                written.push(file);
                continue;
            }
            let path = self.path(&file);
            let folder = path.parent().unwrap_or(&self.folder).to_path_buf();
            std::fs::create_dir_all(&folder)?;
            let temporary = folder.join(format!(".{}.new", file.name()));
            std::fs::write(&temporary, text)?;
            std::fs::rename(&temporary, &path)?;
            written.push(file);
        }
        Ok(written)
    }
}

/// Everything the settings folder says, read at once: what the app shows
/// and what it reports.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    /// config.toml.
    pub settings: Settings,
    /// theme.toml.
    pub roles: RoleOverrides,
    /// drift's themes and yours.
    pub themes: Vec<Theme>,
    /// What is wrong, by file name and line.
    pub problems: Vec<(String, Diagnostic)>,
}

impl Loaded {
    /// Reads the folder; `None` reads nothing and has drift's own settings.
    #[must_use]
    pub fn read(store: Option<&Store>) -> Self {
        let text = |file: SettingsFile| {
            store
                .map(|store| store.read(&file))
                .filter(|text| !text.is_empty())
        };
        let settings = Settings::read(
            text(SettingsFile::Config)
                .map(|text| Document::parse(&text))
                .as_ref(),
        );
        let (roles, theme_problems) = text(SettingsFile::Theme)
            .map(|text| RoleOverrides::read(&Document::parse(&text)))
            .unwrap_or_default();
        let (themes, mut problems) = store.map_or_else(|| theme::all(None), Store::all_themes);
        let mut all: Vec<(String, Diagnostic)> = settings
            .diagnostics
            .iter()
            .map(|problem| ("config.toml".to_owned(), problem.clone()))
            .collect();
        all.extend(
            theme_problems
                .into_iter()
                .map(|problem| ("theme.toml".to_owned(), problem)),
        );
        all.append(&mut problems);
        Self {
            settings,
            roles,
            themes,
            problems: all,
        }
    }

    /// The colors to draw in, for dark mode or light, with theme.toml's
    /// roles laid over them; and a note for the log if a theme was missing.
    #[must_use]
    pub fn colors(&self, dark: bool) -> (ThemeColors, Option<String>) {
        let (mut colors, note) = self.settings.theme(&self.themes, dark);
        colors.roles = self.roles.clone();
        (colors, note)
    }
}

/// What kind of control a setting has in the Settings window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldKind {
    /// On or off.
    Toggle,
    /// A number between two bounds, a step apart; `whole` is one the file
    /// writes without a point.
    Number {
        /// The least.
        min: f64,
        /// The most.
        max: f64,
        /// How far one step goes.
        step: f64,
        /// Whether it is written without a point.
        whole: bool,
    },
    /// One of a few: the value the file writes, and the title shown.
    Choice(&'static [(&'static str, &'static str)]),
    /// A font's family.
    Font,
    /// A theme, from `theme::all`.
    Theme,
    /// A color, or none (`""`), which leaves it to drift.
    Color,
}

/// One setting as the window shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// The setting's name in `ALL`.
    pub setting: &'static str,
    /// Its title.
    pub title: &'static str,
    /// A line under it saying what it does.
    pub help: &'static str,
    /// Its control.
    pub kind: FieldKind,
}

/// A kind of setting: one page of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Category {
    /// A name for it that does not change: `appearance`.
    pub id: &'static str,
    /// Its title.
    pub title: &'static str,
    /// The icon beside the title, from the icon theme.
    pub icon: &'static str,
    /// What it is for, in a line.
    pub summary: &'static str,
    /// Its settings.
    pub fields: &'static [Field],
}

const fn field(
    setting: &'static str,
    title: &'static str,
    kind: FieldKind,
    help: &'static str,
) -> Field {
    Field {
        setting,
        title,
        help,
        kind,
    }
}

const fn number(min: f64, max: f64, step: f64, whole: bool) -> FieldKind {
    FieldKind::Number {
        min,
        max,
        step,
        whole,
    }
}

/// The pages of the Settings window, in order. A test holds them to `ALL`:
/// every setting is on one page, once. Syntax Colors shows theme.toml,
/// which has no fields of its own; keys and a folder's own files come with
/// the milestones that bring them (docs/linux.md).
pub const CATEGORIES: &[Category] = &[
    Category {
        id: "editor",
        title: "Editor",
        icon: "format-justify-left-symbolic",
        summary: "How a window shows text.",
        fields: &[field(
            "editor.soft_wrap",
            "Wrap long lines",
            FieldKind::Toggle,
            "A window you open starts this way. View > Soft Wrap still switches one window alone.",
        )],
    },
    Category {
        id: "appearance",
        title: "Appearance",
        icon: "applications-graphics-symbolic",
        summary: "Theme, font, spacing, and the cursor.",
        fields: &[
            field(
                "appearance.theme_dark",
                "Theme in dark mode",
                FieldKind::Theme,
                "The colors drift has while the system is in dark mode.",
            ),
            field(
                "appearance.theme_light",
                "Theme in light mode",
                FieldKind::Theme,
                "The colors drift has while the system is in light mode.",
            ),
            field(
                "appearance.font_family",
                "Font",
                FieldKind::Font,
                "For the text, the side, the tabs and the status line. If it is not installed, the system's monospaced font is used.",
            ),
            field(
                "appearance.font_size",
                "Font size",
                number(FONT_SIZES.0, FONT_SIZES.1, 1.0, false),
                "In points. View > Increase and Decrease Font Size change it until drift quits.",
            ),
            field(
                "appearance.line_height",
                "Line height",
                number(-50.0, 300.0, 5.0, false),
                "Percent added to the font's own line height.",
            ),
            field(
                "appearance.padding_x",
                "Padding, left and right",
                number(0.0, 200.0, 1.0, true),
                "Points between a pane's edge and its text.",
            ),
            field(
                "appearance.padding_y",
                "Padding, top and bottom",
                number(0.0, 200.0, 1.0, true),
                "Points above and below a pane's text.",
            ),
            field(
                "appearance.background_opacity",
                "Background opacity",
                number(0.0, 1.0, 0.01, false),
                "From 0, clear, to 1, opaque.",
            ),
            field(
                "appearance.cursor",
                "Cursor",
                FieldKind::Choice(&[
                    ("bar", "Bar"),
                    ("block", "Block"),
                    ("underline", "Underline"),
                    ("block_hollow", "Hollow block"),
                ]),
                "The cursor's shape.",
            ),
            field(
                "appearance.unfocused_pane_opacity",
                "Unfocused pane opacity",
                number(0.15, 1.0, 0.05, false),
                "How opaque a pane without the keyboard is in a split window; 1 does not fade it.",
            ),
            field(
                "appearance.divider_color",
                "Pane divider",
                FieldKind::Color,
                "The line between panes. With none, one that suits the theme.",
            ),
        ],
    },
    Category {
        id: "syntax",
        title: "Syntax Colors",
        icon: "preferences-color-symbolic",
        summary: "The color of each kind of source text, over the theme's.",
        fields: &[],
    },
    Category {
        id: "git",
        title: "Git",
        icon: "media-playlist-shuffle-symbolic",
        summary: "Whether drift uses git.",
        fields: &[field(
            "git.enabled",
            "Use git",
            FieldKind::Toggle,
            "Shows where the checkout is, marks what has changed, and offers the Git menu. Off, drift asks git nothing.",
        )],
    },
    Category {
        id: "ai",
        title: "AI",
        icon: "system-users-symbolic",
        summary: "Choose the provider for Ask Drift. Load models and pick one in chat.",
        fields: &[
            field(
                "ai.provider",
                "Provider",
                FieldKind::Choice(AI_PROVIDERS),
                "Copilot uses your GitHub sign-in. Anthropic and OpenAI use the system keyring. Changing the provider or active port clears drafts and resets chat in all windows. Saved sessions stay in History.",
            ),
            field(
                "ai.local_port",
                "Local server port",
                number(1.0, 65535.0, 1.0, true),
                "Only used by Local on 127.0.0.1. LM Studio usually uses 1234 and Ollama uses 11434.",
            ),
        ],
    },
    Category {
        id: "languages",
        title: "Languages",
        icon: "text-x-generic-symbolic",
        summary: "Language servers, and what each is told.",
        fields: &[
            field(
                "languages.servers",
                "Start language servers",
                FieldKind::Toggle,
                "The servers the language packs name, for the files of a folder a window is on.",
            ),
            field(
                "languages.get_servers",
                "Get missing servers",
                FieldKind::Toggle,
                "When a file's server is not installed and drift ships with it, drift gets it, once, into its own folder.",
            ),
        ],
    },
    Category {
        id: "extensions",
        title: "Extensions",
        icon: "application-x-addon-symbolic",
        summary: "Programs that drive drift and add to it.",
        fields: &[
            field(
                "control.socket",
                "Listen for programs",
                FieldKind::Toggle,
                "drift ctl and features reach drift by its socket, which only you can open.",
            ),
            field(
                "control.require_token",
                "Require a token",
                FieldKind::Toggle,
                "A program must give a token before anything else it sends is done.",
            ),
        ],
    },
    Category {
        id: "flow",
        title: "Flow",
        icon: "network-workgroup-symbolic",
        summary: "How Flow looks, in every folder.",
        fields: &[
            field(
                "flow.auto_look",
                "Look again when the folder changes",
                FieldKind::Toggle,
                "A look that has been made is made again by itself when the folder's files or its rules change.",
            ),
            field(
                "flow.group_by",
                "Group the list of flows by",
                FieldKind::Choice(&[
                    ("kind", "Kind"),
                    ("sink", "Sink"),
                    ("file", "File"),
                    ("none", "None"),
                ]),
                "How a window's list of flows is grouped when it opens. The list's own Group By still changes one window.",
            ),
        ],
    },
    Category {
        id: "updates",
        title: "Updates",
        icon: "software-update-available-symbolic",
        summary: "When drift asks for a newer release.",
        fields: &[
            field(
                "updates.check",
                "Check for updates automatically",
                FieldKind::Toggle,
                "When drift starts, and then as often as below.",
            ),
            field(
                "updates.interval_minutes",
                "Minutes between checks",
                number(
                    UPDATE_INTERVALS.0 as f64,
                    UPDATE_INTERVALS.1 as f64,
                    5.0,
                    true,
                ),
                "How long drift waits before it asks again.",
            ),
        ],
    },
];

/// The setting called `name`.
#[must_use]
pub fn named(name: &str) -> Option<&'static Setting> {
    ALL.iter().find(|setting| setting.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Settings {
        Settings::read(Some(&Document::parse(text)))
    }

    #[test]
    fn ai_settings_are_validated() {
        let page = CATEGORIES
            .iter()
            .find(|page| page.id == "ai")
            .expect("AI settings");
        assert_eq!(page.fields.len(), 2);
        let valid = read("[ai]\nprovider = \"local\"\nlocal_port = 11434\n");
        assert!(valid.diagnostics.is_empty());
        assert_eq!(valid.ai_provider.0, "local");
        assert_eq!(valid.local_port, 11434);
        for &(id, title) in AI_PROVIDERS {
            assert_eq!(
                read(&format!("ai.provider = {id:?}")).ai_provider,
                (id, title)
            );
        }
        assert_eq!(
            read("[ai]\nprovider = \"bogus\"\nlocal_port = 65536\n")
                .diagnostics
                .len(),
            2
        );
    }

    #[test]
    fn no_file_is_the_standard_values() {
        let settings = Settings::read(None);
        for setting in ALL {
            assert!(
                Value::read(setting.standard).is_some(),
                "{} has a standard a file can write",
                setting.name
            );
        }
        assert_eq!(settings.font_size, 14.0);
        assert_eq!(settings.theme_dark, "Drift Dark");
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn the_file_is_read_over_the_standard_values() {
        let settings = read(
            "[editor]\nsoft_wrap = true\n[appearance]\ntheme_light = \"GitHub Light\"\nfont_family = [\"Fira Code\", \"\"]\nfont_size = 16.5\npadding_x = 4\ncursor = \"block\"\ndivider_color = \"#585b70\"\n[servers.pyright.settings.python]\nx = 1\n[features.todo]\nitem = \"Task\"\n",
        );
        assert!(settings.soft_wrap);
        assert_eq!(settings.theme_light, "GitHub Light");
        assert_eq!(settings.font_families, vec!["Fira Code".to_owned()]);
        assert_eq!(settings.font_size, 16.5);
        assert_eq!(settings.padding_x, 4);
        assert_eq!(settings.cursor, Cursor::Block);
        assert_eq!(settings.divider_color, theme::Rgb::parse("#585b70"));
        assert_eq!(settings.servers.len(), 1);
        assert!(
            settings.diagnostics.is_empty(),
            "{:?}",
            settings.diagnostics
        );
    }

    #[test]
    fn a_wrong_value_is_reported_and_changes_nothing_else() {
        let settings = read(
            "[editor]\nsoft_wrap = \"yes\"\n[appearance]\nfont_size = 100\npadding_y = 1.5\ncursor = \"beam\"\nfont_size_x = 1\nline_height = 20\n[servers.x]\nport = 1\n[updates]\ninterval_minutes = 2\n",
        );
        let lines: Vec<usize> = settings.diagnostics.iter().map(|d| d.line).collect();
        assert_eq!(lines, vec![2, 4, 5, 6, 7, 10, 12]);
        assert_eq!(settings.line_height, 20.0);
        assert_eq!(settings.font_size, 14.0);
    }

    #[test]
    fn a_missing_theme_falls_back_to_the_other_mode() {
        let settings = read("[appearance]\ntheme_dark = \"Nope\"\ntheme_light = \"Nord\"\n");
        let themes = theme::built_in();
        let (colors, note) = settings.theme(&themes, true);
        assert_eq!(Some(colors), theme::named("Nord"));
        assert!(note.is_some());
        let (colors, note) = settings.theme(&themes, false);
        assert_eq!(Some(colors), theme::named("Nord"));
        assert!(note.is_none());
    }

    #[test]
    fn every_setting_is_on_one_page_once() {
        let mut shown: Vec<&str> = CATEGORIES
            .iter()
            .flat_map(|category| category.fields.iter().map(|field| field.setting))
            .collect();
        shown.sort_unstable();
        let mut all: Vec<&str> = ALL.iter().map(|setting| setting.name).collect();
        all.sort_unstable();
        assert_eq!(shown, all);
    }

    #[test]
    fn every_setting_is_in_config_md() {
        let docs = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/config.md"),
        )
        .expect("docs/config.md");
        let rows: Vec<(String, String)> = docs
            .lines()
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                let name = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
                let standard = cells.get(3)?.trim_matches('`');
                Some((name.to_owned(), standard.to_owned()))
            })
            .collect();
        let documented: Vec<&str> = rows.iter().map(|(name, _)| name.as_str()).collect();
        for setting in ALL {
            assert!(
                documented.contains(&setting.name),
                "{} is documented",
                setting.name
            );
            let (_, standard) = rows
                .iter()
                .find(|(name, _)| name == setting.name)
                .expect("a row");
            assert_eq!(standard, setting.standard, "{}'s standard", setting.name);
        }
        assert_eq!(documented.len(), ALL.len());
    }

    #[test]
    fn a_draft_writes_nothing_until_applied_and_keeps_comments() {
        let folder = std::env::temp_dir().join(format!("drift-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = Store::new(&folder);
        let mut draft = Draft::default();
        draft.set(
            SettingsFile::Config,
            "appearance.font_size",
            Some(Value::Integer(15)),
        );
        draft.set(
            SettingsFile::Config,
            "appearance.font_size",
            Some(Value::Integer(16)),
        );
        draft.set(
            SettingsFile::Theme,
            "syntax.keyword",
            Some(Value::String("#ff79c6".into())),
        );
        assert_eq!(draft.changes.len(), 2);
        assert!(!store.path(&SettingsFile::Config).exists());
        assert_eq!(
            store
                .document(&SettingsFile::Config, &draft)
                .get("appearance.font_size"),
            Some(&Value::Integer(16))
        );
        assert_eq!(
            store.apply(&draft).expect("written"),
            vec![SettingsFile::Config, SettingsFile::Theme]
        );
        std::fs::write(
            store.path(&SettingsFile::Config),
            "# mine\n[appearance]\nfont_size = 16 # big\n",
        )
        .expect("write");
        let loaded = Loaded::read(Some(&store));
        assert_eq!(loaded.settings.font_size, 16.0);
        let (colors, _) = loaded.colors(true);
        assert_eq!(colors.role_color("keyword"), theme::Rgb::hex(0xFF79C6));

        let mut draft = Draft::default();
        draft.set(SettingsFile::Config, "appearance.font_size", None);
        draft.set(
            SettingsFile::Config,
            "editor.soft_wrap",
            Some(Value::Boolean(true)),
        );
        store.apply(&draft).expect("written");
        assert_eq!(
            store.read(&SettingsFile::Config),
            "# mine\n\n[editor]\nsoft_wrap = true\n"
        );
        assert!(store.apply(&draft).expect("nothing to do").is_empty());
        std::fs::remove_dir_all(&folder).expect("clean up");
    }

    #[test]
    fn with_a_database_what_is_applied_is_kept_there_and_no_file_is_written() {
        let folder =
            std::env::temp_dir().join(format!("drift-settings-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let kept = Rc::new(crate::kept::InMemory::default());
        let store = Store::kept(&folder, kept.clone());
        let mut draft = Draft::default();
        draft.set(
            SettingsFile::Config,
            "appearance.font_size",
            Some(Value::Integer(17)),
        );
        draft.set(
            SettingsFile::Config,
            "appearance.theme_dark",
            Some(Value::String("Mine".to_owned())),
        );
        draft.set(
            SettingsFile::Theme,
            "syntax.keyword",
            Some(Value::String("#ff79c6".to_owned())),
        );
        // Shown as it would be before anything is kept.
        assert_eq!(
            store
                .document(&SettingsFile::Config, &draft)
                .get("appearance.font_size"),
            Some(&Value::Integer(17))
        );
        assert!(kept.entries("setting").is_empty());
        assert_eq!(
            store.apply(&draft).expect("kept"),
            vec![SettingsFile::Config, SettingsFile::Theme]
        );
        assert!(!folder.exists(), "nothing is written beside the database");
        assert_eq!(
            kept.entries("setting"),
            vec![
                ("appearance.font_size".to_owned(), serde_json::json!(17)),
                (
                    "appearance.theme_dark".to_owned(),
                    serde_json::json!("Mine")
                ),
            ]
        );

        // A theme of the person's is an entry too.
        kept.set(
            "theme",
            "Mine",
            &serde_json::json!({"background": "#101418", "foreground": "#d0d6de"}),
        )
        .expect("kept");
        let loaded = Loaded::read(Some(&store));
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        assert_eq!(loaded.settings.font_size, 17.0);
        let mine = loaded
            .themes
            .iter()
            .find(|theme| theme.name == "Mine")
            .expect("Mine");
        assert!(!mine.built_in);
        assert_eq!(mine.colors.background, theme::Rgb::hex(0x10_14_18));
        let (colors, note) = loaded.colors(true);
        assert_eq!(note, None);
        assert_eq!(colors.background, theme::Rgb::hex(0x10_14_18));

        // Taken out again, it is drift's own.
        let mut draft = Draft::default();
        draft.set(SettingsFile::Config, "appearance.font_size", None);
        store.apply(&draft).expect("kept");
        assert_eq!(Loaded::read(Some(&store)).settings.font_size, 14.0);
        assert!(store.apply(&draft).expect("nothing to do").is_empty());
    }

    #[test]
    fn what_the_engine_seeds_is_what_the_shell_comes_with() {
        let seed: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../engine/crates/drift-kernel/seed/defaults.json"
        ))
        .expect("the seed");
        let settings = seed["setting"].as_object().expect("settings");
        assert_eq!(settings.len(), ALL.len());
        for setting in ALL {
            let seeded = settings
                .get(setting.name)
                .and_then(crate::kept::value_of)
                .unwrap_or_else(|| panic!("{} is not seeded", setting.name));
            let ours = setting.standard_value();
            assert!(
                seeded == ours || seeded.number().is_some() && seeded.number() == ours.number(),
                "{}: seeded {seeded:?}, the shell has {ours:?}",
                setting.name
            );
        }
        let themes = seed["theme"].as_object().expect("themes");
        let ours = theme::built_in();
        assert_eq!(themes.len(), ours.len());
        for theme in ours {
            let text = crate::kept::theme_text(&themes[&theme.name]);
            let (colors, problems) = theme::read_theme_file(&Document::parse(&text));
            assert!(problems.is_empty(), "{}: {problems:?}", theme.name);
            assert_eq!(colors, theme.colors, "{}", theme.name);
        }
    }
}
