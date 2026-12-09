import Foundation
import Testing
@testable import DriftCore

/// What the Assertions console shows of a large folder: the same tests
/// as drift for Linux's (`linux/crates/drift-shell/src/assertions/tests.rs`),
/// so that both shells say the same.
@Suite("Assertions console")
struct AssertionsConsoleTests {
    private static func decode<T: Decodable>(_ text: String, as _: T.Type = T.self) throws -> T {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(T.self, from: Data(text.utf8))
    }

    private static func place(_ line: Int, _ column: Int) -> String {
        "{\"line\": \(line), \"column\": \(column), \"end_line\": \(line), \"end_column\": \(column + 6)}"
    }

    /// `soft` with its breaks shown as `|`.
    private static func plain(_ text: String) -> String {
        Assertions.soft(text).replacingOccurrences(of: String(Assertions.softBreak), with: "|")
    }

    @Test("A place breaks at its separators and nowhere inside a name")
    func aPlaceBreaksAtItsSeparators() {
        let place = "lib/gitlab/encryption/db_key_base_lockbox_keys.rb::Gitlab.Encryption.DbKeyBaseLockboxKeys.db_key_base_lockbox"
        let soft = Assertions.soft(place)
        #expect(soft.replacingOccurrences(of: String(Assertions.softBreak), with: "") == place)
        let parts = soft.split(separator: Assertions.softBreak).map(String.init)
        #expect(parts == [
            "lib/", "gitlab/", "encryption/", "db_key_base_lockbox_keys.rb::", "Gitlab.", "Encryption.",
            "DbKeyBaseLockboxKeys.", "db_key_base_lockbox",
        ])
        #expect(Self.plain("app/a.py:7") == "app/|a.py:7")
        #expect(Self.plain("drift 0.1.51 is here.") == "drift 0.1.51 is here.")
        #expect(Self.plain("OpenSSL::Cipher.new") == "OpenSSL::|Cipher.|new")
        #expect(Self.plain("Vault.seal in lib/a.rb") == "Vault.|seal in lib/|a.rb")
        #expect(Self.plain("a/") == "a/")
        #expect(Self.plain("x ... y") == "x ... y")
        #expect(Self.plain("") == "")
        #expect(Assertions.soft(soft) == soft)
    }

    @Test("A way is its function first and its file under it")
    func aWayIsItsFunctionFirst() throws {
        let ways: [Assertions.Way] = try Self.decode("""
        [{"kind": "wrapper", "function": "seal", "file": "app/security/crypto.py",
          "place": "app/security/crypto.py::seal", "at": \(Self.place(8, 4)), "calls": 1, "direct": [],
          "callers": 0, "unsure": 0, "caller_sites": []},
         {"kind": "direct", "function": null, "file": "legacy/sync.py", "place": "legacy/sync.py",
          "at": null, "calls": 1, "direct": [], "callers": 0, "unsure": 0, "caller_sites": []}]
        """)
        #expect(ways[0].name == "seal")
        #expect(ways[0].fileSaid == "app/security/crypto.py")
        #expect(ways[1].name == "sync.py, at the top of the file")
        #expect(ways[1].fileSaid == "legacy/sync.py")
    }

    @Test("What is called is shown with what it is sent to")
    func whatIsCalledIsShown() throws {
        let family: Assertions.Family = try Self.decode("""
        {"kind": "cipher", "title": "Encryption", "calls": 3, "uses": 3,
         "ways": [{"kind": "direct", "function": "Vault.seal", "file": "lib/vault.rb",
                   "place": "lib/vault.rb::Vault.seal", "at": \(Self.place(1, 6)), "calls": 3,
                   "direct": [
                     {"callee": "new", "shown": "OpenSSL::Cipher.new", "rule": "Ruby cipher", "at": \(Self.place(2, 4)), "text": ""},
                     {"callee": "new", "shown": "OpenSSL::Cipher.new", "rule": "Ruby cipher", "at": \(Self.place(3, 4)), "text": ""},
                     {"callee": "new", "shown": "Lockbox.new", "rule": "Ruby cipher", "at": \(Self.place(4, 4)), "text": ""}],
                   "callers": 0, "unsure": 0, "caller_sites": []}],
         "libraries": ["Ruby cipher"],
         "callees": [{"callee": "new", "shown": "OpenSSL::Cipher.new", "calls": 2},
                     {"callee": "new", "shown": "Lockbox.new", "calls": 1}]}
        """)
        #expect(family.called == "OpenSSL::Cipher.new 2, Lockbox.new 1")
        #expect(family.ways[0].detail == "direct: nothing calls it  \u{b7}  calls OpenSSL::Cipher.new x2, Lockbox.new")
        let broken: Assertions.ProposedBreak = try Self.decode("""
        {"fingerprint": "aa", "requirement": "", "file": "lib/x.rb", "function": "run", "at": \(Self.place(5, 2)),
         "callee": "new", "shown": "OpenSSL::Cipher.new", "text": "", "said": ""}
        """)
        #expect(broken.line == "lib/x.rb:6  OpenSSL::Cipher.new  in run")
        #expect(broken.what == "OpenSSL::Cipher.new  in run")
        #expect(broken.place == "lib/x.rb:6")
        // An engine that says no `shown` is read as before.
        let old: Assertions.Callee = try Self.decode(#"{"callee": "Fernet", "calls": 2}"#)
        #expect(old.said == "Fernet")
    }

    @Test("A census says what it is doing by the engine's phase")
    func aCensusSaysWhatItIsDoing() {
        var census = Assertions.Census(phase: "reading")
        #expect(census.working)
        #expect(census.said == "Counting the ways: listing the folder's files...")
        census.files = 15031
        census.read = 120
        #expect(census.said == "Counting the ways: 120 of 15031 files read...")
        census.read = 15031
        #expect(census.said == "Counting the ways: 15031 of 15031 files read...")
        census.phase = "counting"
        #expect(census.said == "Counting the ways: 15031 of 15031 files read, working out who calls what...")
        census.done = true
        census.phase = "done"
        #expect(!census.working)
        #expect(census.said.hasPrefix("No family"))
        let off = Assertions.Census(done: true, cancelled: true, phase: "cancelled")
        #expect(!off.working)
        #expect(off.said == "The census was called off.")
    }

    @Test("A long list is shown a part at a time")
    func aLongListIsShownAPartAtATime() {
        #expect(Assertions.paged(7, asked: 0) == Assertions.Paged(shown: 7, more: nil))
        #expect(Assertions.paged(Assertions.waysAtFirst, asked: 0).more == nil)
        let first = Assertions.paged(426, asked: 0)
        #expect(first.shown == Assertions.waysAtFirst)
        #expect(first.more == Assertions.More(label: "Show 50 More", said: "416 more, less called"))
        #expect(Assertions.paged(426, asked: 1).shown == 60)
        #expect(Assertions.paged(63, asked: 1).more?.label == "Show 3 More")
        #expect(Assertions.paged(63, asked: 2).more == nil)
        #expect(Assertions.paged(30, asked: 99) == Assertions.Paged(shown: 30, more: nil))
        // Accepted breaks are not called, more or less.
        #expect(Assertions.paged(300, asked: 0, less: nil).more?.said == "290 more")
    }

    @Test("A seal with many changes lists the first and counts the rest")
    func aSealWithManyChanges() {
        #expect(Assertions.moreChanges(3) == nil)
        #expect(Assertions.moreChanges(Assertions.changesShown) == nil)
        #expect(Assertions.moreChanges(Assertions.changesShown + 428) == "and 428 more changes: drift gate seal in a terminal lists every one")
        #expect(Assertions.moreChanges(Assertions.changesShown + 1) == "and 1 more change: drift gate seal in a terminal lists every one")
    }

    @Test("A change the check under way already read asks for no other")
    func aChangeAlreadyReadAsksForNoOther() {
        var checks = Assertions.Rechecks()
        let written = Assertions.Inputs(flow: "[[require]]\nname = \"One way\"\n", accepted: "")
        #expect(checks.wants(written))
        checks.started(written)
        #expect(checks.count == 1)
        #expect(!checks.wants(written))
        let accepted = Assertions.Inputs(flow: "[[require]]\nname = \"One way\"\n", accepted: "[[accepted]]\n")
        #expect(checks.wants(accepted))
        checks.started(accepted)
        #expect(!checks.wants(accepted))
        #expect(checks.count == 2)
        #expect(checks.wants(Assertions.Inputs(flow: "[[require]]\nname = \"Another\"\n", accepted: "[[accepted]]\n")))
        checks.forget()
        #expect(checks.wants(accepted))
    }

    @Test("Sealing and installing ask for no check")
    func sealingAndInstallingAskForNoCheck() {
        #expect(Assertions.checkedFile("flow.toml"))
        #expect(Assertions.checkedFile("accepted.toml"))
        #expect(!Assertions.checkedFile("seal"))
        #expect(!Assertions.checkedFile("owners"))
        #expect(!Assertions.checkedFile("flow-reviews.toml"))
        #expect(Assertions.Reread.of("seal") == .stands)
        #expect(Assertions.Reread.of("owners") == .stands)
        #expect(Assertions.Reread.of("accepted.toml") == .stands)
        #expect(Assertions.Reread.of("flow.toml") == .config)
        #expect(Assertions.Reread.of("flow-reviews.toml") == .config)
        #expect(Assertions.Reread.of(".drift") == .config)
        #expect(Assertions.Reread.of("notes.txt") == .nothing)
        #expect([Assertions.Reread.stands, .nothing, .stands].max() == .stands)
        #expect([Assertions.Reread.stands, .config].max() == .config)
    }

    @Test("What is under way is said")
    func whatIsUnderWayIsSaid() {
        #expect(Assertions.checkingSaid(nil) == "Checking the assertions...")
        let progress = ArchRules.Progress(done: false, files: 15031, read: 9000, requirements: [])
        #expect(Assertions.checkingSaid(progress) == "Checking the assertions: 9000 of 15031 files read...")
    }
}
