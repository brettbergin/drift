//! What programs outside drift have added to it: their commands, their
//! panels and what each shows, and their status items. A port of the
//! Mac's `Features` (DriftCore `Control.swift`).
//!
//! A feature belongs to the connection that added it. It is there while
//! that connection is, and only that connection can change it.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::control::Failure;

/// What a connection is known by, for as long as it lasts.
pub type Connection = u64;

/// A command a feature added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// `todo.add`.
    pub id: String,
    /// What a person reads.
    pub title: String,
    /// The feature's name.
    pub feature: String,
}

/// What a panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Rows, each of which can be chosen.
    List,
    /// Text, to read.
    Text,
    /// Rows under rows, each of which can be opened, closed, and chosen.
    Tree,
    /// Rows of cells under named columns, each of which can be chosen.
    Table,
    /// Fields to fill in, and a button that sends what they hold.
    Form,
}

impl Kind {
    fn named(word: &str) -> Option<Self> {
        match word {
            "list" => Some(Self::List),
            "text" => Some(Self::Text),
            "tree" => Some(Self::Tree),
            "table" => Some(Self::Table),
            "form" => Some(Self::Form),
            _ => None,
        }
    }

    /// The kinds, as a refusal names them.
    const NAMED: &str = "\"list\", \"text\", \"tree\", \"table\", or \"form\"";
}

/// A row of a list, a tree, or a table.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Item {
    /// What the feature knows the row by.
    pub id: String,
    /// What it says.
    pub title: String,
    /// Shown at the row's end.
    pub detail: String,
    /// A tree's: the rows under this one.
    pub children: Vec<Item>,
    /// A tree's: whether its rows show before a person opens or closes it.
    pub open: bool,
    /// A table's: what the row says under each column.
    pub cells: Vec<String>,
}

/// What a field of a form holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// A line of text.
    Text,
    /// Yes or no.
    Check,
    /// One of a few words.
    Choice,
}

/// A field of a form.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// What the feature knows the field by, and its value is sent under.
    pub id: String,
    /// What a person reads beside it.
    pub label: String,
    /// What it holds.
    pub kind: FieldKind,
    /// What it holds before a person changes it: true or false for a
    /// check, and words for the others.
    pub value: Value,
    /// What a choice is between.
    pub options: Vec<String>,
}

/// What a feature has its status item say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The feature's name.
    pub feature: String,
    /// What it says.
    pub text: String,
}

/// A panel a feature added, and what it shows now.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// `todo.list`.
    pub id: String,
    /// What a person reads.
    pub title: String,
    /// The feature's name.
    pub feature: String,
    /// What it shows.
    pub kind: Kind,
    /// A list's, a tree's, a table's rows.
    pub items: Vec<Item>,
    /// A text's.
    pub text: String,
    /// A table's: what each column is called.
    pub columns: Vec<String>,
    /// A form's fields.
    pub fields: Vec<Field>,
    /// What a form's button says.
    pub submit: String,
}

impl Panel {
    /// An empty panel.
    #[must_use]
    pub fn new(id: &str, title: &str, feature: &str, kind: Kind) -> Self {
        Self {
            id: id.to_owned(),
            title: title.to_owned(),
            feature: feature.to_owned(),
            kind,
            items: Vec::new(),
            text: String::new(),
            columns: Vec::new(),
            fields: Vec::new(),
            submit: "Submit".to_owned(),
        }
    }
}

#[derive(Clone, Debug)]
struct Feature {
    connection: Connection,
    commands: Vec<Command>,
    panels: Vec<Panel>,
    /// What its status item says. Nothing is no item.
    status: String,
}

/// Every feature there is, by name.
#[derive(Clone, Debug, Default)]
pub struct Features {
    features: BTreeMap<String, Feature>,
}

/// How deep a tree may go: deeper is not read.
pub const DEEPEST: usize = 32;

/// The most a status item says: the rest is cut.
pub const LONGEST_STATUS: usize = 60;

/// Whether `name` is one a feature, a command, or a panel may have:
/// small letters, digits, `-` and `_`, starting with a letter.
#[must_use]
pub fn is_name(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Whether `id` is `feature`'s: `feature.` and a name.
fn is_named(id: &str, feature: &str) -> bool {
    id.strip_prefix(feature)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(is_name)
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn no_such_feature(id: &str) -> Failure {
    Failure::new(
        "no_such_feature",
        format!("there is no feature called {id}"),
    )
}

fn not_yours(what: &str) -> Failure {
    Failure::new("not_yours", format!("{what} is another program's"))
}

impl Features {
    /// Every command features have added, in order of name.
    #[must_use]
    pub fn commands(&self) -> Vec<Command> {
        let mut all: Vec<Command> = self
            .features
            .values()
            .flat_map(|feature| feature.commands.iter().cloned())
            .collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    }

    /// Every panel features have added, in order of name.
    #[must_use]
    pub fn panels(&self) -> Vec<Panel> {
        let mut all: Vec<Panel> = self
            .features
            .values()
            .flat_map(|feature| feature.panels.iter().cloned())
            .collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    }

    /// What each feature's status item says, in order of the features'
    /// names. A feature that says nothing has none.
    #[must_use]
    pub fn statuses(&self) -> Vec<Status> {
        self.features
            .iter()
            .filter(|(_, feature)| !feature.status.is_empty())
            .map(|(name, feature)| Status {
                feature: name.clone(),
                text: feature.status.clone(),
            })
            .collect()
    }

    /// The names of the features there are.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.features.keys().cloned().collect()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
    }

    /// The connection that added the feature called `id`.
    #[must_use]
    pub fn owner_of_feature(&self, id: &str) -> Option<Connection> {
        self.features.get(id).map(|feature| feature.connection)
    }

    /// The panel called `id`.
    #[must_use]
    pub fn panel(&self, id: &str) -> Option<&Panel> {
        self.features
            .values()
            .flat_map(|feature| &feature.panels)
            .find(|panel| panel.id == id)
    }

    /// The connection to tell when the command `id` is run.
    #[must_use]
    pub fn owner_of_command(&self, id: &str) -> Option<Connection> {
        self.features
            .values()
            .find(|feature| feature.commands.iter().any(|command| command.id == id))
            .map(|feature| feature.connection)
    }

    /// The connection to tell when something of the panel `id` is chosen.
    #[must_use]
    pub fn owner_of_panel(&self, id: &str) -> Option<Connection> {
        self.features
            .values()
            .find(|feature| feature.panels.iter().any(|panel| panel.id == id))
            .map(|feature| feature.connection)
    }

    /// Adds the feature `args` describes, for `connection`; or, if it has
    /// it already, makes it as it is now described.
    ///
    /// # Errors
    ///
    /// `bad_arguments` for a description that is wrong, `feature_taken`
    /// for a name another connection has.
    pub fn register(&mut self, args: &Value, connection: Connection) -> Result<Value, Failure> {
        let Some(id) = text(args, "id").filter(|id| is_name(id)) else {
            return Err(Failure::wrong(
                "a feature has an \"id\": small letters, digits, - and _, starting with a letter",
            ));
        };
        if let Some(held) = self.features.get(id)
            && held.connection != connection
        {
            return Err(Failure::new(
                "feature_taken",
                format!("another program has added a feature called {id}"),
            ));
        }
        let mut commands: Vec<Command> = Vec::new();
        for described in args
            .get("commands")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(command) = text(described, "id").filter(|command| is_named(command, id))
            else {
                return Err(Failure::wrong(format!(
                    "a command of {id} has an \"id\" that starts with \"{id}.\""
                )));
            };
            let Some(title) = text(described, "title").filter(|title| !title.is_empty()) else {
                return Err(Failure::wrong(format!(
                    "the command {command} has no \"title\""
                )));
            };
            if commands.iter().any(|each| each.id == command) {
                return Err(Failure::wrong(format!(
                    "the command {command} is there twice"
                )));
            }
            commands.push(Command {
                id: command.to_owned(),
                title: title.to_owned(),
                feature: id.to_owned(),
            });
        }
        let mut panels: Vec<Panel> = Vec::new();
        for described in args
            .get("panels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(panel) = text(described, "id").filter(|panel| is_named(panel, id)) else {
                return Err(Failure::wrong(format!(
                    "a panel of {id} has an \"id\" that starts with \"{id}.\""
                )));
            };
            let Some(title) = text(described, "title").filter(|title| !title.is_empty()) else {
                return Err(Failure::wrong(format!(
                    "the panel {panel} has no \"title\""
                )));
            };
            let Some(kind) = text(described, "kind").and_then(Kind::named) else {
                return Err(Failure::wrong(format!(
                    "the panel {panel} has a \"kind\": {}",
                    Kind::NAMED
                )));
            };
            if panels.iter().any(|each| each.id == panel) {
                return Err(Failure::wrong(format!("the panel {panel} is there twice")));
            }
            // A panel that was there keeps what it showed, if it is still
            // the kind of panel it was.
            let was = self.features.get(id).and_then(|feature| {
                feature
                    .panels
                    .iter()
                    .find(|was| was.id == panel && was.kind == kind)
            });
            let made = match was {
                Some(was) => Panel {
                    title: title.to_owned(),
                    ..was.clone()
                },
                None => Panel::new(panel, title, id, kind),
            };
            panels.push(made);
        }
        let status = self
            .features
            .get(id)
            .map(|feature| feature.status.clone())
            .unwrap_or_default();
        let (count_commands, count_panels) = (commands.len(), panels.len());
        self.features.insert(
            id.to_owned(),
            Feature {
                connection,
                commands,
                panels,
                status,
            },
        );
        Ok(json!({ "feature": id, "commands": count_commands, "panels": count_panels }))
    }

    /// Takes the feature called `args["id"]` away, if it is `connection`'s.
    ///
    /// # Errors
    ///
    /// `no_such_feature`, `not_yours`, or `bad_arguments` with no id.
    pub fn unregister(&mut self, args: &Value, connection: Connection) -> Result<Value, Failure> {
        let Some(id) = text(args, "id") else {
            return Err(Failure::wrong("which feature: \"id\""));
        };
        let Some(held) = self.features.get(id) else {
            return Err(no_such_feature(id));
        };
        if held.connection != connection {
            return Err(not_yours(&format!("the feature {id}")));
        }
        self.features.remove(id);
        Ok(json!({}))
    }

    /// Makes a panel show what `args` says: `items` for a list or a tree,
    /// `text` for a text, `columns` and `rows` for a table, `fields` for a
    /// form.
    ///
    /// # Errors
    ///
    /// `no_such_panel`, `not_yours`, or `bad_arguments` saying what is
    /// wrong with what it was given.
    pub fn set_panel(&mut self, args: &Value, connection: Connection) -> Result<Value, Failure> {
        let Some(id) = text(args, "panel") else {
            return Err(Failure::wrong("which panel: \"panel\""));
        };
        let Some(feature) = self
            .features
            .values_mut()
            .find(|feature| feature.panels.iter().any(|panel| panel.id == id))
        else {
            return Err(Failure::new(
                "no_such_panel",
                format!("there is no panel called {id}"),
            ));
        };
        if feature.connection != connection {
            return Err(not_yours(&format!("the panel {id}")));
        }
        let Some(panel) = feature.panels.iter_mut().find(|panel| panel.id == id) else {
            return Ok(json!({}));
        };
        let mut made = panel.clone();
        match made.kind {
            Kind::List => {
                let Some(described) = args.get("items").and_then(Value::as_array) else {
                    return Err(Failure::wrong(format!(
                        "{id} is a list: it is given \"items\""
                    )));
                };
                let mut items = Vec::new();
                for (place, item) in described.iter().enumerate() {
                    let Some(title) = text(item, "title") else {
                        return Err(Failure::wrong(format!("an item of {id} has a \"title\"")));
                    };
                    // An item with no id is known by its place.
                    items.push(Item {
                        id: text(item, "id").map_or_else(|| place.to_string(), str::to_owned),
                        title: title.to_owned(),
                        detail: text(item, "detail").unwrap_or_default().to_owned(),
                        ..Item::default()
                    });
                }
                made.items = items;
            }
            Kind::Text => {
                let Some(said) = text(args, "text") else {
                    return Err(Failure::wrong(format!(
                        "{id} is text: it is given \"text\""
                    )));
                };
                said.clone_into(&mut made.text);
            }
            Kind::Tree => {
                let Some(described) = args.get("items").and_then(Value::as_array) else {
                    return Err(Failure::wrong(format!(
                        "{id} is a tree: it is given \"items\", each with any \"children\""
                    )));
                };
                let Some(items) = branches(described, "", 0) else {
                    return Err(Failure::wrong(format!(
                        "an item of {id} has a \"title\", and its \"children\" are items"
                    )));
                };
                made.items = items;
            }
            Kind::Table => {
                let columns: Option<Vec<String>> = args
                    .get("columns")
                    .and_then(Value::as_array)
                    .and_then(|columns| {
                        columns
                            .iter()
                            .map(|column| column.as_str().map(str::to_owned))
                            .collect()
                    });
                let Some(columns) = columns.filter(|columns| !columns.is_empty()) else {
                    return Err(Failure::wrong(format!(
                        "{id} is a table: it is given \"columns\", the name of each"
                    )));
                };
                let Some(described) = args.get("rows").and_then(Value::as_array) else {
                    return Err(Failure::wrong(format!(
                        "{id} is a table: it is given \"rows\", each with its \"cells\""
                    )));
                };
                let mut rows = Vec::new();
                for (place, row) in described.iter().enumerate() {
                    let cells: Option<Vec<String>> = row
                        .get("cells")
                        .and_then(Value::as_array)
                        .and_then(|cells| {
                            cells
                                .iter()
                                .map(|cell| cell.as_str().map(str::to_owned))
                                .collect()
                        });
                    let Some(mut cells) = cells.filter(|cells| cells.len() <= columns.len()) else {
                        return Err(Failure::wrong(format!(
                            "a row of {id} has \"cells\": words, no more of them than there are columns"
                        )));
                    };
                    // A row that says less than there are columns says
                    // nothing under the rest.
                    cells.resize(columns.len(), String::new());
                    rows.push(Item {
                        id: text(row, "id").map_or_else(|| place.to_string(), str::to_owned),
                        title: cells.first().cloned().unwrap_or_default(),
                        cells,
                        ..Item::default()
                    });
                }
                made.columns = columns;
                made.items = rows;
            }
            Kind::Form => {
                let Some(described) = args.get("fields").and_then(Value::as_array) else {
                    return Err(Failure::wrong(format!(
                        "{id} is a form: it is given \"fields\""
                    )));
                };
                let mut fields: Vec<Field> = Vec::new();
                for field in described {
                    let field = read_field(field, id)?;
                    if fields.iter().any(|each| each.id == field.id) {
                        return Err(Failure::wrong(format!(
                            "the field {} of {id} is there twice",
                            field.id
                        )));
                    }
                    fields.push(field);
                }
                if let Some(submit) = args.get("submit") {
                    let Some(title) = submit.as_str().filter(|title| !title.is_empty()) else {
                        return Err(Failure::wrong(format!(
                            "what the button of {id} says: \"submit\", some words"
                        )));
                    };
                    title.clone_into(&mut made.submit);
                }
                made.fields = fields;
            }
        }
        *panel = made;
        Ok(json!({}))
    }

    /// Makes a feature's status item say `args["text"]`: one line, cut at
    /// [`LONGEST_STATUS`]. Saying nothing takes the item away. Whether it
    /// says something else than it did, with the answer.
    ///
    /// # Errors
    ///
    /// `no_such_feature`, `not_yours`, or `bad_arguments`.
    pub fn set_status(
        &mut self,
        args: &Value,
        connection: Connection,
    ) -> Result<(Value, bool), Failure> {
        let Some(id) = text(args, "feature") else {
            return Err(Failure::wrong("whose status item: \"feature\""));
        };
        let Some(said) = text(args, "text") else {
            return Err(Failure::wrong("what it says: \"text\", which may be empty"));
        };
        let Some(held) = self.features.get_mut(id) else {
            return Err(no_such_feature(id));
        };
        if held.connection != connection {
            return Err(not_yours(&format!("the feature {id}")));
        }
        // One line, and not a long one: it sits beside what drift says.
        let line: String = said
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(LONGEST_STATUS)
            .collect();
        let changed = held.status != line;
        held.status = line;
        Ok((json!({}), changed))
    }

    /// Takes away what every program added: drift has stopped listening.
    /// Whether there was anything.
    pub fn close_all(&mut self) -> bool {
        let had = !self.features.is_empty();
        self.features.clear();
        had
    }

    /// Takes away what `connection` added: its program has gone. Whether
    /// it had added anything.
    pub fn closed(&mut self, connection: Connection) -> bool {
        let before = self.features.len();
        self.features
            .retain(|_, feature| feature.connection != connection);
        self.features.len() != before
    }
}

/// A tree's items as `described`, each known by its id or, with none, by
/// its place under `path` ("0", "0.2", "0.2.1"). `None` if one has no
/// title, or its children are not items, or it goes too deep.
fn branches(described: &[Value], path: &str, depth: usize) -> Option<Vec<Item>> {
    if depth >= DEEPEST {
        return None;
    }
    let mut items = Vec::new();
    for (place, item) in described.iter().enumerate() {
        let title = text(item, "title")?;
        let here = if path.is_empty() {
            place.to_string()
        } else {
            format!("{path}.{place}")
        };
        let children = match item.get("children") {
            None => Vec::new(),
            Some(under) => branches(under.as_array()?, &here, depth + 1)?,
        };
        let open = match item.get("open") {
            None => false,
            Some(Value::Bool(open)) => *open,
            Some(_) => return None,
        };
        items.push(Item {
            id: text(item, "id").map_or(here, str::to_owned),
            title: title.to_owned(),
            detail: text(item, "detail").unwrap_or_default().to_owned(),
            children,
            open,
            cells: Vec::new(),
        });
    }
    Some(items)
}

/// A form's field as `described`, or what is wrong with it.
fn read_field(described: &Value, panel: &str) -> Result<Field, Failure> {
    let Some(id) = text(described, "id").filter(|id| is_name(id)) else {
        return Err(Failure::wrong(format!(
            "a field of {panel} has an \"id\": small letters, digits, - and _, starting with a letter"
        )));
    };
    let kind = match described.get("kind") {
        None => FieldKind::Text,
        Some(named) => match named.as_str() {
            Some("text") => FieldKind::Text,
            Some("check") => FieldKind::Check,
            Some("choice") => FieldKind::Choice,
            _ => {
                return Err(Failure::wrong(format!(
                    "the field {id} of {panel} has a \"kind\": \"text\", \"check\", or \"choice\""
                )));
            }
        },
    };
    let given = described.get("value");
    let mut options = Vec::new();
    let value = match kind {
        FieldKind::Text => match given {
            None => json!(""),
            Some(given @ Value::String(_)) => given.clone(),
            Some(_) => {
                return Err(Failure::wrong(format!(
                    "the field {id} of {panel} is text: its \"value\" is words"
                )));
            }
        },
        FieldKind::Check => match given {
            None => json!(false),
            Some(given @ Value::Bool(_)) => given.clone(),
            Some(_) => {
                return Err(Failure::wrong(format!(
                    "the field {id} of {panel} is a check: its \"value\" is true or false"
                )));
            }
        },
        FieldKind::Choice => {
            let said: Option<Vec<String>> = described
                .get("options")
                .and_then(Value::as_array)
                .and_then(|said| {
                    said.iter()
                        .map(|option| option.as_str().map(str::to_owned))
                        .collect()
                });
            let Some(said) = said.filter(|said| !said.is_empty()) else {
                return Err(Failure::wrong(format!(
                    "the field {id} of {panel} is a choice: it has \"options\", the words to choose between"
                )));
            };
            options = said;
            match given {
                None => json!(options[0]),
                Some(given) => {
                    if !given
                        .as_str()
                        .is_some_and(|chosen| options.iter().any(|option| option == chosen))
                    {
                        return Err(Failure::wrong(format!(
                            "the field {id} of {panel} is a choice: its \"value\" is one of its \"options\""
                        )));
                    }
                    given.clone()
                }
            }
        }
    };
    Ok(Field {
        id: id.to_owned(),
        label: text(described, "label").unwrap_or(id).to_owned(),
        kind,
        value,
        options,
    })
}

/// A feature's mark of a line: a dot in the margin, in one of a few
/// colours, with a note shown when the pointer is on it. A port of the
/// Mac's `FeatureMark`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The colour's name, as the engine keeps it (`marks.set`).
    pub color: String,
    /// What it says. Several features' marks of one line say one under
    /// another.
    pub note: String,
}

impl Mark {
    /// The colour it is drawn in, as `#rrggbb`: GNOME's palette, as the
    /// Mac's are the system's colours. A name that is not known is blue.
    #[must_use]
    pub fn drawn(&self) -> &'static str {
        match self.color.as_str() {
            "green" => "#33d17a",
            "yellow" => "#f6d32d",
            "orange" => "#ff7800",
            "red" => "#e01b24",
            "purple" => "#9141ac",
            "gray" => "#9a9996",
            _ => "#3584e4",
        }
    }
}

/// The marks the engine lists for a document (`marks.list`), by line, but
/// those of `skip` (flow's, drawn as flow's). A line that more than one
/// feature marked has the colour of the first, and every note.
#[must_use]
pub fn marks_by_line(listed: &Value, skip: &str) -> BTreeMap<u64, Mark> {
    let mut marks: BTreeMap<u64, Mark> = BTreeMap::new();
    for mark in listed
        .get("marks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if mark.get("owner").and_then(Value::as_str) == Some(skip) {
            continue;
        }
        let Some(line) = mark.get("line").and_then(Value::as_u64) else {
            continue;
        };
        let note = text(mark, "note").unwrap_or_default();
        match marks.get_mut(&line) {
            Some(there) => {
                if !note.is_empty() {
                    if !there.note.is_empty() {
                        there.note.push('\n');
                    }
                    there.note.push_str(note);
                }
            }
            None => {
                marks.insert(
                    line,
                    Mark {
                        color: text(mark, "color").unwrap_or("blue").to_owned(),
                        note: note.to_owned(),
                    },
                );
            }
        }
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_of_one_line_have_the_first_colour_and_every_note() {
        let listed = json!({"marks": [
            {"owner": "a", "line": 2, "note": "one", "color": "red"},
            {"owner": "b", "line": 2, "note": "two", "color": "green"},
            {"owner": "drift.flow", "line": 4, "note": "source", "color": "blue"},
            {"owner": "c", "line": 5}]});
        let marks = marks_by_line(&listed, "drift.flow");
        assert_eq!(marks.len(), 2);
        assert_eq!(
            marks[&2],
            Mark {
                color: "red".to_owned(),
                note: "one\ntwo".to_owned()
            }
        );
        assert_eq!(marks[&2].drawn(), "#e01b24");
        assert_eq!(marks[&5].drawn(), "#3584e4");
    }

    fn todo() -> Value {
        json!({
            "id": "todo", "title": "Todo",
            "commands": [{"id": "todo.add", "title": "Add to Todo"}],
            "panels": [
                {"id": "todo.list", "title": "Todo", "kind": "list"},
                {"id": "todo.tree", "title": "Tree", "kind": "tree"},
                {"id": "todo.table", "title": "Table", "kind": "table"},
                {"id": "todo.new", "title": "New", "kind": "form"},
                {"id": "todo.text", "title": "Text", "kind": "text"},
            ],
        })
    }

    #[test]
    fn a_feature_registers_its_commands_and_panels() {
        let mut features = Features::default();
        let answer = features.register(&todo(), 1).unwrap();
        assert_eq!(
            answer,
            json!({"feature": "todo", "commands": 1, "panels": 5})
        );
        assert_eq!(features.commands()[0].title, "Add to Todo");
        assert_eq!(features.owner_of_command("todo.add"), Some(1));
        assert_eq!(features.owner_of_panel("todo.list"), Some(1));
        assert_eq!(features.panel("todo.list").unwrap().kind, Kind::List);
    }

    #[test]
    fn a_name_is_small_letters_and_a_command_is_named_for_its_feature() {
        let mut features = Features::default();
        assert!(features.register(&json!({"id": "Todo"}), 1).is_err());
        assert!(features.register(&json!({"id": "1x"}), 1).is_err());
        let wrong = features
            .register(
                &json!({"id": "todo", "commands": [{"id": "other.add", "title": "x"}]}),
                1,
            )
            .unwrap_err();
        assert!(wrong.message.contains("starts with \"todo.\""));
        assert!(
            features
                .register(&json!({"id": "todo", "commands": [{"id": "todo.add"}]}), 1)
                .is_err()
        );
        assert!(
            features
                .register(&json!({"id": "todo", "panels": [{"id": "todo.p", "title": "P", "kind": "graph"}]}), 1)
                .is_err()
        );
    }

    #[test]
    fn a_name_belongs_to_the_connection_that_took_it() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        assert_eq!(
            features.register(&todo(), 2).unwrap_err().code,
            "feature_taken"
        );
        let args = json!({"panel": "todo.list", "items": []});
        assert_eq!(features.set_panel(&args, 2).unwrap_err().code, "not_yours");
        assert_eq!(
            features
                .unregister(&json!({"id": "todo"}), 2)
                .unwrap_err()
                .code,
            "not_yours"
        );
        assert!(features.closed(1));
        assert!(features.is_empty());
        assert!(features.register(&todo(), 2).is_ok());
    }

    #[test]
    fn a_list_s_items_are_known_by_their_ids_or_places() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        features
            .set_panel(
                &json!({"panel": "todo.list", "items": [{"title": "a"}, {"id": "x", "title": "b", "detail": "d"}]}),
                1,
            )
            .unwrap();
        let items = &features.panel("todo.list").unwrap().items;
        assert_eq!((items[0].id.as_str(), items[1].id.as_str()), ("0", "x"));
        assert_eq!(items[1].detail, "d");
        assert!(
            features
                .set_panel(&json!({"panel": "todo.list", "text": "x"}), 1)
                .is_err()
        );
        assert_eq!(
            features
                .set_panel(&json!({"panel": "todo.gone", "items": []}), 1)
                .unwrap_err()
                .code,
            "no_such_panel"
        );
    }

    #[test]
    fn a_tree_s_rows_are_known_by_their_place_under_rows() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        features
            .set_panel(
                &json!({"panel": "todo.tree", "items": [{"title": "a", "open": true, "children": [{"title": "b"}, {"title": "c"}]}]}),
                1,
            )
            .unwrap();
        let items = &features.panel("todo.tree").unwrap().items;
        assert!(items[0].open);
        assert_eq!(items[0].children[1].id, "0.1");
        assert!(
            features
                .set_panel(
                    &json!({"panel": "todo.tree", "items": [{"title": "a", "open": "yes"}]}),
                    1
                )
                .is_err()
        );
        let mut deep = json!({"title": "leaf"});
        for _ in 0..DEEPEST {
            deep = json!({"title": "x", "children": [deep]});
        }
        assert!(
            features
                .set_panel(&json!({"panel": "todo.tree", "items": [deep]}), 1)
                .is_err()
        );
    }

    #[test]
    fn a_table_s_rows_have_no_more_cells_than_columns() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        features
            .set_panel(
                &json!({"panel": "todo.table", "columns": ["A", "B"], "rows": [{"cells": ["x"]}]}),
                1,
            )
            .unwrap();
        let panel = features.panel("todo.table").unwrap();
        assert_eq!(panel.items[0].cells, vec!["x".to_owned(), String::new()]);
        assert!(
            features
                .set_panel(&json!({"panel": "todo.table", "columns": ["A"], "rows": [{"cells": ["x", "y"]}]}), 1)
                .is_err()
        );
        assert!(
            features
                .set_panel(
                    &json!({"panel": "todo.table", "columns": [], "rows": []}),
                    1
                )
                .is_err()
        );
    }

    #[test]
    fn a_form_s_fields_hold_what_their_kind_holds() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        features
            .set_panel(
                &json!({"panel": "todo.new", "submit": "Add", "fields": [
                    {"id": "title", "label": "What"},
                    {"id": "done", "kind": "check"},
                    {"id": "size", "kind": "choice", "options": ["small", "large"]}]}),
                1,
            )
            .unwrap();
        let panel = features.panel("todo.new").unwrap();
        assert_eq!(panel.submit, "Add");
        assert_eq!(panel.fields[0].value, json!(""));
        assert_eq!(panel.fields[1].value, json!(false));
        assert_eq!(panel.fields[1].label, "done");
        assert_eq!(panel.fields[2].value, json!("small"));
        for wrong in [
            json!([{"id": "a", "kind": "check", "value": "yes"}]),
            json!([{"id": "a", "kind": "choice", "options": []}]),
            json!([{"id": "a", "kind": "choice", "options": ["x"], "value": "y"}]),
            json!([{"id": "a"}, {"id": "a"}]),
            json!([{"id": "A"}]),
        ] {
            assert!(
                features
                    .set_panel(&json!({"panel": "todo.new", "fields": wrong}), 1)
                    .is_err()
            );
        }
    }

    #[test]
    fn registering_again_keeps_what_a_panel_of_the_same_kind_showed() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        features
            .set_panel(&json!({"panel": "todo.text", "text": "kept"}), 1)
            .unwrap();
        features
            .set_status(&json!({"feature": "todo", "text": "3 to do"}), 1)
            .unwrap();
        features.register(&todo(), 1).unwrap();
        assert_eq!(features.panel("todo.text").unwrap().text, "kept");
        assert_eq!(features.statuses()[0].text, "3 to do");
    }

    #[test]
    fn a_status_item_is_one_short_line() {
        let mut features = Features::default();
        features.register(&todo(), 1).unwrap();
        let long = "x".repeat(100);
        let (_, changed) = features
            .set_status(
                &json!({"feature": "todo", "text": format!("{long}\nmore")}),
                1,
            )
            .unwrap();
        assert!(changed);
        assert_eq!(features.statuses()[0].text.len(), LONGEST_STATUS);
        let (_, changed) = features
            .set_status(&json!({"feature": "todo", "text": long}), 1)
            .unwrap();
        assert!(!changed);
        features
            .set_status(&json!({"feature": "todo", "text": ""}), 1)
            .unwrap();
        assert!(features.statuses().is_empty());
    }
}
