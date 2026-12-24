import Foundation

// The breadcrumbs: where the caret is, as the folders down to its file
// and then the things in the file the caret is inside, outermost first.

public enum Breadcrumbs {
    /// One step of the way to the caret.
    public struct Crumb: Equatable, Sendable {
        public enum Kind: Equatable, Sendable {
            case folder
            case file
            case symbol
        }

        /// What it is called.
        public var title: String
        public var kind: Kind
        /// A folder's or file's place from the window's folder. Nil for
        /// a thing in the file, and for a file not under the folder.
        public var path: String?
        /// Where a thing's name is: where choosing its crumb goes. Nil
        /// for a folder or a file.
        public var position: TextPosition?

        public init(title: String, kind: Kind, path: String? = nil, position: TextPosition? = nil) {
            self.title = title
            self.kind = kind
            self.path = path
            self.position = position
        }

        /// The folder `path` is in, from the window's folder: where what
        /// is beside it is listed from. The empty path is the folder
        /// itself.
        public static func folder(of path: String) -> String {
            guard let slash = path.lastIndex(of: "/") else { return "" }
            return String(path[..<slash])
        }
    }

    /// The things in `symbols` that the caret at `caret` is inside,
    /// outermost first.
    ///
    /// A thing holds the caret from its first word to just after its
    /// last, so the end of its last line is still in it. Where one
    /// thing ends and the next begins, the caret is in the next: of the
    /// things that hold it, the last in the text wins, with what that
    /// one is inside.
    public static func around(_ caret: TextPosition, in symbols: [OutlineSymbol]) -> [OutlineSymbol] {
        func holds(_ symbol: OutlineSymbol) -> Bool {
            !isBefore(caret, symbol.start) && !isBefore(symbol.end, caret)
        }
        // The last thing seen at each depth up to the one being looked
        // at: what it is inside, and it.
        var path: [OutlineSymbol] = []
        var found: [OutlineSymbol] = []
        for symbol in symbols {
            path = Array(path.prefix(symbol.depth))
            path.append(symbol)
            if holds(symbol) {
                found = path.filter(holds)
            }
        }
        return found
    }

    /// Says that `file` is outside the window's folder, called `folder`,
    /// and which it is in, the part of that at `home` written `~`.
    public static func outside(file: String, of folder: String, home: String) -> String {
        var place = (file as NSString).deletingLastPathComponent
        if place == home || place.hasPrefix(home + "/") { place = "~" + place.dropFirst(home.count) }
        return "Outside \(folder), in \(place)"
    }

    /// The crumbs for the caret at `caret` in the file at `file`: the
    /// folders down to it from the window's folder and the file, then
    /// the things in `symbols` the caret is inside. `relative` is the
    /// file's place from the window's folder; a file not under it
    /// (nil) is its name alone.
    public static func crumbs(file: String, relative: String?, symbols: [OutlineSymbol], caret: TextPosition) -> [Crumb] {
        var crumbs: [Crumb] = []
        if let relative {
            let names = relative.split(separator: "/").map(String.init)
            for (index, name) in names.enumerated() {
                let path = names[...index].joined(separator: "/")
                crumbs.append(Crumb(title: name, kind: index == names.count - 1 ? .file : .folder, path: path))
            }
        } else {
            crumbs.append(Crumb(title: (file as NSString).lastPathComponent, kind: .file))
        }
        for symbol in around(caret, in: symbols) {
            crumbs.append(Crumb(title: symbol.name, kind: .symbol, position: symbol.position))
        }
        return crumbs
    }

    /// Whether `a` comes before `b` in the text.
    private static func isBefore(_ a: TextPosition, _ b: TextPosition) -> Bool {
        a.line < b.line || (a.line == b.line && a.column < b.column)
    }
}
