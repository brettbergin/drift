import Foundation

// Reading the user's Ghostty configuration (docs/PLAN.md, section 7.2).
//
// Behavior here follows Ghostty 1.4.0: its bundled reference
// (`ghostty +show-config --default --docs`, the same text as ghostty(5))
// and, where the reference is silent, what `ghostty +show-config` and
// `ghostty +validate-config` did with probe files. "Measured" in a comment
// means the second kind of evidence.

/// Something in the Ghostty configuration that drift skipped.
///
/// Nothing here is fatal. Like Ghostty, drift ignores what it cannot use
/// and carries on, and hands the caller these to show.
public struct GhosttyDiagnostic: Equatable, Sendable, CustomStringConvertible {
    public enum Problem: Equatable, Sendable {
        /// A config or theme file, named by path, could not be read.
        case unreadableFile(String)
        /// An include of a file, named by path, that was already loaded.
        case includeCycle(String)
        /// A line, quoted, that is not a comment, a blank, or a setting.
        case malformedLine(String)
        /// A key that needs a value stood alone on its line.
        case missingValue(key: String)
        /// A value the key does not take. The earlier value stays.
        case invalidValue(key: String, value: String)
        /// A theme, by the name or path written, that is in neither
        /// themes directory or not at that path.
        case themeNotFound(String)
    }

    public var problem: Problem
    /// The file the problem is in: for a file that could not be read or a
    /// repeated include, the file that names it. Nil for an entry file.
    public var path: String?
    /// The line in `path`, counting from 1.
    public var line: Int?

    public init(_ problem: Problem, path: String? = nil, line: Int? = nil) {
        self.problem = problem
        self.path = path
        self.line = line
    }

    /// `path:line: message`, the shape of Ghostty's own config errors.
    public var description: String {
        let message = switch problem {
        case let .unreadableFile(file): "cannot read \(file)"
        case let .includeCycle(file): "\(file) is already loaded; skipped"
        case let .malformedLine(text): "not a setting: \"\(text)\""
        case let .missingValue(key): "\(key): value required"
        case let .invalidValue(key, value): "\(key): invalid value \"\(value)\""
        case let .themeNotFound(name): "theme \"\(name)\" not found"
        }
        guard let path else { return message }
        guard let line else { return "\(path): \(message)" }
        return "\(path):\(line): \(message)"
    }
}

/// Where a Ghostty configuration lives: the files to start from and the
/// directories themes are looked up in.
///
/// Every path drift reads comes from one of these, so a test can point all
/// of them at a temporary directory. `locate` fills them in the way
/// Ghostty would for a given environment and home directory.
public struct GhosttyConfigLocation: Equatable, Sendable {
    /// Names a config file to read instead of the ones Ghostty would.
    public static let overrideVariable = "DRIFT_GHOSTTY_CONFIG"

    /// Where the themes Ghostty ships are when Ghostty.app is installed in
    /// the usual place.
    public static let defaultBundledThemesDirectory = URL(
        fileURLWithPath: "/Applications/Ghostty.app/Contents/Resources/ghostty/themes",
        isDirectory: true
    )

    /// The files to load, in order; a later one overrides an earlier one.
    /// Empty when there is no configuration.
    public var entryFiles: [URL]
    /// `<config directory>/themes`, searched first for a theme name.
    public var userThemesDirectory: URL?
    /// The themes Ghostty ships, searched second.
    public var bundledThemesDirectory: URL?
    /// What a leading `~/` in an include or theme path stands for.
    public var homeDirectory: URL?

    public init(
        entryFiles: [URL],
        userThemesDirectory: URL? = nil,
        bundledThemesDirectory: URL? = nil,
        homeDirectory: URL? = nil
    ) {
        self.entryFiles = entryFiles
        self.userThemesDirectory = userThemesDirectory
        self.bundledThemesDirectory = bundledThemesDirectory
        self.homeDirectory = homeDirectory
    }

    /// The location Ghostty would use, given the process environment and
    /// the user's home directory.
    ///
    /// The config directory is `$XDG_CONFIG_HOME/ghostty`, or
    /// `~/.config/ghostty` when that variable is unset, empty, or not an
    /// absolute path (the XDG base directory rules; measured for unset and
    /// empty). The entry files are `config` and `config.ghostty` there,
    /// whichever exist: Ghostty 1.4.0 loads both, the legacy name first
    /// (measured), so `config.ghostty` wins where they disagree.
    ///
    /// `DRIFT_GHOSTTY_CONFIG`, when set and not empty, names the one entry
    /// file instead, whether or not it exists: a missing file is then
    /// reported rather than quietly replaced by the default. `~/` at its
    /// start is the home directory. Theme names are still looked up in the
    /// config directory above: that is where Ghostty keeps user themes,
    /// whichever file names one.
    ///
    /// Not covered: ghostty(5) says that on macOS the file may also be at
    /// `~/Library/Application Support/com.mitchellh.ghostty/config.ghostty`.
    /// drift does not look there.
    public static func locate(
        environment: [String: String],
        homeDirectory: URL,
        bundledThemesDirectory: URL = defaultBundledThemesDirectory
    ) -> GhosttyConfigLocation {
        let configDirectory: URL = if let xdg = environment["XDG_CONFIG_HOME"], xdg.hasPrefix("/") {
            URL(fileURLWithPath: xdg, isDirectory: true).appendingPathComponent("ghostty", isDirectory: true)
        } else {
            homeDirectory.appendingPathComponent(".config/ghostty", isDirectory: true)
        }

        let entryFiles: [URL] = if let override = environment[overrideVariable], !override.isEmpty {
            [GhosttyPath.resolve(override, relativeTo: nil, home: homeDirectory) ?? URL(fileURLWithPath: override)]
        } else {
            ["config", "config.ghostty"]
                .map { configDirectory.appendingPathComponent($0, isDirectory: false) }
                .filter(GhosttyPath.isFile)
        }

        return GhosttyConfigLocation(
            entryFiles: entryFiles,
            userThemesDirectory: configDirectory.appendingPathComponent("themes", isDirectory: true),
            bundledThemesDirectory: bundledThemesDirectory,
            homeDirectory: homeDirectory
        )
    }
}

/// The settings of a Ghostty configuration in the order they take effect,
/// with `config-file` includes followed.
///
/// Include semantics are those of ghostgrid's `ConfigFlattener`, which
/// reproduce Ghostty's:
///
/// - A file's own settings come first, then its includes in the order
///   listed, so an include overrides the file that names it.
/// - A relative path is relative to the file that names it. An absolute
///   path and a `~/` path are taken as they are.
/// - A leading `?` makes an include optional: if it cannot be read it is
///   skipped without comment. A required one that cannot be read is
///   reported, and loading carries on (Ghostty does the same;
///   `ConfigFlattener` throws, having no other way to report it).
/// - Double quotes around the path are removed before the `?` is looked
///   at, so `"?my file"` is optional.
/// - A file loads once. Naming it again, as a cycle or just twice, is
///   skipped and reported. Symlinks to one file count as that file.
///
/// One thing here is Ghostty's and not `ConfigFlattener`'s. Includes are a
/// queue, not a recursion: with `config-file = a` then `config-file = b`,
/// whatever `a` includes loads after `b` (measured: families Main, A, B,
/// A2). `ConfigFlattener` would put it before `b`. The two agree unless an
/// include has includes of its own and a later sibling.
///
/// Two things are `ConfigFlattener`'s and not Ghostty's, both in configs
/// that are already wrong or odd. Ghostty does not count the entry file as
/// loaded, so a cycle back to it loads it a second time before the cycle
/// is noticed (measured); here the entry file loads once, like any other.
/// And an empty `config-file =` is ignored here, where Ghostty forgets the
/// includes named before it (measured).
public struct GhosttyConfig: Equatable, Sendable {
    /// One `key = value` line.
    public struct Setting: Equatable, Sendable {
        public var key: String
        /// The value with surrounding whitespace and one pair of
        /// surrounding double quotes removed. Empty for `key =`, which in
        /// Ghostty resets the key to its default. Nil for a key alone on
        /// its line, which Ghostty reads as `true` for a boolean and as an
        /// error for anything else.
        public var value: String?
        /// The file the line is in.
        public var path: String
        /// The line in `path`, counting from 1.
        public var line: Int

        public init(key: String, value: String?, path: String, line: Int) {
            self.key = key
            self.value = value
            self.path = path
            self.line = line
        }
    }

    /// Every setting but `config-file`, in the order they take effect: for
    /// a key that holds one value the last wins, and a key that repeats
    /// (`font-family`, `palette`) builds up in this order.
    public var settings: [Setting]
    public var diagnostics: [GhosttyDiagnostic]
    /// The files read, in the order they were loaded.
    public var files: [String]

    public init(settings: [Setting] = [], diagnostics: [GhosttyDiagnostic] = [], files: [String] = []) {
        self.settings = settings
        self.diagnostics = diagnostics
        self.files = files
    }

    /// Loads `entryFiles` in order, then their includes. Never throws:
    /// what cannot be read or understood is in `diagnostics`.
    public static func load(entryFiles: [URL], homeDirectory: URL? = nil) -> GhosttyConfig {
        var loader = Loader(home: homeDirectory)
        for entry in entryFiles {
            loader.read(entry, optional: false, namedAt: nil)
        }
        // Includes may name more includes; those join the back of the queue.
        var next = 0
        while next < loader.pending.count {
            let include = loader.pending[next]
            loader.read(include.file, optional: include.optional, namedAt: include.origin)
            next += 1
        }
        return loader.config
    }

    /// The lines of one file. `config-file` lines come back as ordinary
    /// settings; following them is `load`'s job.
    ///
    /// The syntax, as Ghostty reads it (measured where ghostty(5) does not
    /// say): a line is trimmed of spaces, tabs, and a carriage return;
    /// blank lines and lines starting with `#` are skipped, and a `#`
    /// later in a line is part of the value; the key ends at the first
    /// `=`, so a value may contain more of them; a value that starts and
    /// ends with a double quote loses that one pair, and single quotes
    /// mean nothing. A UTF-8 byte order mark at the start is skipped.
    static func parse(_ data: Data, path: String) -> GhosttyConfig {
        var config = GhosttyConfig(files: [path])
        let bom: [UInt8] = [0xEF, 0xBB, 0xBF]
        let body = data.starts(with: bom) ? data.dropFirst(bom.count) : data

        let lines = body.split(separator: UInt8(ascii: "\n"), omittingEmptySubsequences: false)
        for (index, bytes) in lines.enumerated() {
            // Bytes that are not UTF-8 become U+FFFD instead of costing
            // the whole file.
            let text = String(decoding: bytes, as: UTF8.self).trimmingCharacters(in: lineBlanks)
            if text.isEmpty || text.hasPrefix("#") { continue }

            let key: String
            let value: String?
            if let equals = text.firstIndex(of: "=") {
                key = text[..<equals].trimmingCharacters(in: lineBlanks)
                value = unquoted(text[text.index(after: equals)...].trimmingCharacters(in: lineBlanks))
            } else {
                key = text
                value = nil
            }

            guard isKey(key) else {
                config.diagnostics.append(GhosttyDiagnostic(.malformedLine(text), path: path, line: index + 1))
                continue
            }
            config.settings.append(Setting(key: key, value: value, path: path, line: index + 1))
        }
        return config
    }

    private static let lineBlanks = CharacterSet(charactersIn: " \t\r")

    /// A key is one word of ASCII letters, digits, hyphens, and
    /// underscores (Ghostty's own are lowercase words joined by hyphens).
    /// Anything else, with a space or a colon in it, cannot be a setting.
    /// An unknown key of the right shape may be one drift does not read.
    private static func isKey(_ key: String) -> Bool {
        !key.isEmpty && key.utf8.allSatisfy { byte in
            switch byte {
            case UInt8(ascii: "a") ... UInt8(ascii: "z"), UInt8(ascii: "A") ... UInt8(ascii: "Z"),
                 UInt8(ascii: "0") ... UInt8(ascii: "9"), UInt8(ascii: "-"), UInt8(ascii: "_"):
                true
            default:
                false
            }
        }
    }

    static func unquoted(_ value: String) -> String {
        guard value.count >= 2, value.hasPrefix("\""), value.hasSuffix("\"") else { return value }
        return String(value.dropFirst().dropLast())
    }

    private struct Loader {
        struct Include {
            let file: URL
            let optional: Bool
            let origin: (path: String, line: Int)
        }

        let home: URL?
        var config = GhosttyConfig()
        var pending: [Include] = []
        /// Files read so far, by their path with symlinks resolved.
        private var loaded: Set<String> = []

        init(home: URL?) {
            self.home = home
        }

        mutating func read(_ file: URL, optional: Bool, namedAt origin: (path: String, line: Int)?) {
            let identity = file.resolvingSymlinksInPath().path
            guard !loaded.contains(identity) else {
                report(.includeCycle(file.path), at: origin)
                return
            }
            guard let data = GhosttyPath.contents(of: file) else {
                if !optional { report(.unreadableFile(file.path), at: origin) }
                return
            }
            loaded.insert(identity)

            let parsed = GhosttyConfig.parse(data, path: file.path)
            config.files += parsed.files
            config.diagnostics += parsed.diagnostics

            let directory = file.deletingLastPathComponent()
            for setting in parsed.settings {
                guard setting.key == "config-file" else {
                    config.settings.append(setting)
                    continue
                }
                let origin = (path: setting.path, line: setting.line)
                guard var target = setting.value else {
                    report(.missingValue(key: setting.key), at: origin)
                    continue
                }
                let isOptional = target.hasPrefix("?")
                if isOptional { target.removeFirst() }
                guard !target.isEmpty else { continue }
                guard let include = GhosttyPath.resolve(target, relativeTo: directory, home: home) else {
                    if !isOptional { report(.unreadableFile(target), at: origin) }
                    continue
                }
                pending.append(Include(file: include, optional: isOptional, origin: origin))
            }
        }

        private mutating func report(_ problem: GhosttyDiagnostic.Problem, at origin: (path: String, line: Int)?) {
            config.diagnostics.append(GhosttyDiagnostic(problem, path: origin?.path, line: origin?.line))
        }
    }
}

/// Paths as a Ghostty configuration writes them.
enum GhosttyPath {
    /// `path` as a file URL: an absolute path as it is, `~/...` under
    /// `home`, and anything else under `base`. Nil when the directory it
    /// needs was not given, so nothing is ever read from a place the
    /// caller did not pass in.
    static func resolve(_ path: String, relativeTo base: URL?, home: URL?) -> URL? {
        if path == "~" { return home }
        if path.hasPrefix("~/") {
            return home?.appendingPathComponent(String(path.dropFirst(2))).standardizedFileURL
        }
        if path.hasPrefix("/") { return URL(fileURLWithPath: path).standardizedFileURL }
        return base?.appendingPathComponent(path).standardizedFileURL
    }

    /// True for a regular file or a symlink to one. False for a directory,
    /// and for a device or a pipe, which reading could block on forever.
    static func isFile(_ url: URL) -> Bool {
        let values = try? url.resolvingSymlinksInPath().resourceValues(forKeys: [.isRegularFileKey])
        return values?.isRegularFile == true
    }

    /// The bytes of a regular file, nil if it is not one or cannot be read.
    static func contents(of url: URL) -> Data? {
        guard isFile(url) else { return nil }
        return try? Data(contentsOf: url)
    }
}
