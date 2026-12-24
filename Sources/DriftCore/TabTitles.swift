/// What each tab of a window is called.
public enum TabTitles {
    /// A title for each of `documents`, in their order: the document's
    /// name, and where several files have one name, the name and as
    /// many of the folders each is in as tells them apart
    /// (`index.ts - src`, `index.ts - lib`). Documents with no file keep
    /// their name, however many share it. A file that `isOutside` the
    /// window's folders says the folder it is in, whether or not
    /// another has its name.
    public static func unique(_ documents: [(name: String, path: String?)], isOutside: (String) -> Bool = { _ in false }) -> [String] {
        var titles = documents.map(\.name)
        // For each name, the files that have it: which document each
        // is, and the folders it is in, outermost first.
        var named: [String: [(index: Int, folders: [String])]] = [:]
        for (index, document) in documents.enumerated() {
            guard let path = document.path else { continue }
            let folders = path.split(separator: "/").dropLast().map(String.init)
            named[document.name, default: []].append((index, folders))
        }
        for (index, document) in documents.enumerated() {
            guard let path = document.path, isOutside(path) else { continue }
            titles[index] = "\(document.name) - \(path.split(separator: "/").dropLast().last.map(String.init) ?? "/")"
        }
        for (name, files) in named {
            let different = Set(files.map(\.folders)).count
            guard different > 1 else { continue }
            // The fewest folders, counted from the file outward, that
            // tell every one of them from the others.
            let deepest = files.map(\.folders.count).max() ?? 0
            let needed = (1...max(deepest, 1)).first { count in
                Set(files.map { Array($0.folders.suffix(count)) }).count == different
            } ?? deepest
            for file in files {
                let shown = file.folders.suffix(needed).joined(separator: "/")
                titles[file.index] = "\(name) - \(shown.isEmpty ? "/" : shown)"
            }
        }
        return titles
    }
}
