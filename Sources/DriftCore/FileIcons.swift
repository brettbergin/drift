import Foundation

/// Which picture the folder tree shows beside a name (docs/icons.md).
///
/// A file's is looked for by its whole name, then by its extensions,
/// longest first, then by the language a pack knows it as; a folder's
/// by its name. The table that says so, and the pictures, are in the
/// app's `icons` folder: Material Icon Theme's (`icons/NOTICE.md`),
/// which `Scripts/icons.py` writes.
///
/// This says only which picture, by its name; drawing it is the
/// tree's (`FileIconImages`, in DriftUI).
public struct FileIcons: Sendable {
    private struct Table: Decodable {
        var file: String
        var folder: String
        var names: [String: String]
        var extensions: [String: String]
        var folders: [String: String]
        var languages: [String: String]
        var light: [String]
    }

    private let table: Table
    private let light: Set<String>

    /// Reads the table: what `icons.json` holds.
    public init(data: Data) throws {
        table = try JSONDecoder().decode(Table.self, from: data)
        light = Set(table.light)
    }

    /// Reads the table in `folder`, where the pictures are too.
    public init(folder: URL) throws {
        try self.init(data: Data(contentsOf: folder.appendingPathComponent("icons.json")))
    }

    /// The picture of a file called `name`, in a folder called
    /// `parent` if that is known, that a pack knows as `language` if
    /// one does.
    public func file(named name: String, in parent: String? = nil, language: String? = nil) -> String {
        let name = name.lowercased()
        // Some names are known only in a folder: `.github/FUNDING.yml`.
        if let parent, !parent.isEmpty, let icon = table.names[parent.lowercased() + "/" + name] {
            return icon
        }
        if let icon = table.names[name] { return icon }
        // Every extension the name has, longest first: `a.d.ts` is
        // `d.ts` before it is `ts`, and `.env` is `env`.
        var rest = Substring(name)
        while let dot = rest.firstIndex(of: ".") {
            rest = rest[rest.index(after: dot)...]
            if let icon = table.extensions[String(rest)] { return icon }
        }
        if let language, let icon = table.languages[language] { return icon }
        return table.file
    }

    /// The picture of a folder called `name`, open or closed. `.name`,
    /// `_name`, `-name`, and `__name__` are `name`.
    public func folder(named name: String, open: Bool) -> String {
        let name = name.lowercased()
        var tries = [name]
        if let first = name.first, "._-".contains(first), name.count > 1 {
            tries.append(String(name.dropFirst()))
        }
        if name.hasPrefix("__"), name.hasSuffix("__"), name.count > 4 {
            tries.append(String(name.dropFirst(2).dropLast(2)))
        }
        let icon = tries.lazy.compactMap { table.folders[$0] }.first ?? table.folder
        return open ? icon + "-open" : icon
    }

    /// The picture of an entry of a tree: a folder's as it is `open`
    /// or not, a file's by its name, the folder it is in, and its
    /// language.
    public func icon(for entry: Workspace.Entry, open: Bool) -> String {
        if entry.kind == .folder { return folder(named: entry.name, open: open) }
        let parent = entry.path.split(separator: "/").dropLast().last.map(String.init)
        return file(named: entry.name, in: parent, language: entry.language)
    }

    /// The picture to draw for `icon` on a light background or a dark
    /// one: some have one drawn for a light background.
    public func picture(of icon: String, light: Bool) -> String {
        light && self.light.contains(icon) ? icon + "_light" : icon
    }

    /// Every picture the table can name: each icon, a folder's open
    /// form, and the ones for a light background.
    public var pictures: Set<String> {
        let closed = Set(table.folders.values).union([table.folder])
        var all = Set(table.names.values).union(table.extensions.values).union(table.languages.values)
        all.insert(table.file)
        all.formUnion(closed)
        all.formUnion(closed.map { $0 + "-open" })
        all.formUnion(all.filter(light.contains).map { $0 + "_light" })
        return all
    }
}
