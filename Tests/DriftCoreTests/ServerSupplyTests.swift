import CryptoKit
import Foundation
import Testing
@testable import DriftCore

/// The language servers drift gets itself: each at the version it pins,
/// into a folder of its own, from where the engine finds it after
/// anything you installed. Nothing here touches the network: Node comes
/// from a feed in a temporary folder, and npm, go, ruby, and gem are
/// scripts that do what each would.
@Suite("Server supply")
struct ServerSupplyTests {
    typealias Provide = LanguageServers.Provide

    /// A feed with a Node in it whose `node`, run on npm's script with
    /// `ci`, puts a `demo-server` where npm puts programs, and run on
    /// anything else says what it was run on.
    private func feed(in scratch: ScratchFolder) throws -> (feed: URL, sum: String) {
        let name = "node-v9.9.9-darwin-\(ServerSupply.machine)"
        try scratch.write(
            """
            #!/bin/sh
            if [ "$2" = ci ]; then
              echo "$@" > npm-args
              mkdir -p node_modules/.bin
              printf '#!/bin/sh\\n' > node_modules/.bin/demo-server
              exit 0
            fi
            echo "node ran $1 $2"
            """,
            to: "make/\(name)/bin/node"
        )
        try scratch.write("", to: "make/\(name)/lib/node_modules/npm/bin/npm-cli.js")
        try FileManager.default.setAttributes(
            [.posixPermissions: 0o755], ofItemAtPath: scratch.url.appendingPathComponent("make/\(name)/bin/node").path
        )
        try FileManager.default.createDirectory(
            at: scratch.url.appendingPathComponent("feed/v9.9.9"), withIntermediateDirectories: true
        )
        let tarball = scratch.url.appendingPathComponent("feed/v9.9.9/\(name).tar.gz")
        let tar = Process()
        tar.executableURL = URL(fileURLWithPath: "/usr/bin/tar")
        tar.arguments = ["-czf", tarball.path, "-C", scratch.url.appendingPathComponent("make").path, name]
        try tar.run()
        tar.waitUntilExit()
        let sum = SHA256.hash(data: try Data(contentsOf: tarball)).map { String(format: "%02x", $0) }.joined()
        return (scratch.url.appendingPathComponent("feed"), sum)
    }

    /// drift's own npm folder: what it pins.
    private func npmFolder(in scratch: ScratchFolder, lock: String = "{\"lockfileVersion\": 3}") throws -> URL {
        try scratch.write("{\"dependencies\": {\"demo\": \"1.0.0\"}}", to: "npm/package.json")
        try scratch.write(lock, to: "npm/package-lock.json")
        return scratch.url.appendingPathComponent("npm")
    }

    private func supply(_ scratch: ScratchFolder, feed: URL, sum: String) throws -> ServerSupply {
        ServerSupply(
            folder: scratch.url.appendingPathComponent("servers"),
            npm: try npmFolder(in: scratch),
            node: .init(version: "v9.9.9", sums: [ServerSupply.machine: sum], feed: feed)
        )
    }

    /// A program called `name` in the scratch folder's `tools`.
    private func tool(_ scratch: ScratchFolder, _ name: String, _ script: String) throws {
        try scratch.write("#!/bin/sh\n" + script, to: "tools/\(name)")
        try FileManager.default.setAttributes(
            [.posixPermissions: 0o755], ofItemAtPath: scratch.url.appendingPathComponent("tools/\(name)").path
        )
    }

    private func run(_ program: URL) throws -> String {
        let process = Process()
        process.executableURL = program
        let pipe = Pipe()
        process.standardOutput = pipe
        try process.run()
        let output = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return String(decoding: output, as: UTF8.self)
    }

    @Test("An npm server is got with drift's own Node and lockfile, and is a program in drift's folder that runs with that Node")
    func npm() throws {
        let scratch = try ScratchFolder([:])
        let (feed, sum) = try feed(in: scratch)
        let supply = try supply(scratch, feed: feed, sum: sum)
        #expect(!supply.has(program: "demo-server"))

        let program = try supply.getNow(Provide(by: "npm", package: "demo"), program: "demo-server", path: [])
        #expect(program == supply.bin.appendingPathComponent("demo-server"))
        #expect(supply.has(program: "demo-server"))
        let npm = supply.folder.appendingPathComponent("npm")
        // Installed as the lockfile says, and nothing it holds is run.
        let args = try String(contentsOf: npm.appendingPathComponent("npm-args"), encoding: .utf8)
        #expect(args.contains("ci"))
        #expect(args.contains("--ignore-scripts"))
        #expect(FileManager.default.fileExists(atPath: npm.appendingPathComponent("package-lock.json").path))
        // It runs with drift's Node, whatever Node is on the search path.
        let said = try run(program)
        #expect(said == "node ran \(npm.path)/node_modules/.bin/demo-server \n")
    }

    @Test("A Node whose checksum is not the pinned one is not kept, and nothing is got with it")
    func wrongSum() throws {
        let scratch = try ScratchFolder([:])
        let (feed, _) = try feed(in: scratch)
        let supply = try supply(scratch, feed: feed, sum: String(repeating: "0", count: 64))
        #expect(throws: ServerSupply.Failure.self) {
            try supply.getNow(Provide(by: "npm", package: "demo"), program: "demo-server", path: [])
        }
        #expect(!FileManager.default.fileExists(atPath: supply.folder.appendingPathComponent("node").path))
        #expect(!supply.has(program: "demo-server"))
    }

    @Test("Once got, Node and the npm servers are not got again; a new lockfile has them installed again")
    func once() throws {
        let scratch = try ScratchFolder([:])
        let (feed, sum) = try feed(in: scratch)
        let supply = try supply(scratch, feed: feed, sum: sum)
        _ = try supply.getNow(Provide(by: "npm", package: "demo"), program: "demo-server", path: [])
        let args = supply.folder.appendingPathComponent("npm/npm-args")
        try FileManager.default.removeItem(at: args)
        // The feed is gone: anything that went to it would fail.
        try FileManager.default.removeItem(at: feed)
        _ = try supply.getNow(Provide(by: "npm", package: "demo"), program: "demo-server", path: [])
        #expect(!FileManager.default.fileExists(atPath: args.path), "npm was not run again")

        let newer = ServerSupply(
            folder: supply.folder,
            npm: try npmFolder(in: scratch, lock: "{\"lockfileVersion\": 3, \"newer\": true}"),
            node: supply.node
        )
        _ = try newer.getNow(Provide(by: "npm", package: "demo"), program: "demo-server", path: [])
        #expect(FileManager.default.fileExists(atPath: args.path), "a new lockfile is installed")
    }

    @Test("A Go server is installed with the Go on the search path, at its pinned version, into drift's folder")
    func go() throws {
        let scratch = try ScratchFolder([:])
        try tool(scratch, "go", """
        echo "$@" > "$GOBIN/../go-args"
        printf '#!/bin/sh\\n' > "$GOBIN/gopls"
        chmod +x "$GOBIN/gopls"
        """)
        let supply = ServerSupply(folder: scratch.url.appendingPathComponent("servers"), npm: scratch.url)
        let program = try supply.getNow(
            Provide(by: "go", package: "golang.org/x/tools/gopls", version: "v0.24.0"), program: "gopls",
            path: [scratch.url.appendingPathComponent("tools").path]
        )
        #expect(program == supply.bin.appendingPathComponent("gopls"))
        let args = try String(contentsOf: supply.folder.appendingPathComponent("go-args"), encoding: .utf8)
        #expect(args == "install golang.org/x/tools/gopls@v0.24.0\n")
    }

    @Test("A Go server cannot be got with no Go, and the failure says Go is needed")
    func noGo() throws {
        let scratch = try ScratchFolder([:])
        let supply = ServerSupply(folder: scratch.url.appendingPathComponent("servers"), npm: scratch.url)
        #expect(throws: ServerSupply.Failure.needs("Go")) {
            try supply.getNow(
                Provide(by: "go", package: "golang.org/x/tools/gopls", version: "v0.24.0"), program: "gopls",
                path: [scratch.url.appendingPathComponent("tools").path]
            )
        }
    }

    @Test("A Ruby server is installed with the Ruby on the search path into drift's folder, and runs with that Ruby")
    func gem() throws {
        let scratch = try ScratchFolder([:])
        try tool(scratch, "ruby", """
        if [ "$1" = -e ]; then printf 3.4.1; exit 0; fi
        echo "ruby ran $1 with $GEM_PATH"
        """)
        try tool(scratch, "gem", """
        echo "$@" > "$GEM_ARGS"
        while [ $# -gt 0 ]; do
          if [ "$1" = --bindir ]; then mkdir -p "$2"; printf '' > "$2/ruby-lsp"; fi
          shift
        done
        """)
        let supply = ServerSupply(folder: scratch.url.appendingPathComponent("servers"), npm: scratch.url)
        setenv("GEM_ARGS", scratch.url.appendingPathComponent("gem-args").path, 1)
        defer { unsetenv("GEM_ARGS") }
        let tools = scratch.url.appendingPathComponent("tools")
        let program = try supply.getNow(
            Provide(by: "gem", package: "ruby-lsp", version: "0.26.11"), program: "ruby-lsp", path: [tools.path]
        )
        let gems = supply.folder.appendingPathComponent("gems")
        let args = try String(contentsOf: scratch.url.appendingPathComponent("gem-args"), encoding: .utf8)
        #expect(args == "install ruby-lsp --version 0.26.11 --install-dir \(gems.path) --bindir \(gems.path)/bin --no-document\n")
        #expect(try run(program) == "ruby ran \(gems.path)/bin/ruby-lsp with \(gems.path)\n")
    }

    @Test("A Ruby server needs Ruby 3 or later: the Ruby macOS once came with is too old")
    func oldRuby() throws {
        let scratch = try ScratchFolder([:])
        try tool(scratch, "ruby", "printf 2.6.10\n")
        try tool(scratch, "gem", "exit 1\n")
        let supply = ServerSupply(folder: scratch.url.appendingPathComponent("servers"), npm: scratch.url)
        #expect(throws: ServerSupply.Failure.needs("Ruby 3 or later")) {
            try supply.getNow(
                Provide(by: "gem", package: "ruby-lsp", version: "0.26.11"), program: "ruby-lsp",
                path: [scratch.url.appendingPathComponent("tools").path]
            )
        }
    }

    @Test("What a failure tells a person names the server and how to get it instead")
    func notice() {
        let missing = LanguageServers.Missing(
            name: "gopls", language: "go", program: "gopls", install: "go install golang.org/x/tools/gopls@latest",
            provide: Provide(by: "go", package: "golang.org/x/tools/gopls", version: "v0.24.0")
        )
        #expect(
            ServerSupply.notice(for: missing, failure: .needs("Go"))
                == "drift could not get gopls: it needs Go, which is not installed. To get gopls yourself: go install golang.org/x/tools/gopls@latest"
        )
        #expect(
            ServerSupply.notice(for: missing, failure: .failed("go install exited 1"))
                == "drift could not get gopls: go install exited 1. To get gopls yourself: go install golang.org/x/tools/gopls@latest"
        )
    }
}

/// How each server a pack names stands, as the Settings window says it.
@Suite("Server standing")
struct ServerStandingTests {
    private let python = LanguageServers.Known(
        language: "python", title: "Python", name: "pyright", command: ["pyright-langserver", "--stdio"],
        install: "npm install -g pyright", provide: .init(by: "npm", package: "pyright")
    )

    @Test("A server is found, got by drift, to be got by drift, or to be got by you")
    func standing() {
        var found = python
        found.found = "/opt/homebrew/bin/pyright-langserver"
        #expect(found.standing(bin: "/drift/servers/bin", gets: true) == "Installed: /opt/homebrew/bin/pyright-langserver")
        found.found = "/drift/servers/bin/pyright-langserver"
        #expect(found.standing(bin: "/drift/servers/bin", gets: true) == "Got by drift")
        #expect(python.standing(bin: "/drift/servers/bin", gets: true) == "drift gets it when the first Python file is opened")
        #expect(
            python.standing(bin: "/drift/servers/bin", gets: false)
                == "Not installed. To get it: npm install -g pyright"
        )
        var yours = python
        yours.yours = true
        #expect(
            yours.standing(bin: "/drift/servers/bin", gets: true) == "Not installed. To get it: npm install -g pyright",
            "drift gets the program its pack names, not one your settings name"
        )
    }

    @Test("A command is written as its words with spaces between, and read back the same way")
    func command() {
        #expect(LanguageServers.Known.written(["pyright-langserver", "--stdio"]) == "pyright-langserver --stdio")
        #expect(LanguageServers.Known.words("  pyright-langserver   --stdio ") == ["pyright-langserver", "--stdio"])
        #expect(LanguageServers.Known.words("   ").isEmpty)
    }
}
