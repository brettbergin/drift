//! An open document: a buffer, and the file it came from if it has one.
//! Also the conversions between the positions the shell uses (lines and
//! UTF-16 units) and the byte offsets everything inside uses.

use std::path::{Path, PathBuf};

use drift_buffer::file::{DiskState, Encoding, FileFormat, FileStamp, LineEnding, disk_state};
use drift_buffer::{Buffer, IndentStyle};
use serde_json::{Value, json};

/// The file a document is saved to.
pub struct FileState {
    /// Canonical, so one file is one document however it was named.
    pub path: PathBuf,
    /// The file as it was when drift last read or wrote it.
    pub stamp: FileStamp,
}

pub struct Document {
    pub id: u64,
    pub buffer: Buffer,
    pub file: Option<FileState>,
    pub format: FileFormat,
    pub is_binary: bool,
}

impl Document {
    pub fn untitled(id: u64) -> Self {
        Self {
            id,
            buffer: Buffer::new(),
            file: None,
            format: FileFormat {
                encoding: Encoding::Utf8,
                line_ending: LineEnding::Lf,
            },
            is_binary: false,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }

    /// The byte offset of a line and UTF-16 column. A column past the end
    /// of the line is the end of the line; a line past the last is the end
    /// of the text.
    pub fn offset_at(&self, line: u64, column: u64) -> usize {
        let text = self.buffer.text();
        let Ok(line) = usize::try_from(line) else {
            return text.len_bytes();
        };
        if line >= text.len_lines() {
            return text.len_bytes();
        }
        let range = text.line_range(line);
        let line_units = text.byte_to_utf16(range.start);
        let column = usize::try_from(column).unwrap_or(usize::MAX);
        text.utf16_to_byte(line_units.saturating_add(column))
            .min(range.end)
    }

    /// The byte offset of a UTF-16 offset into the whole text.
    pub fn offset_at_utf16(&self, units: u64) -> usize {
        self.buffer
            .text()
            .utf16_to_byte(usize::try_from(units).unwrap_or(usize::MAX))
    }

    /// A byte offset as `{line, column}` with the column in UTF-16 units.
    fn position(&self, offset: usize) -> Value {
        let text = self.buffer.text();
        let line = text.byte_to_line(offset);
        let column = text.byte_to_utf16(offset) - text.byte_to_utf16(text.line_to_byte(line));
        json!({"line": line, "column": column})
    }

    /// What every editing and cursor command answers with: enough for the
    /// shell to follow the caret without asking again.
    pub fn change(&self, changed: bool) -> Value {
        let text = self.buffer.text();
        let primary = self.buffer.selections().primary();
        json!({
            "changed": changed,
            "revision": self.buffer.revision(),
            "lines": text.len_lines(),
            "dirty": self.buffer.is_dirty(),
            "cursors": self.buffer.selections().len(),
            "caret": self.position(primary.head),
            "selection": {"start": text.byte_to_utf16(primary.start()), "end": text.byte_to_utf16(primary.end())},
        })
    }

    /// Everything about the document the shell shows around the text.
    pub fn info(&self) -> Value {
        let text = self.buffer.text();
        let primary = self.buffer.selections().primary();
        let name = self.path().and_then(Path::file_name).map_or_else(
            || "untitled".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let disk = match &self.file {
            None => "none",
            Some(file) => match disk_state(&file.path, &file.stamp) {
                DiskState::Unchanged => "unchanged",
                DiskState::Changed => "changed",
                DiskState::Missing => "missing",
            },
        };
        let (indent_tabs, indent_width) = match self.buffer.indent_style() {
            IndentStyle::Tabs => (true, 4),
            IndentStyle::Spaces(width) => (false, width),
        };
        json!({
            "id": self.id,
            "path": self.path().map(|path| path.to_string_lossy().into_owned()),
            "name": name,
            "dirty": self.buffer.is_dirty(),
            "revision": self.buffer.revision(),
            "lines": text.len_lines(),
            "length": text.len_utf16(),
            "encoding": match self.format.encoding {
                Encoding::Utf8 => "utf8",
                Encoding::Utf8Bom => "utf8_bom",
                Encoding::Utf16Le => "utf16_le",
                Encoding::Utf16Be => "utf16_be",
                Encoding::Latin1 => "latin1",
            },
            "line_ending": match self.format.line_ending {
                LineEnding::Lf => "lf",
                LineEnding::Crlf => "crlf",
                LineEnding::Mixed => "mixed",
            },
            "indent_tabs": indent_tabs,
            "indent_width": indent_width,
            "binary": self.is_binary,
            "disk": disk,
            "cursors": self.buffer.selections().len(),
            "caret": self.position(primary.head),
            "selection": {"start": text.byte_to_utf16(primary.start()), "end": text.byte_to_utf16(primary.end())},
        })
    }
}
