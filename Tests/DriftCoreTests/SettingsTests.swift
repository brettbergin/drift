import Foundation
import Testing
@testable import DriftCore

/// drift's own settings: what `~/.config/drift/config.toml` says, over
/// what drift does when the file says nothing.
@Suite("Settings")
struct SettingsTests {
    private func settings(_ file: String) -> Settings {
        Settings(file: TOMLDocument.parse(file))
    }

    @Test("With no file, lines are not wrapped")
    func noFile() {
        let settings = Settings(file: nil)
        #expect(!settings.softWrap)
        #expect(settings.diagnostics.isEmpty)
        #expect(settings == Settings())
    }

    @Test("An empty file changes nothing")
    func emptyFile() {
        #expect(settings("") == Settings())
        #expect(settings("# nothing yet\n\n[editor]\n") == Settings())
    }

    @Test("The file says whether a window wraps, under a table or as a dotted key")
    func softWrap() {
        #expect(settings("[editor]\nsoft_wrap = true\n").softWrap)
        #expect(settings("editor.soft_wrap = true").softWrap)
        #expect(!settings("[editor]\nsoft_wrap = false\n").softWrap)
        #expect(settings("[editor]\nsoft_wrap = true\n").diagnostics.isEmpty)
    }

    @Test("Whether language servers are started is read from the languages table, and they are unless it says not")
    func languageServers() {
        #expect(Settings().languageServers)
        #expect(!settings("[languages]\nservers = false\n").languageServers)
        #expect(settings("languages.servers = true").languageServers)
        #expect(settings("[languages]\nservers = false\n").diagnostics.isEmpty)
        let wrong = settings("[languages]\nservers = \"no\"\n")
        #expect(wrong.languageServers, "a value that is not one changes nothing")
        #expect(wrong.diagnostics.map(\.message) == ["languages.servers is true or false, without quotes"])
    }

    @Test("drift gets a server it ships with unless the languages table says not to")
    func getsServers() {
        #expect(Settings().getsServers)
        #expect(!settings("[languages]\nget_servers = false\n").getsServers)
        let wrong = settings("[languages]\nget_servers = 1\n")
        #expect(wrong.getsServers, "a value that is not one changes nothing")
        #expect(wrong.diagnostics.map(\.message) == ["languages.get_servers is true or false, without quotes"])
    }

    @Test("Whether drift listens on its socket is read from the control table, and it does unless it says not")
    func controlSocket() {
        #expect(Settings().controlSocket)
        #expect(!settings("[control]\nsocket = false\n").controlSocket)
        #expect(settings("control.socket = true").controlSocket)
        #expect(settings("[control]\nsocket = false\n").diagnostics.isEmpty)
        #expect(settings("[control]\nsocket = false\n") != Settings())
        let wrong = settings("[control]\nsocket = \"off\"\n")
        #expect(wrong.controlSocket, "a value that is not one changes nothing")
        #expect(wrong.diagnostics.map(\.message) == ["control.socket is true or false, without quotes"])
        let listed = Settings.all.first { $0.name == "control.socket" }
        #expect(listed?.standard == "true")
    }

    @Test("Whether a program must give a token before it is listened to is read from the control table, and it need not unless it says so")
    func controlRequireToken() {
        #expect(!Settings().controlRequiresToken)
        #expect(settings("[control]\nrequire_token = true\n").controlRequiresToken)
        #expect(settings("[control]\nrequire_token = true\n").diagnostics.isEmpty)
        #expect(settings("[control]\nrequire_token = true\n") != Settings())
        let wrong = settings("[control]\nrequire_token = \"yes\"\n")
        #expect(!wrong.controlRequiresToken, "a value that is not one changes nothing")
        #expect(wrong.diagnostics.map(\.message) == ["control.require_token is true or false, without quotes"])
        #expect(Settings.all.first { $0.name == "control.require_token" }?.standard == "false")
    }

    @Test("Whether drift uses git is read from the git table, and it does unless it says not")
    func usesGit() {
        #expect(Settings().usesGit)
        #expect(!settings("[git]\nenabled = false\n").usesGit)
        #expect(settings("git.enabled = true").usesGit)
        #expect(settings("[git]\nenabled = false\n").diagnostics.isEmpty)
        #expect(settings("[git]\nenabled = false\n") != Settings())
        let wrong = settings("[git]\nenabled = \"no\"\n")
        #expect(wrong.usesGit, "a value that is not one changes nothing")
        #expect(wrong.diagnostics.map(\.message) == ["git.enabled is true or false, without quotes"])
        let listed = Settings.all.first { $0.name == "git.enabled" }
        #expect(listed?.standard == "true")
    }

    @Test("A language server's table is not a mistake, and a change to it is a change")
    func servers() throws {
        let file = """
        [servers.pyright]
        command = ["pyright-langserver", "--stdio"]

        [servers.pyright.settings.python.analysis]
        typeCheckingMode = "strict"

        """
        #expect(settings(file).diagnostics.isEmpty)
        #expect(!settings(file).softWrap)
        // Saving the file with another setting for a server is noticed,
        // and saving it with only a comment more is not.
        #expect(settings(file) != Settings())
        #expect(settings(file) != settings(file.replacingOccurrences(of: "strict", with: "basic")))
        #expect(settings(file) == settings("# mine\n" + file))
        #expect(settings(file).servers["servers.pyright.settings.python.analysis.typeCheckingMode"] == .string("strict"))
        // A server has a command and settings, and nothing else.
        let wrong = settings("[servers.pyright]\ncomand = [\"x\"]\n")
        try #require(wrong.diagnostics.count == 1)
        #expect(wrong.diagnostics[0].line == 2)
        #expect(wrong.diagnostics[0].message == "a server has command and settings: there is no servers.pyright.comand")
        #expect(wrong.servers.isEmpty)
    }

    @Test("Settings that say the same are equal, however the file was written")
    func equality() {
        #expect(settings("[editor]\nsoft_wrap = true") == settings("# mine\neditor.soft_wrap = true"))
        #expect(settings("[editor]\nsoft_wrap = true") != settings("[editor]\nsoft_wrap = false"))
        #expect(settings("[editor]\nsoft_wrap = false") == Settings())
    }

    @Test("A value of the wrong kind is reported with its line and leaves the setting as it was")
    func wrongKind() throws {
        for value in [#""yes""#, "1", #"["true"]"#] {
            let settings = settings("[editor]\nsoft_wrap = \(value)\n")
            #expect(!settings.softWrap, "\(value)")
            try #require(settings.diagnostics.count == 1, "\(value)")
            #expect(settings.diagnostics[0].line == 2)
            #expect(settings.diagnostics[0].message.contains("editor.soft_wrap"))
            #expect(settings.diagnostics[0].message.contains("true or false"))
        }
    }

    @Test("A name drift does not know is reported with its line, and the rest still applies")
    func unknownName() throws {
        let settings = settings("""
        [editor]
        softwrap = true
        soft_wrap = true

        [window]
        tabs = false
        """)
        #expect(settings.softWrap)
        #expect(settings.diagnostics.map(\.line) == [2, 6])
        try #require(settings.diagnostics.count == 2)
        #expect(settings.diagnostics[0].message.contains("editor.softwrap"))
        #expect(settings.diagnostics[1].message.contains("window.tabs"))
    }

    @Test("What is not TOML is reported with its line, and the rest still applies")
    func notTOML() throws {
        let settings = settings("""
        this line is not toml
        [editor]
        soft_wrap = true
        """)
        #expect(settings.softWrap)
        #expect(settings.diagnostics.map(\.line) == [1])
    }

    @Test("A setting written twice keeps the first, and the second says so")
    func twice() throws {
        let settings = settings("""
        [editor]
        soft_wrap = true
        soft_wrap = false
        """)
        #expect(settings.softWrap)
        #expect(settings.diagnostics.map(\.line) == [3])
    }

    @Test("Mistakes are listed in the order of their lines")
    func order() {
        let settings = settings("""
        [editor]
        nope = 1
        soft_wrap = "on"
        this line is not toml
        also.nope = 2
        """)
        #expect(settings.diagnostics.map(\.line) == [2, 3, 4, 5])
    }

    @Test("Every setting has a name of its own under a table, a description, and a value for when the file is silent")
    func list() throws {
        let all = Settings.all
        #expect(!all.isEmpty)
        #expect(Set(all.map(\.name)).count == all.count)
        for setting in all {
            #expect(setting.name.wholeMatch(of: /[a-z]+(\.[a-z_]+)+/) != nil, "\(setting.name)")
            #expect(!setting.summary.isEmpty)
            #expect(!setting.standard.isEmpty)
        }
        let wrap = try #require(all.first { $0.name == "editor.soft_wrap" })
        #expect(wrap.standard == "false")
    }

    @Test("Every setting written out at its standard value is a file with nothing to report that changes nothing")
    func standardFile() {
        let file = Settings.all.map { "\($0.name) = \($0.standard)" }.joined(separator: "\n")
        #expect(settings(file) == Settings())
    }

    @Test("docs/config.md lists every setting with its standard value, and nothing else")
    func documented() throws {
        let file = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("docs/config.md")
        let text = try String(contentsOf: file, encoding: .utf8)
        // Table rows: | `name` | what it does | `standard` |
        var documented: [String: String] = [:]
        for line in text.split(separator: "\n") where line.hasPrefix("| `") {
            let cells = line.split(separator: "|", omittingEmptySubsequences: false).map { $0.trimmingCharacters(in: .whitespaces) }
            try #require(cells.count == 5, "\(line)")
            documented[cells[1].trimmingCharacters(in: ["`"])] = cells[3].trimmingCharacters(in: ["`"])
        }
        let actual = Dictionary(uniqueKeysWithValues: Settings.all.map { ($0.name, $0.standard) })
        #expect(documented == actual)
    }
}

/// Where the settings file is.
@Suite("The config file's place")
struct ConfigFileLocationTests {
    private let home = URL(fileURLWithPath: "/Users/me", isDirectory: true)

    @Test("config.toml, beside keys.toml")
    func place() {
        let location = DriftConfigLocation.locate(environment: [:], homeDirectory: home)
        #expect(location.config.path == "/Users/me/.config/drift/config.toml")
        let moved = DriftConfigLocation.locate(environment: ["DRIFT_CONFIG_DIR": "/tmp/drift-config"], homeDirectory: home)
        #expect(moved.config.path == "/tmp/drift-config/config.toml")
    }

    @Test("Reading a config file that is not there is no file, not an error")
    func missingFile() {
        let location = DriftConfigLocation.locate(
            environment: ["DRIFT_CONFIG_DIR": "/nonexistent/drift-\(UUID().uuidString)"], homeDirectory: home
        )
        #expect(location.readConfig() == nil)
        #expect(Settings(file: location.readConfig()) == Settings())
    }

    @Test("Reading a config file that is there gives its settings")
    func readsFile() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-config-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        try Data("[editor]\nsoft_wrap = true\n".utf8).write(to: directory.appendingPathComponent("config.toml"))
        // The keys file is another file, and is not read as settings.
        try Data("pane.split_right = \"cmd+k\"\n".utf8).write(to: directory.appendingPathComponent("keys.toml"))
        let location = DriftConfigLocation.locate(environment: ["DRIFT_CONFIG_DIR": directory.path], homeDirectory: home)
        let settings = Settings(file: location.readConfig())
        #expect(settings.softWrap)
        #expect(settings.diagnostics.isEmpty)
    }
}
