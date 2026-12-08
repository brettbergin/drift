//! A feature's panel as a window shows it: what the panel shows, which
//! row of a list, a tree, or a table is selected, which rows of a tree a
//! person has opened and closed, and what they have put in a form. A port
//! of the Mac's `FeatureList`.
//!
//! A feature changes what its panel shows whenever it likes, and often
//! right after a row is chosen. The selection stays on the item it was
//! on, known by its id, for as long as that item is there; a row of a
//! tree stays open or closed as a person left it; and a field of a form
//! holds what they put in it until the feature gives it something else.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::features::{Field, FieldKind, Item, Kind, Panel};

/// A row, as it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// What it is.
    pub item: Item,
    /// How far in it is: 0 for a row under nothing.
    pub depth: usize,
    /// Whether it is open, for a row of a tree with rows under it. `None`
    /// for one with none, and for a row of a list or a table.
    pub opens: Option<bool>,
}

/// A panel as it is shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeatureList {
    panel: Option<Panel>,
    selection: usize,
    lines: Vec<Line>,
    /// The rows of a tree a person has opened (true) or closed, by id.
    opened: HashMap<String, bool>,
    /// What a person has put in a form's fields, by id.
    edited: HashMap<String, Value>,
}

impl FeatureList {
    /// The panel that is shown, if one is.
    #[must_use]
    pub fn panel(&self) -> Option<&Panel> {
        self.panel.as_ref()
    }

    /// The row that is selected. 0 when there are no rows.
    #[must_use]
    pub fn selection(&self) -> usize {
        self.selection
    }

    /// The rows that show: a list's or a table's items, and those of a
    /// tree that are under nothing closed. A text and a form have none.
    #[must_use]
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// What a text panel says. Any other says nothing.
    #[must_use]
    pub fn text(&self) -> &str {
        match &self.panel {
            Some(panel) if panel.kind == Kind::Text => &panel.text,
            _ => "",
        }
    }

    /// What a table's columns are called. Any other has none.
    #[must_use]
    pub fn columns(&self) -> &[String] {
        match &self.panel {
            Some(panel) if panel.kind == Kind::Table => &panel.columns,
            _ => &[],
        }
    }

    /// A form's fields. Any other has none.
    #[must_use]
    pub fn fields(&self) -> &[Field] {
        match &self.panel {
            Some(panel) if panel.kind == Kind::Form => &panel.fields,
            _ => &[],
        }
    }

    /// What each field of a form holds now, by its id: what a person put
    /// there, or else what the feature gave it. What is sent when the
    /// form is submitted.
    #[must_use]
    pub fn values(&self) -> BTreeMap<String, Value> {
        self.fields()
            .iter()
            .map(|field| {
                (
                    field.id.clone(),
                    self.edited
                        .get(&field.id)
                        .cloned()
                        .unwrap_or_else(|| field.value.clone()),
                )
            })
            .collect()
    }

    /// The item the selection is on.
    #[must_use]
    pub fn selected(&self) -> Option<&Item> {
        self.lines.get(self.selection).map(|line| &line.item)
    }

    /// Shows `panel` as it is now. The selection stays on the item it was
    /// on if that is still there, wherever it is now; if it has gone, on
    /// the row it was on, or the last. Another panel than the one that
    /// was shown starts at its top.
    pub fn show(&mut self, panel: Option<Panel>) {
        let same =
            self.panel.as_ref().map(|panel| &panel.id) == panel.as_ref().map(|panel| &panel.id);
        let was = if same {
            self.selected().map(|item| item.id.clone())
        } else {
            None
        };
        let row = if same { self.selection } else { 0 };
        if same {
            // A field keeps what a person put in it while the feature
            // gives it what it gave before.
            let before: HashMap<String, Field> = self
                .fields()
                .iter()
                .map(|field| (field.id.clone(), field.clone()))
                .collect();
            let now: Vec<Field> = panel
                .as_ref()
                .filter(|panel| panel.kind == Kind::Form)
                .map(|panel| panel.fields.clone())
                .unwrap_or_default();
            self.edited.retain(|id, _| {
                now.iter()
                    .any(|field| &field.id == id && Some(field) == before.get(id))
            });
        } else {
            self.opened.clear();
            self.edited.clear();
        }
        self.panel = panel;
        self.lay_out();
        match was.and_then(|was| self.lines.iter().position(|line| line.item.id == was)) {
            Some(now) => self.selection = now,
            None => self.select(row),
        }
    }

    /// Works out which rows show.
    fn lay_out(&mut self) {
        let Some(panel) = &self.panel else {
            self.lines.clear();
            return;
        };
        self.lines = match panel.kind {
            Kind::List | Kind::Table => panel
                .items
                .iter()
                .map(|item| Line {
                    item: item.clone(),
                    depth: 0,
                    opens: None,
                })
                .collect(),
            Kind::Tree => {
                let mut shown = Vec::new();
                add(&panel.items, 0, &self.opened, &mut shown);
                shown
            }
            Kind::Text | Kind::Form => Vec::new(),
        };
    }

    /// Selects row `index`, or the nearest there is.
    pub fn select(&mut self, index: usize) {
        self.selection = index.min(self.lines.len().saturating_sub(1));
    }

    /// Moves the selection by `delta` rows, stopping at the ends.
    pub fn move_by(&mut self, delta: isize) {
        self.select(self.selection.saturating_add_signed(delta));
    }

    /// Opens or closes the selected row and stays on it.
    fn set_open(&mut self, open: bool) {
        let Some(id) = self.selected().map(|item| item.id.clone()) else {
            return;
        };
        self.opened.insert(id.clone(), open);
        self.lay_out();
        if let Some(now) = self.lines.iter().position(|line| line.item.id == id) {
            self.selection = now;
        }
    }

    /// What the right arrow does in a tree: opens the selected row, or, if
    /// it is open, goes to the first row under it.
    pub fn open(&mut self) {
        match self.lines.get(self.selection).and_then(|line| line.opens) {
            Some(false) => self.set_open(true),
            Some(true) => self.move_by(1),
            None => {}
        }
    }

    /// What the left arrow does in a tree: closes the selected row, or, if
    /// there is nothing of it to close, goes to the row it is under.
    pub fn close(&mut self) {
        let Some(line) = self.lines.get(self.selection) else {
            return;
        };
        if line.opens == Some(true) {
            self.set_open(false);
        } else if let Some(above) = self.lines[..self.selection]
            .iter()
            .rposition(|above| above.depth < line.depth)
        {
            self.select(above);
        }
    }

    /// Opens the selected row of a tree if it is closed, and closes it if
    /// it is open.
    pub fn toggle(&mut self) {
        if let Some(open) = self.lines.get(self.selection).and_then(|line| line.opens) {
            self.set_open(!open);
        }
    }

    /// Puts `value` in the field called `id`, as a person does. What the
    /// field cannot hold, it does not take: a check holds true or false, a
    /// choice one of its options, and text any words.
    pub fn set(&mut self, id: &str, value: Value) {
        let Some(field) = self.fields().iter().find(|field| field.id == id) else {
            return;
        };
        let takes = match (&field.kind, &value) {
            (FieldKind::Text, Value::String(_)) | (FieldKind::Check, Value::Bool(_)) => true,
            (FieldKind::Choice, Value::String(chosen)) => field.options.contains(chosen),
            _ => false,
        };
        if takes {
            self.edited.insert(id.to_owned(), value);
        }
    }
}

fn add(items: &[Item], depth: usize, opened: &HashMap<String, bool>, shown: &mut Vec<Line>) {
    for item in items {
        let open =
            (!item.children.is_empty()).then(|| opened.get(&item.id).copied().unwrap_or(item.open));
        shown.push(Line {
            item: item.clone(),
            depth,
            opens: open,
        });
        if open == Some(true) {
            add(&item.children, depth + 1, opened, shown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::Features;
    use serde_json::json;

    fn panel(kind: &str, args: Value) -> Panel {
        let mut features = Features::default();
        features
            .register(
                &json!({"id": "f", "panels": [{"id": "f.p", "title": "P", "kind": kind}]}),
                1,
            )
            .unwrap();
        let mut args = args;
        args["panel"] = json!("f.p");
        features.set_panel(&args, 1).unwrap();
        features.panel("f.p").unwrap().clone()
    }

    fn list(ids: &[&str]) -> Panel {
        let items: Vec<Value> = ids
            .iter()
            .map(|id| json!({"id": id, "title": id}))
            .collect();
        panel("list", json!({ "items": items }))
    }

    #[test]
    fn the_selection_stays_on_its_item_wherever_it_goes() {
        let mut shown = FeatureList::default();
        shown.show(Some(list(&["a", "b", "c"])));
        shown.move_by(2);
        assert_eq!(shown.selected().unwrap().id, "c");
        shown.show(Some(list(&["c", "a", "b"])));
        assert_eq!(shown.selection(), 0);
        // Gone: the row it was on, or the last.
        shown.move_by(2);
        shown.show(Some(list(&["x"])));
        assert_eq!(shown.selected().unwrap().id, "x");
        shown.move_by(-5);
        assert_eq!(shown.selection(), 0);
    }

    #[test]
    fn a_tree_opens_and_closes_and_keeps_what_a_person_did() {
        let tree = |open: bool| {
            panel(
                "tree",
                json!({"items": [
                    {"id": "a", "title": "A", "open": open, "children": [{"id": "a1", "title": "A1"}]},
                    {"id": "b", "title": "B"}]}),
            )
        };
        let mut shown = FeatureList::default();
        shown.show(Some(tree(false)));
        assert_eq!(shown.lines().len(), 2);
        assert_eq!(shown.lines()[0].opens, Some(false));
        shown.open();
        assert_eq!(shown.lines().len(), 3);
        shown.open();
        assert_eq!(shown.selected().unwrap().id, "a1");
        assert_eq!(shown.lines()[1].depth, 1);
        shown.close();
        assert_eq!(shown.selected().unwrap().id, "a");
        // Set again saying closed: it stays as the person left it.
        shown.show(Some(tree(false)));
        assert_eq!(shown.lines().len(), 3);
        shown.toggle();
        assert_eq!(shown.lines().len(), 2);
    }

    #[test]
    fn a_field_keeps_what_a_person_typed_until_the_feature_gives_it_else() {
        let form = |value: &str| {
            panel(
                "form",
                json!({"fields": [{"id": "t", "value": value}, {"id": "c", "kind": "check"},
                    {"id": "s", "kind": "choice", "options": ["x", "y"]}]}),
            )
        };
        let mut shown = FeatureList::default();
        shown.show(Some(form("")));
        shown.set("t", json!("typed"));
        shown.set("c", json!("not a bool"));
        shown.set("s", json!("z"));
        shown.set("s", json!("y"));
        assert_eq!(
            shown.values(),
            BTreeMap::from([
                ("c".to_owned(), json!(false)),
                ("s".to_owned(), json!("y")),
                ("t".to_owned(), json!("typed")),
            ])
        );
        shown.show(Some(form("")));
        assert_eq!(shown.values()["t"], json!("typed"));
        shown.show(Some(form("new")));
        assert_eq!(shown.values()["t"], json!("new"));
        assert_eq!(shown.values()["s"], json!("y"));
    }

    #[test]
    fn another_panel_starts_at_its_top() {
        let mut shown = FeatureList::default();
        shown.show(Some(list(&["a", "b"])));
        shown.move_by(1);
        shown.show(Some(panel("text", json!({"text": "hello"}))));
        assert_eq!(shown.text(), "hello");
        assert!(shown.lines().is_empty());
        assert_eq!(shown.selection(), 0);
        shown.show(None);
        assert!(shown.panel().is_none());
    }
}
