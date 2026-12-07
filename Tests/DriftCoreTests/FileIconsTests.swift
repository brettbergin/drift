import Foundation
import Testing
@testable import DriftCore

/// Which picture the folder tree shows beside a name (docs/icons.md):
/// a file's by its whole name, then by its extensions, longest first,
/// then by the language a pack knows it as; a folder's by its name.
/// The table and the pictures are the ones in `icons/`.
@Suite("FileIcons")
struct FileIconsTests {
    static let repository = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    static let folder = repository.appendingPathComponent("icons")

    private func icons() throws -> FileIcons {
        try FileIcons(folder: Self.folder)
    }

    @Test("A file a whole name is known for gets that name's picture", arguments: [
        ("Dockerfile", "docker"),
        ("Makefile", "makefile"),
        ("LICENSE", "license"),
        ("README.md", "readme"),
        ("go.mod", "go-mod"),
        ("go.sum", "go-mod"),
        ("Cargo.toml", "rust"),
        ("Cargo.lock", "lock"),
        ("package.json", "nodejs"),
        ("yarn.lock", "yarn"),
        ("Gemfile", "gemfile"),
        (".gitignore", "git"),
        (".dockerignore", "docker"),
        ("NOTICE", "license"),
    ])
    func wholeNames(name: String, icon: String) throws {
        #expect(try icons().file(named: name) == icon)
    }

    @Test("A name is known in any case")
    func anyCase() throws {
        #expect(try icons().file(named: "readme.MD") == "readme")
        #expect(try icons().file(named: "MAKEFILE") == "makefile")
        #expect(try icons().file(named: "PHOTO.PNG") == "image")
    }

    @Test("Failing its name, a file gets its extension's picture", arguments: [
        ("main.py", "python"),
        ("lib.rs", "rust"),
        ("notes.md", "markdown"),
        ("data.json", "json"),
        ("ci.yml", "yaml"),
        ("photo.png", "image"),
        ("backup.zip", "zip"),
        ("paper.pdf", "pdf"),
        ("rows.csv", "table"),
        ("clip.mp4", "video"),
        ("notes.txt", "document"),
    ])
    func extensions(name: String, icon: String) throws {
        #expect(try icons().file(named: name) == icon)
    }

    @Test("The longest extension a name has wins: a.d.ts is d.ts before it is ts")
    func longestExtension() throws {
        let icons = try icons()
        #expect(icons.file(named: "types.d.ts") == "typescript-def")
        #expect(icons.file(named: "app.test.ts") == "test-ts")
        #expect(icons.file(named: "app.ts") == "typescript")
        // No line for tar.gz: it is a gz.
        #expect(icons.file(named: "all.tar.gz") == "zip")
        // A name that is only a dot and an extension has that extension.
        #expect(icons.file(named: ".env") == "tune")
    }

    @Test("A name can be known only in a folder of a given name")
    func inAFolder() throws {
        let icons = try icons()
        #expect(icons.file(named: "FUNDING.yml", in: ".github") == "github-sponsors")
        #expect(icons.file(named: "FUNDING.yml", in: "docs") == "yaml")
        #expect(icons.file(named: "FUNDING.yml") == "yaml")
    }

    @Test("A file only a language pack knows gets the language's picture")
    func byLanguage() throws {
        let icons = try icons()
        // A script with no extension, known by its #! line.
        #expect(icons.file(named: "deploy", language: "python") == "python")
        #expect(icons.file(named: "run", language: "bash") == "console")
        #expect(icons.file(named: "Dockerfile.dev", language: "dockerfile") == "docker")
        #expect(icons.file(named: "deploy", language: "no-such-pack") == "file")
    }

    @Test("A name or an extension says more than the language does")
    func nameBeforeLanguage() throws {
        let icons = try icons()
        #expect(icons.file(named: "Cargo.toml", language: "toml") == "rust")
        #expect(icons.file(named: "package.json", language: "json") == "nodejs")
        #expect(icons.file(named: "types.d.ts", language: "typescript") == "typescript-def")
    }

    @Test("A file nothing is known of gets the plain picture")
    func fallback() throws {
        let icons = try icons()
        #expect(icons.file(named: "mystery") == "file")
        #expect(icons.file(named: "thing.zzzunknown") == "file")
        #expect(icons.file(named: "") == "file")
    }

    @Test("A folder gets its name's picture, open or closed")
    func folders() throws {
        let icons = try icons()
        #expect(icons.folder(named: "src", open: false) == "folder-src")
        #expect(icons.folder(named: "src", open: true) == "folder-src-open")
        #expect(icons.folder(named: "Tests", open: false) == "folder-test")
        #expect(icons.folder(named: "node_modules", open: false) == "folder-node")
        #expect(icons.folder(named: "whatever", open: false) == "folder")
        #expect(icons.folder(named: "whatever", open: true) == "folder-open")
    }

    @Test("A folder named .name, _name, -name or __name__ is name")
    func folderForms() throws {
        let icons = try icons()
        #expect(icons.folder(named: ".github", open: false) == "folder-github")
        #expect(icons.folder(named: ".git", open: true) == "folder-git-open")
        #expect(icons.folder(named: "_scripts", open: false) == "folder-scripts")
        #expect(icons.folder(named: "__tests__", open: false) == "folder-test")
        #expect(icons.folder(named: ".", open: false) == "folder")
        #expect(icons.folder(named: "____", open: false) == "folder")
    }

    @Test("An entry of the tree gets its picture by its name, its folder, and its language")
    func entries() throws {
        let icons = try icons()
        let file = Workspace.Entry(name: "FUNDING.yml", path: ".github/FUNDING.yml", kind: .file, ignored: false)
        #expect(icons.icon(for: file, open: false) == "github-sponsors")
        let script = Workspace.Entry(name: "deploy", path: "bin/deploy", kind: .file, ignored: false, language: "python")
        #expect(icons.icon(for: script, open: false) == "python")
        let folder = Workspace.Entry(name: "docs", path: "docs", kind: .folder, ignored: false)
        #expect(icons.icon(for: folder, open: true) == "folder-docs-open")
    }

    @Test("On a light background a picture drawn for one is used, where there is one")
    func light() throws {
        let icons = try icons()
        #expect(icons.picture(of: "toml", light: true) == "toml_light")
        #expect(icons.picture(of: "toml", light: false) == "toml")
        #expect(icons.picture(of: "python", light: true) == "python")
    }

    @Test("Every picture the table names is in icons/svg, and nothing else is")
    func everyPictureIsThere() throws {
        let icons = try icons()
        let there = try Set(
            FileManager.default.contentsOfDirectory(atPath: Self.folder.appendingPathComponent("svg").path)
                .filter { $0.hasSuffix(".svg") }.map { String($0.dropLast(4)) }
        )
        #expect(icons.pictures.subtracting(there).sorted() == [])
        #expect(there.subtracting(icons.pictures).sorted() == [])
        #expect(there.count > 500)
    }

    @Test("Every language pack has a picture")
    func everyPack() throws {
        let icons = try icons()
        let packs = try FileManager.default.contentsOfDirectory(
            at: Self.repository.appendingPathComponent("packs"), includingPropertiesForKeys: [.isDirectoryKey]
        ).filter { (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }.map(\.lastPathComponent)
        #expect(packs.count > 10)
        for pack in packs {
            #expect(icons.file(named: "x", language: pack) != "file", "the \(pack) pack has no picture")
        }
    }

    @Test("A table that is not one is refused")
    func notATable() {
        #expect(throws: (any Error).self) { try FileIcons(data: Data("{}".utf8)) }
        #expect(throws: (any Error).self) { try FileIcons(folder: URL(fileURLWithPath: "/nonexistent/icons")) }
    }

    @Test("An entry says its language when the engine gives one")
    func entryLanguage() throws {
        let with = try JSONDecoder().decode(
            Workspace.Entry.self,
            from: Data(#"{"name":"run","path":"bin/run","kind":"file","ignored":false,"language":"bash"}"#.utf8)
        )
        #expect(with.language == "bash")
        let without = try JSONDecoder().decode(
            Workspace.Entry.self, from: Data(#"{"name":"run","path":"bin/run","kind":"file","ignored":false}"#.utf8)
        )
        #expect(without.language == nil)
    }
}
