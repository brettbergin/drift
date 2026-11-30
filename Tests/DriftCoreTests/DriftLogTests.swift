import Foundation
import OSLog
import Testing
@testable import DriftCore

/// drift's lines in the system log: that what drift reports can be read
/// back, as it was written.
///
/// This is the test M0 lacked. Lines logged then seemed never to arrive.
/// Lines do arrive, but with their text hidden unless it was marked
/// public: the system log shows `<private>` in its place, and a search
/// for the text finds nothing. So these read the log back and look at
/// the text.
@Suite("DriftLog")
struct DriftLogTests {
    /// This process's lines in the system log from drift's subsystem
    /// that have `marker` in them.
    ///
    /// A read takes about a second, and a line written before it began
    /// is there by its end. The reads after the first are for a machine
    /// that is slower than that.
    private func lines(with marker: String, since start: Date, expecting count: Int = 1) throws -> [OSLogEntryLog] {
        let store = try OSLogStore(scope: .currentProcessIdentifier)
        let predicate = NSPredicate(format: "subsystem == %@", DriftLog.subsystem)
        var found: [OSLogEntryLog] = []
        for _ in 0..<3 where found.count < count {
            found = try store.getEntries(at: store.position(date: start), matching: predicate)
                .compactMap { $0 as? OSLogEntryLog }
                .filter { $0.composedMessage.contains(marker) }
        }
        return found
    }

    /// Something no other line has in it.
    private func marker() -> String {
        "mark-\(UUID().uuidString)"
    }

    @Test("A problem drift reports can be read back from the system log, as it was written")
    func problem() throws {
        let marker = marker()
        let start = Date().addingTimeInterval(-1)
        DriftLog.problem("keys.toml:3: there is no command named pane.splt \(marker)", category: "test")

        let found = try lines(with: marker, since: start)
        try #require(found.count == 1, "the line is in the log, with its text showing")
        #expect(found[0].composedMessage == "keys.toml:3: there is no command named pane.splt \(marker)")
        #expect(found[0].subsystem == "com.brettbergin.drift")
        #expect(found[0].category == "test")
        #expect(found[0].level == .error, "kept, and shown without asking for more")
    }

    @Test("A note is kept too")
    func note() throws {
        let marker = marker()
        let start = Date().addingTimeInterval(-1)
        DriftLog.note("the session was restored \(marker)", category: "test")

        let found = try lines(with: marker, since: start)
        try #require(found.count == 1)
        #expect(found[0].composedMessage == "the session was restored \(marker)")
        #expect(found[0].level == .notice, "the level the log keeps and shows by default")
    }

    @Test("What is reported is text, not a format")
    func notAFormat() throws {
        let marker = marker()
        let start = Date().addingTimeInterval(-1)
        DriftLog.problem("100%@ of %d \(marker) %s", category: "test")
        let found = try lines(with: marker, since: start)
        try #require(found.count == 1)
        #expect(found[0].composedMessage == "100%@ of %d \(marker) %s")
    }

    @Test("Each line says what part of drift it is from")
    func categories() throws {
        let marker = marker()
        let start = Date().addingTimeInterval(-1)
        DriftLog.problem("first \(marker)", category: "session")
        DriftLog.note("second \(marker)", category: "config")
        let found = try lines(with: marker, since: start, expecting: 2)
        #expect(Set(found.map(\.category)) == ["session", "config"])
    }

    @Test("The same line goes to standard error, for a drift started from a terminal")
    func standardError() throws {
        let marker = marker()
        var echoed: [String] = []
        DriftLog.withEcho({ echoed.append($0) }) {
            DriftLog.problem("could not save the session \(marker)", category: "test")
            DriftLog.note("a note \(marker)", category: "test")
        }
        #expect(echoed == ["drift: could not save the session \(marker)\n", "drift: a note \(marker)\n"])
    }

    @Test("A detail goes to standard error and stays out of the log")
    func detail() throws {
        // Every line in the log is public, so what might hold text from a
        // document (here, the engine quoting what it was sent) is kept
        // out of it.
        let marker = marker()
        let text = "text-\(UUID().uuidString)"
        let start = Date().addingTimeInterval(-1)
        var echoed: [String] = []
        DriftLog.withEcho({ echoed.append($0) }) {
            DriftLog.problem(
                "editor command failed: bad_arguments \(marker)",
                detail: "invalid type: string \"\(text)\", expected u64", category: "test"
            )
        }
        #expect(echoed == [
            "drift: editor command failed: bad_arguments \(marker): invalid type: string \"\(text)\", expected u64\n",
        ])

        let found = try lines(with: marker, since: start)
        try #require(found.count == 1)
        #expect(found[0].composedMessage == "editor command failed: bad_arguments \(marker)")
    }

    @Test("An engine failure has a word for the log that has nothing of a document in it")
    func engineFailureCode() {
        let refused = EngineError.command(code: "bad_arguments", message: "invalid type: string \"my text\", expected u64")
        #expect(refused.code == "bad_arguments")
        #expect(EngineError.malformed("cannot decode the answer to edit.insert: my text").code == "malformed")
        #expect(EngineError.unavailable.code == "unavailable")
        #expect(EngineError.abiMismatch(expected: 3, linked: 2).code == "abi_mismatch")
    }
}
