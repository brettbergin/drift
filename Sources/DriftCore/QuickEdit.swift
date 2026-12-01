import Foundation

// What Quick Look and Quick Edit need that is not a window: a file's
// text as a preview shows it, and the project a file belongs to.

/// The text of a file as a preview shows it: all of a small file, the
/// start of a large one, and nothing of one that is not text.
///
/// A preview is drawn in the time someone holds the space bar for, so
/// it reads no more than it will show.
public struct FilePreview: Equatable, Sendable {
    /// The most of a file a preview reads unless told otherwise.
    public static let usualLimit = 4 * 1024 * 1024
    /// How far into a file it looks to see whether the file is text.
    private static let sniff = 8 * 1024

    /// What to show. Bytes that are not UTF-8 are shown as the
    /// replacement character.
    public let text: String
    /// Whether the file goes on past what is shown.
    public let isTruncated: Bool
    /// Whether the file is not text: `text` is then empty.
    public let isBinary: Bool
    /// What to say about what is shown, when it is not simply the
    /// file: that it is the start of it, or that it is not text.
    public let note: String?

    /// Reads up to `limit` bytes of the file at `url`. A file longer
    /// than that is cut after the last whole line inside the limit, or
    /// with no line ending there, at the last whole character.
    public init(contentsOf url: URL, limit: Int = FilePreview.usualLimit) throws {
        // Mapped: a file far past the limit is not read.
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        let size = data.count
        if data.prefix(Self.sniff).contains(0) {
            text = ""
            isTruncated = false
            isBinary = true
            note = "Not text: \(Self.count(size)) byte\(size == 1 ? "" : "s")"
            return
        }
        isBinary = false
        guard size > limit else {
            text = String(decoding: data, as: UTF8.self)
            isTruncated = false
            note = nil
            return
        }
        var shown = data.prefix(max(0, limit))
        if let lineEnd = shown.lastIndex(of: 0x0A) {
            shown = shown.prefix(through: lineEnd)
        } else {
            // Back to the start of a character: off the bytes that
            // continue one, and then off the byte that begins it if
            // what follows it was cut.
            var end = shown.endIndex
            while end > shown.startIndex, shown[end - 1] & 0xC0 == 0x80 { end -= 1 }
            if end > shown.startIndex, shown[end - 1] >= 0xC0 {
                let needs = shown[end - 1] >= 0xF0 ? 4 : (shown[end - 1] >= 0xE0 ? 3 : 2)
                if shown.endIndex - (end - 1) < needs { end -= 1 } else { end = shown.endIndex }
            } else {
                end = shown.endIndex
            }
            shown = shown[shown.startIndex..<end]
        }
        text = String(decoding: shown, as: UTF8.self)
        isTruncated = true
        note = "The first \(Self.count(shown.count)) bytes of \(Self.count(size))"
    }

    /// `number` with commas between its thousands, whatever the
    /// locale: this is read beside file sizes, not prose.
    private static func count(_ number: Int) -> String {
        var digits = String(number)
        var grouped = ""
        while digits.count > 3 {
            grouped = "," + digits.suffix(3) + grouped
            digits = String(digits.dropLast(3))
        }
        return digits + grouped
    }
}

/// The project a file belongs to: the nearest folder above it that is
/// one. What Quick Edit opens when it is asked for the whole project.
public enum ProjectRoot {
    /// What makes a folder a project: a repository, or a file one of
    /// the build tools drift knows reads.
    static let markers = [
        ".git", ".hg", "Cargo.toml", "package.json", "pyproject.toml", "setup.py", "requirements.txt", "go.mod",
        "Package.swift", "Makefile", "CMakeLists.txt",
    ]

    /// The nearest folder above the file at `path` that holds one of
    /// `markers`. The search stops at `stop`, which is not itself
    /// looked in: your home folder unless told otherwise, so that a
    /// stray Makefile there does not make a project of everything you
    /// own. Nil for a file in no project.
    public static func find(for path: String, stoppingAt stop: String? = nil) -> String? {
        let stop = stop ?? NSHomeDirectory()
        var folder = (path as NSString).deletingLastPathComponent
        while !folder.isEmpty, folder != "/", folder != stop {
            let here = folder
            if markers.contains(where: { FileManager.default.fileExists(atPath: here + "/" + $0) }) {
                return folder
            }
            folder = (folder as NSString).deletingLastPathComponent
        }
        return nil
    }
}
