//! A document's syntax tree, kept up to date without holding up typing.
//!
//! A small file is parsed when it is opened and again, from what the
//! edit left, after each edit: that takes well under a millisecond. A
//! large one is different. Its first parse can take half a second, and
//! when its text is not what the grammar expects (a file that is not
//! really Python, a quote left open near the top) so can every parse
//! after it, because little of the old tree can be kept. So past
//! [`PARSE_NOW_BYTES`] nothing slow happens on the thread that types:
//!
//! - A parse runs here only while parses of this document are known to
//!   be quick, and then for a few milliseconds at most. Otherwise it
//!   runs on a thread of its own against a copy of the text (the rope
//!   makes a copy a pointer).
//! - Meanwhile the colors come from the tree before it, moved along
//!   with the edits, and the viewport says more is coming.
//! - A tree that is replaced is freed on another thread too. Freeing a
//!   tree of a five megabyte file is freeing a million nodes.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, mpsc::Receiver};
use std::thread;
use std::time::{Duration, Instant};

use drift_buffer::{Buffer, Changes, TextChange};
use drift_rope::Rope;
use drift_syntax::{Fold, Language, Languages, Role, Span, Symbol, Syntax, Tree, parse_apart};

/// The most text that is parsed before a file is shown. More than this
/// is parsed apart, and shown uncolored until that is done.
pub const PARSE_NOW_BYTES: usize = 256 * 1024;

/// How long a parse of a large file may hold up the command that caused
/// it before it is moved to a thread.
const PARSE_BUDGET: Duration = Duration::from_millis(3);

/// A parse running on another thread.
struct Job {
    /// The tree, if the parse was not given up, and how long it took.
    result: Receiver<(Option<Tree>, Duration)>,
    /// What has changed in the text since the copy the job is parsing.
    since: Vec<TextChange>,
    stop: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        // Nobody is waiting for it any more.
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// One document's tree and the parse that may be under way for it.
pub struct DocSyntax {
    syntax: Syntax,
    job: Option<Job>,
    /// Whether the last parse of this document took longer than a
    /// command may be held up for. While it did, parses go straight to
    /// a thread without being tried here first.
    slow: bool,
    /// Whether the text is past [`PARSE_NOW_BYTES`], as of the last look.
    large: bool,
}

impl DocSyntax {
    /// A document in `language`, not yet parsed.
    pub fn new(language: Arc<Language>) -> Self {
        Self {
            syntax: Syntax::new(language),
            job: None,
            // A first parse of a large file is never quick.
            slow: true,
            large: false,
        }
    }

    /// Lets go of a tree that is no longer wanted, somewhere that
    /// freeing it holds nothing up.
    fn discard(&self, tree: Option<Tree>) {
        let Some(tree) = tree else {
            return;
        };
        if self.large {
            // If no thread can be had, it is freed here after all.
            let _ = thread::Builder::new()
                .name("drift-free".to_string())
                .spawn(move || drop(tree));
        }
    }

    /// Takes in what has changed in `buffer` since the last time, and
    /// brings the tree up to date or sets that going.
    pub fn follow(&mut self, buffer: &mut Buffer) {
        match buffer.take_changes() {
            Changes::Exact(changes) => {
                if !changes.is_empty() {
                    self.syntax.edit(&changes);
                    if let Some(job) = &mut self.job {
                        job.since.extend(changes);
                    }
                }
            }
            Changes::Lost => {
                let old = self.syntax.reset();
                self.discard(old);
                self.job = None;
            }
        }
        self.catch_up(buffer.text(), false);
    }

    /// Starts again from nothing: the text is not the text the tree was
    /// following (a file read again from disk).
    pub fn restart(&mut self, buffer: &mut Buffer) {
        let _ = buffer.take_changes();
        let old = self.syntax.reset();
        self.discard(old);
        self.job = None;
        self.slow = true;
        self.catch_up(buffer.text(), false);
    }

    /// Takes a parse that has finished elsewhere, and if the tree is
    /// still behind `text`, parses now if that is quick and elsewhere if
    /// it is not. With `wait`, does not return until the tree is current.
    pub fn catch_up(&mut self, text: &Rope, wait: bool) {
        self.large = text.len_bytes() > PARSE_NOW_BYTES;
        if let Some(job) = &self.job {
            let outcome = if wait {
                job.result.recv().ok()
            } else {
                match job.result.try_recv() {
                    Ok(outcome) => Some(outcome),
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => None,
                }
            };
            let since = self
                .job
                .take()
                .map(|job| job.since.clone())
                .unwrap_or_default();
            if let Some((Some(tree), took)) = outcome {
                self.slow = took > PARSE_BUDGET;
                let old = self.syntax.adopt_after(tree, &since);
                self.discard(old);
            }
        }
        if self.syntax.is_current() {
            return;
        }
        if wait || !self.large {
            self.syntax.parse(text);
            return;
        }
        // With a tree to start from a parse is nearly always quick, and
        // then it is done here, with the colors right in the same frame.
        // Where the last one was not quick, the next will not be.
        if !self.slow && self.syntax.tree().is_some() {
            if self.syntax.parse_within(text, PARSE_BUDGET) {
                return;
            }
            self.slow = true;
        }
        self.start(text);
    }

    /// Sets a parse of `text` going on a thread of its own.
    fn start(&mut self, text: &Rope) {
        let (sender, result) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (language, copy, old) = (
            self.syntax.language().clone(),
            text.clone(),
            self.syntax.tree().cloned(),
        );
        let stopped = stop.clone();
        let spawned = thread::Builder::new()
            .name("drift-parse".to_string())
            .spawn(move || {
                let started = Instant::now();
                let tree = parse_apart(&language, &copy, old.as_ref(), &stopped);
                // The copy of the old tree goes before the answer does,
                // so that it is never the last one standing over there.
                drop(old);
                let _ = sender.send((tree, started.elapsed()));
            });
        match spawned {
            Ok(_) => {
                self.job = Some(Job {
                    result,
                    since: Vec::new(),
                    stop,
                });
            }
            // No thread to be had: here, then.
            Err(_) => {
                self.syntax.parse(text);
            }
        }
    }

    /// The bytes of the next larger thing the tree sees around `range`.
    pub fn enclosing(&self, range: Range<usize>) -> Option<Range<usize>> {
        self.syntax.enclosing(range)
    }

    /// Whether the byte at `offset` is code: not in a string or a
    /// comment, as the tree has it.
    pub fn is_code(&self, text: &Rope, offset: usize, languages: &mut Languages) -> bool {
        !self
            .syntax
            .highlight(text, offset..offset + 1, languages)
            .iter()
            .any(|span| matches!(span.role, Role::String | Role::Comment | Role::Escape))
    }

    /// The pair the bracket at byte `at` of `text` is one of.
    pub fn bracket_pair(&self, text: &Rope, at: usize) -> Option<(usize, usize)> {
        self.syntax.bracket_pair(text, at)
    }

    /// What `text` defines, in the order of the text.
    pub fn outline(&self, text: &Rope) -> Vec<Symbol> {
        self.syntax.outline(text)
    }

    /// Every fold that starts on one of `lines`.
    pub fn folds(&self, text: &Rope, lines: Range<usize>, tab_width: usize) -> Vec<Fold> {
        self.syntax.folds(text, lines, tab_width)
    }

    /// The lines of `lines` that a fold starts on.
    pub fn fold_starts(&self, text: &Rope, lines: Range<usize>, tab_width: usize) -> Vec<usize> {
        self.syntax.fold_starts(text, lines, tab_width)
    }

    /// The fold that starts on `line`, or the innermost one it is in.
    pub fn fold_around(&self, text: &Rope, line: usize, tab_width: usize) -> Option<Fold> {
        self.syntax.fold_around(text, line, tab_width)
    }

    /// The innermost fold `line` is in, leaving out one it starts.
    pub fn fold_outside(&self, text: &Rope, line: usize, tab_width: usize) -> Option<Fold> {
        self.syntax.fold_outside(text, line, tab_width)
    }

    /// Whether the colors may change without the text changing: a parse
    /// is owed or under way.
    pub fn pending(&self) -> bool {
        !self.syntax.is_current()
    }

    /// What each piece of `range` of `text` is.
    pub fn highlight(
        &self,
        text: &Rope,
        range: Range<usize>,
        languages: &mut Languages,
    ) -> Vec<Span> {
        self.syntax.highlight(text, range, languages)
    }
}

impl Drop for DocSyntax {
    fn drop(&mut self) {
        let old = self.syntax.reset();
        self.discard(old);
    }
}
