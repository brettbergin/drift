import Foundation
import Testing
@testable import DriftCore

@Suite("When drift last asked for an update")
struct UpdateRecordTests {
    private func scratch() -> URL {
        FileManager.default.temporaryDirectory.appendingPathComponent("drift-record-\(UUID().uuidString)")
    }

    @Test("The time of the last check is kept between runs")
    func kept() throws {
        let folder = scratch()
        defer { try? FileManager.default.removeItem(at: folder) }
        let record = UpdateRecord(file: folder.appendingPathComponent("updates.json"))
        #expect(record.lastChecked == nil, "never, before the first check")

        let then = Date(timeIntervalSince1970: 1_800_000_000)
        record.lastChecked = then
        #expect(UpdateRecord(file: folder.appendingPathComponent("updates.json")).lastChecked == then)
    }

    @Test("A record that cannot be read is no record")
    func unreadable() throws {
        let folder = scratch()
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent("updates.json")
        for garbage in ["", "not json", "[]", "{\"last_checked\": \"yesterday\"}"] {
            try Data(garbage.utf8).write(to: file)
            #expect(UpdateRecord(file: file).lastChecked == nil, "\(garbage)")
        }
    }

    @Test("It lives beside the saved session")
    func besideTheSession() {
        let record = UpdateRecord(besideSession: URL(fileURLWithPath: "/tmp/drift/session.json"))
        #expect(record.file.path == "/tmp/drift/updates.json")
    }
}

@Suite("The updates setting")
struct UpdateSettingTests {
    private func settings(_ text: String) -> Settings {
        Settings(file: TOMLDocument.parse(text))
    }

    @Test("updates.check: whether drift asks for a newer release by itself")
    func check() {
        #expect(Settings().checksForUpdates, "it does, unless told not to")
        #expect(!settings("[updates]\ncheck = false\n").checksForUpdates)
        #expect(settings("updates.check = true").checksForUpdates)
        #expect(settings("[updates]\ncheck = false\n").diagnostics.isEmpty)
        #expect(settings("[updates]\ncheck = false\n") != Settings())
    }

    @Test("A value that is not true or false is a mistake, and changes nothing")
    func mistake() {
        let wrong = settings("[updates]\ncheck = \"never\"\n")
        #expect(wrong.checksForUpdates)
        #expect(wrong.diagnostics == [Settings.Diagnostic(line: 2, message: "updates.check is true or false, without quotes")])
    }
}
