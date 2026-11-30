//! Undo, as a tree: undoing and then editing starts a new branch and the
//! old one is kept. Redo follows the newest branch. (Nothing shows the
//! other branches yet; keeping them costs little and losing them is what
//! people curse linear undo for.)

use crate::edit::Transaction;
use crate::selection::Selections;

/// What kind of change a step was, which decides whether the next change
/// joins it in one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// One typed character that is not whitespace.
    TypingWord,
    /// One typed whitespace character.
    TypingSpace,
    /// One Backspace.
    DeletingBackward,
    /// One forward Delete.
    DeletingForward,
    /// Anything else. Always its own step.
    Other,
}

impl EditKind {
    fn joins_runs(self) -> bool {
        self != EditKind::Other
    }
}

/// One applied transaction and the transaction that takes it back.
pub struct Step {
    pub redo: Transaction,
    pub undo: Transaction,
}

struct Node {
    parent: Option<usize>,
    /// Oldest first. More than one when changes were joined.
    steps: Vec<Step>,
    kind: EditKind,
    before: Selections,
    after: Selections,
    /// Newest last.
    children: Vec<usize>,
}

/// A place in the tree: a node, or `None` for the text as first opened.
type Position = Option<usize>;

#[derive(Default)]
pub struct History {
    nodes: Vec<Node>,
    /// Children of the starting point, newest last.
    roots: Vec<usize>,
    current: Position,
    saved: Position,
    /// Set when the text was never saved at all: then no place in the
    /// tree is the saved one, the starting point included.
    never_saved: bool,
    /// Set when something happened that ends a run of typing.
    sealed: bool,
    group_depth: usize,
    /// The node the open group is collecting into.
    group_node: Option<usize>,
}

impl History {
    /// Records a change that has just been applied.
    pub fn record(&mut self, step: Step, before: &Selections, after: &Selections, kind: EditKind) {
        let join = match (self.group_depth > 0, self.group_node, self.current) {
            (true, Some(node), _) => Some(node),
            (true, None, _) => None,
            (false, _, Some(node)) => {
                let last = &self.nodes[node];
                (!self.sealed && kind.joins_runs() && last.kind == kind && last.children.is_empty())
                    .then_some(node)
            }
            (false, _, None) => None,
        };
        match join {
            Some(node) => {
                self.nodes[node].steps.push(step);
                self.nodes[node].after = after.clone();
            }
            None => {
                let node = self.nodes.len();
                self.nodes.push(Node {
                    parent: self.current,
                    steps: vec![step],
                    kind,
                    before: before.clone(),
                    after: after.clone(),
                    children: Vec::new(),
                });
                match self.current {
                    Some(parent) => self.nodes[parent].children.push(node),
                    None => self.roots.push(node),
                }
                self.current = Some(node);
                if self.group_depth > 0 {
                    self.group_node = Some(node);
                }
            }
        }
        self.sealed = false;
    }

    /// The next change starts a new undo step.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    /// Everything recorded until the matching [`History::end_group`] is
    /// one undo step. Groups nest.
    pub fn begin_group(&mut self) {
        self.group_depth += 1;
    }

    pub fn end_group(&mut self) {
        self.group_depth = self.group_depth.saturating_sub(1);
        if self.group_depth == 0 {
            self.group_node = None;
            self.sealed = true;
        }
    }

    /// Steps back: the transactions to apply, in order, and the selections
    /// to restore.
    pub fn undo(&mut self) -> Option<(Vec<Transaction>, Selections)> {
        let node = &self.nodes[self.current?];
        let transactions = node
            .steps
            .iter()
            .rev()
            .map(|step| step.undo.clone())
            .collect();
        let selections = node.before.clone();
        self.current = node.parent;
        self.sealed = true;
        Some((transactions, selections))
    }

    /// Steps forward along the newest branch.
    pub fn redo(&mut self) -> Option<(Vec<Transaction>, Selections)> {
        let next = match self.current {
            Some(node) => self.nodes[node].children.last().copied(),
            None => self.roots.last().copied(),
        }?;
        let node = &self.nodes[next];
        let transactions = node.steps.iter().map(|step| step.redo.clone()).collect();
        let selections = node.after.clone();
        self.current = Some(next);
        self.sealed = true;
        Some((transactions, selections))
    }

    /// The text as it is now is what is on disk.
    pub fn mark_saved(&mut self) {
        self.saved = self.current;
        self.never_saved = false;
        self.sealed = true;
    }

    /// Nothing is on disk: the text is unsaved wherever undo goes, until
    /// it is saved.
    pub fn mark_unsaved(&mut self) {
        self.never_saved = true;
    }

    /// Whether the text differs from what was last saved.
    pub fn is_dirty(&self) -> bool {
        self.never_saved || self.current != self.saved
    }
}
