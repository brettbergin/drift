import CryptoKit
import Foundation

/// The language servers drift gets itself.
///
/// A pack can say how drift gets the first server it names
/// (`provide`, docs/packs.md): by npm, from drift's own lockfile
/// (`servers/npm` in the app's resources), run with a Node that drift
/// gets from nodejs.org at the version and checksum it pins; by `go
/// install`, with the Go that is installed; or by `gem install`, with
/// the Ruby 3 that is installed. Each is got once, when a file of its
/// language is opened and its program is found nowhere, into
/// `~/Library/Application Support/drift/servers`. Its program is then
/// a script in that folder's `bin`, which the engine looks in after
/// the search path, so a server you installed yourself is used before
/// it.
///
/// Nothing got here is part of the app, so nothing in the app needs
/// signing for it: Node is signed by its own makers, and the rest are
/// scripts, or built on this Mac by its own Go.
public final class ServerSupply: @unchecked Sendable {
    /// The Node the npm servers run with.
    public struct Node: Equatable, Sendable {
        /// Its version, as nodejs.org names it: `v26.14.0`.
        public var version: String
        /// The SHA-256 of its tarball, by the machine it is for.
        public var sums: [String: String]
        /// Where its releases are.
        public var feed: URL

        public init(version: String, sums: [String: String], feed: URL) {
            self.version = version
            self.sums = sums
            self.feed = feed
        }
    }

    /// The Node drift pins: the newest long-term release, with
    /// nodejs.org's own SHASUMS256.txt for it.
    public static let pinnedNode = Node(
        version: "v26.14.0",
        sums: [
            "arm64": "1c65aaa7d4f1a86e3448f09c536ea45f6e23e2ef472390eee080e9a8deb9a1fe",
            "x64": "beb83702da2b17cef03a9b714ece776ccdc4cc424c21d6403e4f5d12d9a74ce8",
        ],
        feed: URL(string: "https://nodejs.org/dist")!
    )

    /// Why a server could not be got.
    public enum Failure: Error, Equatable, Sendable {
        /// It is got with a tool that is not installed, which drift does
        /// not get: Go, or Ruby 3.
        case needs(String)
        /// Something went wrong on the way, in these words.
        case failed(String)
    }

    /// What this Mac is, as nodejs.org names it.
    public static var machine: String {
        #if arch(arm64)
            "arm64"
        #else
            "x64"
        #endif
    }

    /// Where the servers go.
    public let folder: URL
    /// drift's own npm lockfile: a folder with a package.json and a
    /// package-lock.json.
    public let npm: URL
    public let node: Node
    /// Where each server's program is.
    public var bin: URL { folder.appendingPathComponent("bin") }

    private let queue = DispatchQueue(label: "drift.servers")
    /// Held while anything is being got: one thing at a time.
    private let getting = NSLock()
    /// What is being got, and who waits for it, by package.
    private var waiting: [Provide: [@Sendable (Result<URL, Failure>) -> Void]] = [:]

    public typealias Provide = LanguageServers.Provide

    public init(folder: URL, npm: URL, node: Node = ServerSupply.pinnedNode) {
        self.folder = folder
        self.npm = npm
        self.node = node
    }

    /// The servers of this Mac's user, with the lockfile in the app's
    /// resources.
    public static func standard(resources: URL) -> ServerSupply {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support")
        return ServerSupply(
            folder: support.appendingPathComponent("drift/servers"),
            npm: resources.appendingPathComponent("servers/npm")
        )
    }

    /// Whether `program` has been got.
    public func has(program: String) -> Bool {
        FileManager.default.isExecutableFile(atPath: bin.appendingPathComponent(program).path)
    }

    /// Gets `provide`'s server, whose program is `program`, away from
    /// the caller's thread, with the tools on `path`; and calls `done`
    /// on the main thread with where its program is. Asked again while
    /// it is being got, it is not got twice.
    public func get(
        _ provide: Provide, program: String, path: [String],
        done: @escaping @MainActor @Sendable (Result<URL, Failure>) -> Void
    ) {
        let hop: @Sendable (Result<URL, Failure>) -> Void = { result in
            DispatchQueue.main.async { MainActor.assumeIsolated { done(result) } }
        }
        let first = queue.sync { () -> Bool in
            let first = waiting[provide] == nil
            waiting[provide, default: []].append(hop)
            return first
        }
        guard first else { return }
        DispatchQueue.global(qos: .utility).async { [self] in
            let result: Result<URL, Failure>
            do {
                getting.lock()
                defer { getting.unlock() }
                result = try .success(getNow(provide, program: program, path: path))
            } catch {
                result = .failure(error as? Failure ?? .failed("\(error)"))
            }
            let waiters = queue.sync { waiting.removeValue(forKey: provide) ?? [] }
            for waiter in waiters { waiter(result) }
        }
    }

    /// Gets `provide`'s server now, waiting for it, and says where its
    /// program is. For a thread that may wait.
    @discardableResult
    public func getNow(_ provide: Provide, program: String, path: [String]) throws(Failure) -> URL {
        try make(bin)
        switch provide.by {
        case "npm": try getByNpm(program: program)
        case "go": try getByGo(provide, program: program, path: path)
        case "gem": try getByGem(provide, program: program, path: path)
        default: throw .failed("drift does not know how to get a server by \(provide.by)")
        }
        guard has(program: program) else {
            throw .failed("\(provide.package) was installed and has no program called \(program)")
        }
        return bin.appendingPathComponent(program)
    }

    /// What to tell a person when `missing` could not be got.
    public static func notice(for missing: LanguageServers.Missing, failure: Failure) -> String {
        let why = switch failure {
        case let .needs(tool): "it needs \(tool), which is not installed"
        case let .failed(words): words
        }
        let instead = missing.install.map { ". To get \(missing.name) yourself: \($0)" } ?? ""
        return "drift could not get \(missing.name): \(why)\(instead)"
    }

    // MARK: npm

    private func getByNpm(program: String) throws(Failure) {
        let node = try nodeProgram()
        let lockfile = npm.appendingPathComponent("package-lock.json")
        guard let lock = try? Data(contentsOf: lockfile) else {
            throw .failed("drift's own lockfile is not in the app")
        }
        let sum = Self.hex(SHA256.hash(data: lock))
        let installed = folder.appendingPathComponent("npm")
        let stamp = installed.appendingPathComponent(".drift-lock-sum")
        if (try? String(contentsOf: stamp, encoding: .utf8)) != sum {
            let part = folder.appendingPathComponent("npm.part")
            try? FileManager.default.removeItem(at: part)
            try make(part)
            for file in ["package.json", "package-lock.json"] {
                do {
                    try FileManager.default.copyItem(
                        at: npm.appendingPathComponent(file), to: part.appendingPathComponent(file)
                    )
                } catch {
                    throw .failed("could not copy drift's \(file): \(error.localizedDescription)")
                }
            }
            let npmScript = node.deletingLastPathComponent().deletingLastPathComponent()
                .appendingPathComponent("lib/node_modules/npm/bin/npm-cli.js")
            // As the lockfile says, and running nothing a package
            // holds: none of these servers needs a script to install.
            try run(
                node, [npmScript.path, "ci", "--ignore-scripts", "--no-audit", "--no-fund", "--omit=dev"],
                in: part, path: [node.deletingLastPathComponent().path], doing: "npm ci"
            )
            try? Data(sum.utf8).write(to: part.appendingPathComponent(".drift-lock-sum"))
            try replace(installed, with: part)
        }
        let script = installed.appendingPathComponent("node_modules/.bin/\(program)")
        guard FileManager.default.fileExists(atPath: script.path) else {
            throw .failed("drift's npm servers have no program called \(program)")
        }
        try writeProgram(program, "exec \(Self.quoted(node.path)) \(Self.quoted(script.path)) \"$@\"")
    }

    /// drift's Node, got first if need be.
    private func nodeProgram() throws(Failure) -> URL {
        let home = folder.appendingPathComponent("node")
        let program = home.appendingPathComponent("bin/node")
        let stamp = home.appendingPathComponent(".drift-version")
        if FileManager.default.isExecutableFile(atPath: program.path),
           (try? String(contentsOf: stamp, encoding: .utf8)) == node.version
        {
            return program
        }
        guard let sum = node.sums[Self.machine] else { throw .failed("drift has no Node for this Mac") }
        let name = "node-\(node.version)-darwin-\(Self.machine)"
        let tarball = folder.appendingPathComponent("\(name).tar.gz")
        defer { try? FileManager.default.removeItem(at: tarball) }
        let source = node.feed.appendingPathComponent(node.version).appendingPathComponent("\(name).tar.gz")
        try run(
            URL(fileURLWithPath: "/usr/bin/curl"),
            ["-fsSL", "--retry", "3", "--proto", "=https,file", "-o", tarball.path, source.absoluteString],
            in: folder, path: [], doing: "downloading Node"
        )
        guard let data = try? Data(contentsOf: tarball), Self.hex(SHA256.hash(data: data)) == sum else {
            throw .failed("the Node that was downloaded is not the one drift pins (its checksum differs)")
        }
        let part = folder.appendingPathComponent("node.part")
        try? FileManager.default.removeItem(at: part)
        try make(part)
        try run(
            URL(fileURLWithPath: "/usr/bin/tar"), ["-xzf", tarball.path, "-C", part.path, "--strip-components", "1"],
            in: folder, path: [], doing: "unpacking Node"
        )
        try? Data(node.version.utf8).write(to: part.appendingPathComponent(".drift-version"))
        try replace(home, with: part)
        return program
    }

    // MARK: go and gem

    private func getByGo(_ provide: Provide, program: String, path: [String]) throws(Failure) {
        guard let go = Self.find("go", in: path), let version = provide.version else { throw .needs("Go") }
        // Built where its program is looked for. A Go older than the
        // server wants gets the one it wants, as Go does by itself.
        try run(
            go, ["install", "\(provide.package)@\(version)"], in: folder, path: path,
            environment: ["GOBIN": bin.path], doing: "go install"
        )
    }

    private func getByGem(_ provide: Provide, program: String, path: [String]) throws(Failure) {
        let tooOld = Failure.needs("Ruby 3 or later")
        guard let ruby = Self.find("ruby", in: path), let gem = Self.find("gem", in: path),
              let version = provide.version
        else { throw tooOld }
        let said = try run(ruby, ["-e", "print RUBY_VERSION"], in: folder, path: path, doing: "asking Ruby its version")
        guard let major = Int(said.prefix { $0.isNumber }), major >= 3 else { throw tooOld }
        let gems = folder.appendingPathComponent("gems")
        try run(
            gem,
            [
                "install", provide.package, "--version", version, "--install-dir", gems.path,
                "--bindir", gems.appendingPathComponent("bin").path, "--no-document",
            ],
            in: folder, path: path, doing: "gem install"
        )
        // Run with the Ruby it was installed with, which finds it in
        // drift's folder and the rest where that Ruby keeps them. Its
        // own folder of programs is on the path too, and that Ruby's:
        // ruby-lsp starts itself again under Bundler, which looks for
        // it there, and runs it with the first Ruby on the path.
        let script = gems.appendingPathComponent("bin/\(program)")
        try writeProgram(
            program,
            "GEM_PATH=\(Self.quoted(gems.path))\"${GEM_PATH:+:$GEM_PATH}\" "
                + "PATH=\(Self.quoted(gems.appendingPathComponent("bin").path)):"
                + "\(Self.quoted(ruby.deletingLastPathComponent().path)):\"$PATH\" "
                + "exec \(Self.quoted(ruby.path)) \(Self.quoted(script.path)) \"$@\""
        )
    }

    // MARK: The pieces

    /// The first program called `name` in `path`.
    static func find(_ name: String, in path: [String]) -> URL? {
        path.map { URL(fileURLWithPath: $0).appendingPathComponent(name) }
            .first { FileManager.default.isExecutableFile(atPath: $0.path) }
    }

    /// `text` in single quotes, for a shell.
    static func quoted(_ text: String) -> String {
        "'" + text.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    private static func hex(_ digest: SHA256.Digest) -> String {
        digest.map { String(format: "%02x", $0) }.joined()
    }

    private func make(_ folder: URL) throws(Failure) {
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        } catch {
            throw .failed("could not make \(folder.lastPathComponent): \(error.localizedDescription)")
        }
    }

    /// Puts `part` where `place` is, and what was there out of the way.
    private func replace(_ place: URL, with part: URL) throws(Failure) {
        try? FileManager.default.removeItem(at: place)
        do {
            try FileManager.default.moveItem(at: part, to: place)
        } catch {
            throw .failed("could not put \(place.lastPathComponent) in place: \(error.localizedDescription)")
        }
    }

    /// A program called `name` in `bin` that runs `line`.
    private func writeProgram(_ name: String, _ line: String) throws(Failure) {
        let file = bin.appendingPathComponent(name)
        let text = "#!/bin/sh\n# Got by drift (ServerSupply), and got again by it when need be.\n\(line)\n"
        do {
            try Data(text.utf8).write(to: file, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: file.path)
        } catch {
            throw .failed("could not write \(name): \(error.localizedDescription)")
        }
    }

    /// Runs `program` in `folder`, with `path` ahead of the search path,
    /// and says what it printed; fails, in a line, if it fails.
    @discardableResult
    private func run(
        _ program: URL, _ arguments: [String], in folder: URL, path: [String],
        environment: [String: String] = [:], doing: String
    ) throws(Failure) -> String {
        let process = Process()
        process.executableURL = program
        process.arguments = arguments
        process.currentDirectoryURL = folder
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = (path + [env["PATH"] ?? "/usr/bin:/bin"]).joined(separator: ":")
        env.merge(environment) { $1 }
        process.environment = env
        let output = Pipe()
        process.standardOutput = output
        process.standardError = output
        process.standardInput = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            throw .failed("\(doing) could not be started: \(error.localizedDescription)")
        }
        let said = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            DriftLog.problem(
                "\(doing) failed with status \(process.terminationStatus)", detail: said, category: "lsp"
            )
            let last = said.split(separator: "\n").last.map(String.init) ?? ""
            throw .failed("\(doing) failed\(last.isEmpty ? "" : ": \(last)")")
        }
        return said
    }
}
