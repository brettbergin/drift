import Foundation
import Testing
@testable import DriftCore

/// The Assertions models, held to the engine's and the gate's answers as
/// they are written (docs/commands.md, docs/gate.md). The same tests as
/// drift for Linux's (`linux/crates/drift-shell/src/assertions/tests.rs`),
/// so that both shells say the same.
@Suite("Rules")
struct AssertionsTests {
    private static func decode<T: Decodable>(_ text: String, as _: T.Type = T.self) throws -> T {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(T.self, from: Data(text.utf8))
    }

    /// An edit as the engine is handed it.
    private static func json(_ value: some Encodable) throws -> JSONValue {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        return try JSONDecoder().decode(JSONValue.self, from: encoder.encode(value))
    }

    private static func requirement(_ text: String) throws -> FlowConfig.Requirement {
        try decode(text)
    }

    private static func config() throws -> FlowConfig {
        try decode("""
        {"path": "/f/.drift/flow.toml", "exists": true, "version": "aa", "problem": null,
         "disable": [], "tests": false, "servers": false,
         "look": {"depth": 8, "returns": 1, "each": 3, "limit": 500}, "look_set": {},
         "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
         "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
         "rules": [
          \(rule("source", "Flask request data", "request", "pack")),
          \(rule("sink", "SQL execution", "sql", "pack")),
          \(rule("sink", "Database writes", "datastore", "folder")),
          \(rule("mark", "Python cipher (cryptography, PyCryptodome, PyNaCl)", "cipher", "pack")),
          \(rule("mark", "Login check", "auth", "folder")),
          \(rule("mark", "seal (the one way to encrypt)", "sanctioned", "folder"))
         ],
         "requirements": [
          {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
           "message": null, "by": "call", "calls": null, "only_in": [], "unknown": []},
          {"name": "One way to encrypt", "from": "", "to": "", "through": null,
           "message": "use app.security.crypto.seal", "calls": "cipher",
           "only_in": ["app/security/crypto.py::seal"], "by": "call", "unknown": []}
         ],
         "reviews": {"fine": 0, "fix": 0, "problem": null},
         "reviews_path": "/f/.drift/flow-reviews.toml", "problems": []}
        """)
    }

    private static func rule(_ role: String, _ name: String, _ kind: String, _ from: String) -> String {
        """
        {"as": "\(role)", "name": "\(name)", "kind": "\(kind)", "framework": null, "language": "python",
         "symbols": [], "query": null, "defined": null, "from": "\(from)", "on": true, "overridden": false,
         "argument": null, "builds": false}
        """
    }

    private static func place(_ line: Int, _ column: Int) -> String {
        "{\"line\": \(line), \"column\": \(column), \"end_line\": \(line), \"end_column\": \(column + 6)}"
    }

    private static func end(_ file: String, _ line: Int) -> String {
        "{\"rule\": \"\", \"kind\": \"\", \"file\": \"\(file)\", \"function\": null, \"at\": \(place(line, 4)), \"text\": \"\"}"
    }

    /// A break as `arch.poll` says it; `more` is the rest of its keys,
    /// written as JSON.
    private static func broken(
        _ requirement: String, _ file: String, _ line: Int, _ fingerprint: String,
        callee: String = "Fernet", said: String? = nil, uncertain: Bool = false, more: String
    ) -> String {
        let said = said ?? "\(requirement): \(callee) is called here, outside app/security/crypto.py::seal"
        return """
        {"requirement": "\(requirement)", "uncertain": \(uncertain),
         "said": "\(said)", "file": "\(file)", "at": \(place(line, 11)), "fingerprint": "\(fingerprint)",
         "path": {"source": \(end(file, line)), "hops": [], "sink": \(end(file, line)), "confidence": 1.0,
                  "fingerprint": "\(fingerprint)"}\(more.isEmpty ? "" : ", " + more)}
        """
    }

    /// A check of a folder with an Only Here broken three ways (one
    /// accepted) and an every-write drift is not sure of, as `arch.poll`
    /// says them.
    private static func checked() throws -> ArchRules.Progress {
        let only = "\"calls\": \"cipher\", \"only_in\": [\"app/security/crypto.py::seal\"]"
        return try decode("""
        {"done": true, "cancelled": false, "files": 4, "read": 4, "truncated": false, "problems": [],
         "requirements": [
          {"name": "One way to encrypt", "from": "", "to": "", "through": null, "calls": "cipher",
           "only_in": ["app/security/crypto.py::seal"], "broken": 2, "accepted": 1},
          {"name": "Every write is encrypted", "from": "", "to": "datastore", "through": "encrypt",
           "calls": null, "only_in": [], "broken": 0, "by": "value", "uncertain": 1},
          {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
           "calls": null, "only_in": [], "broken": 0}
         ],
         "broken": [
          \(broken("One way to encrypt", "legacy/sync.py", 5, "fd1c", callee: "AES.new",
                   more: "\"accepted\": true, \"callee\": \"AES.new\", \"by\": \"call\", \"through\": null, \(only)")),
          \(broken("One way to encrypt", "billing/export.py", 5, "1fa5", more: "\"callee\": \"Fernet\", \"by\": \"call\", \"through\": null, \(only)")),
          \(broken("One way to encrypt", "utils/fields.py", 5, "0ef2", callee: "AES.new",
                   more: "\"callee\": \"AES.new\", \"by\": \"call\", \"through\": null, \(only)")),
          \(broken("Every write is encrypted", "app/models.py", 9, "77aa",
                   said: "Every write is encrypted: drift cannot tell whether what is handed here passed encrypt",
                   uncertain: true, more: "\"by\": \"value\", \"through\": \"encrypt\""))
         ]}
        """)
    }

    // MARK: Sentences and standing

    @Test("Every kind reads as a sentence")
    func everyKindReadsAsASentence() throws {
        let through = try Self.requirement(#"{"name": "a", "from": "request", "to": "sql", "through": "auth"}"#)
        #expect(through.kind == .through)
        #expect(through.sentence == "Paths from request to sql pass auth")
        let byValue = try Self.requirement(#"{"name": "a", "from": "request", "to": "sql", "through": "auth", "by": "value"}"#)
        #expect(byValue.sentence == "Paths from request to sql pass auth, by value: what reaches sql came out of it")
        let every = try Self.requirement(#"{"name": "a", "from": "", "to": "datastore", "through": "encrypt", "by": "value"}"#)
        #expect(every.kind == .everyWrite)
        #expect(every.sentence == "Every call of datastore is handed what encrypt made")
        let everyByCall = try Self.requirement(#"{"name": "a", "to": "datastore", "through": "encrypt", "by": "call"}"#)
        #expect(everyByCall.sentence == "Every call of datastore is handed what passed encrypt")
        let writtenOut = try Self.requirement(#"{"name": "a", "from": "", "to": "datastore"}"#)
        #expect(writtenOut.sentence == "Every call of datastore is handed only what is written out")
        let none = try Self.requirement(#"{"name": "a", "from": "request", "to": "eval", "through": null}"#)
        #expect(none.kind == .noPath)
        #expect(none.sentence == "No path from request to eval")
        let only = try Self.requirement(
            #"{"name": "a", "from": "", "to": "", "calls": "cipher", "only_in": ["app/security/crypto.py::seal"]}"#
        )
        #expect(only.kind == .onlyHere)
        #expect(only.sentence == "Calls of cipher are made only in app/security/crypto.py::seal")
        // Several places, and what names anything.
        #expect(Assertions.sentence(from: "", to: "", through: nil, byValue: false, calls: "*", onlyIn: ["a.py", "b/**"])
            == "Calls of any mark are made only in a.py, b/**")
        #expect(Assertions.sentence(from: "*", to: "*", through: "*", byValue: false, calls: nil, onlyIn: [])
            == "Paths from any source to any sink pass any mark")
        // An empty end is never written as a hole in the sentence.
        #expect(Assertions.sentence(from: "request", to: "", through: nil, byValue: false, calls: nil, onlyIn: [])
            == "No path from request to nothing named")
        #expect(Assertions.sentence(from: "", to: "", through: nil, byValue: false, calls: "cipher", onlyIn: [])
            == "Calls of cipher are made only in no place named")
        #expect(Assertions.Kind.allCases.map(\.title) == ["Must pass through", "Every write passes through", "Only allowed here", "Must never reach"])
    }

    @Test("A row counts violated, not sure and allowed")
    func aRowCountsBrokenNotSureAndAccepted() throws {
        let config = try Self.config()
        let checked = try Self.checked()
        let only = config.requirements[1]
        #expect(Assertions.standing(only, checked: nil).said == "Not checked yet")
        let stands = Assertions.standing(only, checked: checked)
        #expect(stands.broken == 2 && stands.unsure == 0 && stands.accepted == 1)
        #expect(stands.said == "2 violated  \u{b7}  1 allowed")
        #expect(!stands.holds)
        let every = try Self.requirement(#"{"name": "Every write is encrypted", "to": "datastore"}"#)
        let everyStands = Assertions.standing(every, checked: checked)
        #expect(everyStands.said == "Holds  \u{b7}  1 not sure")
        #expect(everyStands.holds)
        #expect(Assertions.standing(config.requirements[0], checked: checked).said == "Holds")
        var never = config.requirements[0]
        never.unknown = ["no mark is called auth"]
        #expect(Assertions.standing(never, checked: checked).said == "It can never be violated: no mark is called auth")
        // The side counts what drift is sure of and nobody accepted.
        #expect(Assertions.sideCount(config, checked: nil) == "2")
        #expect(Assertions.sideCount(config, checked: checked) == "2 \u{b7} 2 violated")
    }

    @Test("Violations are listed violated first, and only those can be allowed")
    func breaksAreListedBrokenFirst() throws {
        let checked = try Self.checked()
        let rows = Assertions.breakRows(checked, name: "One way to encrypt")
        #expect(rows.map(\.state) == [.broken, .broken, .accepted])
        #expect(rows[0].title == "Fernet is called here, outside app/security/crypto.py::seal")
        #expect(rows[0].detail == "billing/export.py:6")
        #expect(rows[0].file == "billing/export.py" && rows[0].at.line == 5)
        #expect(rows[0].accept == Assertions.AcceptBreak(fingerprint: "1fa5", requirement: "One way to encrypt", place: "billing/export.py:6"))
        #expect(try Self.json(rows[0].accept) == .object([
            "fingerprint": .string("1fa5"), "requirement": .string("One way to encrypt"), "where": .string("billing/export.py:6"),
        ]))
        #expect(rows[2].detail == "legacy/sync.py:6  \u{b7}  allowed")
        #expect(rows[2].accept == nil)
        // Where the assertion has a message of its own, what is called
        // is still said.
        var worded = checked
        worded.broken[1].said = "One way to encrypt: use app.security.crypto.seal"
        let wordedRows = Assertions.breakRows(worded, name: "One way to encrypt")
        #expect(wordedRows[0].title == "use app.security.crypto.seal")
        #expect(wordedRows[0].detail == "billing/export.py:6  \u{b7}  calls Fernet")
        let unsure = Assertions.breakRows(checked, name: "Every write is encrypted")
        #expect(unsure[0].state == .notSure)
        #expect(unsure[0].title == "drift cannot tell whether what is handed here passed encrypt")
        #expect(unsure[0].detail == "app/models.py:10  \u{b7}  not sure: it does not block")
        #expect(unsure[0].accept == nil)
        #expect(Assertions.breakRows(nil, name: "One way to encrypt").isEmpty)
    }

    @Test("What is allowed or not sure is not news, and does not count")
    func acceptedAndUnsureAreNotNews() throws {
        let checked = try Self.checked()
        // Two of the four are breaks the gate would block on.
        #expect(ArchRules.newlyBroken(checked, before: nil).count == 2)
        #expect(ArchRules.news(checked, before: nil) == "Violates One way to encrypt: billing/export.py:6 (and 1 more)")
        #expect(ArchRules.standing(of: checked, requires: true, waiting: false) == "1 of 3 rules are violated, in 2 places.")
        #expect(ArchRules.standing(of: "One way to encrypt", in: checked) == "2 calls violate it")
        #expect(ArchRules.summary(of: checked) == "1 rule violated: One way to encrypt")
        // The list leaves out what is accepted, and says what it is not
        // sure of.
        let rows = ArchRules.rows(of: checked)
        #expect(rows.count == 3)
        #expect(rows[0].detail == "billing/export.py:6   Fernet is called here, outside app/security/crypto.py::seal")
        #expect(rows[2].detail.hasSuffix("(not sure)"))
        // Each kind is said in the Flow panel's list of rules.
        #expect(checked.requirements[0].said == "Calls of cipher are made only in app/security/crypto.py::seal")
        #expect(checked.requirements[1].said == "Every call of datastore is handed what encrypt made")
        // With only accepted and unsure ones left, the last break has
        // gone.
        var after = checked
        after.broken.removeAll { $0.blocks }
        #expect(ArchRules.news(after, before: checked) == "No rule is violated now")
    }

    // MARK: The form

    @Test("The form offers the catalog, with families under plain titles")
    func theFormOffersTheCatalog() throws {
        let config = try Self.config()
        func titles(_ what: String, _ current: String) -> [String] {
            Assertions.choices(config, what: what, current: current).map(\.title)
        }
        #expect(titles("source", "*") == ["Any source", "request", "Flask request data"])
        #expect(titles("mark", "") == [
            "Any mark", "auth", "Encryption (cipher)", "sanctioned", "Login check",
            "Python cipher (cryptography, PyCryptodome, PyNaCl)", "seal (the one way to encrypt)",
        ])
        // The sanctioned way is not what an Only Here is about.
        let calls = Assertions.choices(config, what: "calls", current: "token")
        #expect(calls.allSatisfy { $0.value != "sanctioned" })
        #expect(calls[2].value == "cipher")
        #expect(calls.last?.title == "token (not known)")
        #expect(Assertions.familyTitle("password-hash") == "Password hashing")
        #expect(Assertions.familyTitle("hash") == "Hashing")
        #expect(Assertions.familyTitle("session") == nil)
        #expect(Assertions.familyTitle("auth") == nil)
    }

    @Test("A new rule is by value, and each kind writes only what it says")
    func eachKindWritesOnlyWhatItSays() throws {
        let config = try Self.config()
        var draft = Assertions.Draft()
        #expect(draft.byValue)
        #expect(draft.kind == .through)
        #expect(draft.problems(config, was: nil) == ["Give it a name", "Choose the mark the paths are to pass"])
        draft.name = " Logins first "
        draft.from = "request"
        draft.to = "sql"
        draft.through = "auth"
        draft.message = " call require_login "
        #expect(draft.problems(config, was: nil).isEmpty)
        #expect(draft.sentence == "Paths from request to sql pass auth, by value: what reaches sql came out of it")
        #expect(try Self.json(draft.edit(was: nil)) == .object([
            "op": .string("require"),
            "requirement": .object([
                "name": .string("Logins first"), "from": .string("request"), "to": .string("sql"),
                "through": .string("auth"), "by": .string("value"), "message": .string("call require_login"),
            ]),
        ]))
        // Every write: no from at all, as the engine reads one.
        draft.setKind(.everyWrite)
        draft.to = "datastore"
        draft.through = "sanctioned"
        #expect(draft.problems(config, was: nil).isEmpty)
        #expect(try Self.json(draft.edit(was: "Old")) == .object([
            "op": .string("require"), "was": .string("Old"),
            "requirement": .object([
                "name": .string("Logins first"), "to": .string("datastore"), "through": .string("sanctioned"),
                "by": .string("value"), "message": .string("call require_login"),
            ]),
        ]))
        // With no mark it is only what is written out, which is not by
        // value.
        draft.through = ""
        let written = try Self.json(draft.edit(was: nil))
        #expect(written["requirement"]?["by"] == .string("call"))
        #expect(written["requirement"]?["through"] == nil)
        // No path: by call, so that a by = "value" the file had goes.
        draft.setKind(.noPath)
        #expect(draft.from == "request")
        draft.message = ""
        #expect(try Self.json(draft.edit(was: nil)) == .object([
            "op": .string("require"),
            "requirement": .object([
                "name": .string("Logins first"), "from": .string("request"), "to": .string("datastore"), "by": .string("call"),
            ]),
        ]))
        // Only here: calls and only_in alone.
        draft.setKind(.onlyHere)
        #expect(draft.problems(config, was: nil) == ["Choose what the calls are of", "Add at least one place the calls may be made"])
        draft.calls = "cipher"
        let first = draft.addPlace(" app/security/crypto.py ")
        let again = draft.addPlace("app/security/crypto.py")
        let second = draft.addPlace("legacy/sync.py::Vault.seal")
        #expect(first && !again && second)
        #expect(draft.problems(config, was: nil).isEmpty)
        #expect(try Self.json(draft.edit(was: nil)) == .object([
            "op": .string("require"),
            "requirement": .object([
                "name": .string("Logins first"), "calls": .string("cipher"),
                "only_in": .array([.string("app/security/crypto.py"), .string("legacy/sync.py::Vault.seal")]),
            ]),
        ]))
        draft.onlyIn.append("crypto.py::")
        #expect(draft.problems(config, was: nil) == ["\"crypto.py::\" names no place: a file, a glob of files, or file::function"])
    }

    @Test("The form refuses what the engine would")
    func theFormRefusesWhatTheEngineWould() throws {
        let config = try Self.config()
        // Two of one name, unless it is the one being changed.
        var draft = Assertions.Draft(config.requirements[0])
        #expect(!draft.byValue)
        #expect(draft.problems(config, was: "Logins are checked").isEmpty)
        #expect(draft.problems(config, was: nil) == ["Another rule is called \"Logins are checked\""])
        draft.name = "One way to encrypt"
        #expect(draft.problems(config, was: "Logins are checked") == ["Another rule is called \"One way to encrypt\""])
        // An Only Here opens as one, and a missing from is every write.
        let only = Assertions.Draft(config.requirements[1])
        #expect(only.kind == .onlyHere)
        #expect(only.calls == "cipher")
        #expect(only.onlyIn == ["app/security/crypto.py::seal"])
        #expect(only.problems(config, was: "One way to encrypt").isEmpty)
        #expect(try Self.json(only.edit(was: "One way to encrypt")) == Self.json(config.requirements[1].edit(was: nil)))
        let every = Assertions.Draft(try Self.requirement(
            #"{"name": "Encrypted", "from": "", "to": "datastore", "through": "encrypt", "by": "value"}"#
        ))
        #expect(every.kind == .everyWrite)
        #expect(every.byValue)
        #expect(every.problems(config, was: nil).isEmpty)
        var empty = every
        empty.to = " "
        #expect(empty.problems(config, was: nil) == ["Choose what is written to"])
        // Places, as the engine reads them.
        for right in ["a.py", "app/**", "a.py::f", "a.py::Vault.seal", "a.rs::Vault::seal"] {
            #expect(Assertions.placeIsRight(right), "\(right)")
        }
        for wrong in ["", " ", "::f", "a.py::", "a.py::Vault..seal"] {
            #expect(!Assertions.placeIsRight(wrong), "\(wrong)")
        }
    }

    // MARK: The census

    /// The census of the fixture `engine/crates/drift-flow/tests/apps/census/python`,
    /// as `flow.census_poll` says it (cut to what is read here).
    private static func census() throws -> Assertions.Census {
        try decode("""
        {"done": true, "cancelled": false, "files": 13, "read": 13, "tests_left_out": 1, "problems": [],
         "families": [
          {"kind": "cipher", "title": "Encryption", "calls": 4, "uses": 10,
           "ways": [
            {"kind": "wrapper", "function": "seal", "file": "app/security/crypto.py",
             "place": "app/security/crypto.py::seal", "at": \(place(8, 4)), "calls": 1,
             "direct": [{"callee": "Fernet", "rule": "Python cipher", "at": \(place(9, 11)),
                         "text": "return Fernet(KEY).encrypt(data)"}],
             "callers": 6, "unsure": 1,
             "caller_sites": [
              {"file": "app/accounts.py", "function": "register", "at": \(place(6, 26)), "unsure": false},
              {"file": "tools/cli.py", "function": null, "at": \(place(3, 0)), "unsure": true}]},
            {"kind": "wrapper", "function": "encrypt_field", "file": "utils/fields.py",
             "place": "utils/fields.py::encrypt_field", "at": \(place(4, 4)), "calls": 2,
             "direct": [{"callee": "AES.new", "rule": "Python cipher", "at": \(place(5, 13)), "text": ""},
                        {"callee": "AES.new", "rule": "Python cipher", "at": \(place(7, 13)), "text": ""}],
             "callers": 1, "unsure": 0, "caller_sites": []},
            {"kind": "direct", "function": "export_rows", "file": "billing/export.py",
             "place": "billing/export.py::export_rows", "at": \(place(4, 4)), "calls": 1,
             "direct": [{"callee": "Fernet", "rule": "Python cipher", "at": \(place(5, 11)), "text": ""}],
             "callers": 0, "unsure": 0, "caller_sites": []},
            {"kind": "direct", "function": null, "file": "legacy/sync.py", "place": "legacy/sync.py",
             "at": null, "calls": 1,
             "direct": [{"callee": "AES.new", "rule": "Python cipher", "at": \(place(5, 9)), "text": ""}],
             "callers": 0, "unsure": 0, "caller_sites": []}],
           "libraries": ["Python cipher"],
           "callees": [{"callee": "AES.new", "calls": 2}, {"callee": "Fernet", "calls": 2}]},
          {"kind": "vault", "title": "vault", "calls": 1, "uses": 1,
           "ways": [{"kind": "direct", "function": "seal", "file": "app/security/crypto.py",
                     "place": "app/security/crypto.py::seal", "at": \(place(8, 4)), "calls": 1,
                     "direct": [{"callee": "vault.put", "rule": "Vault", "at": \(place(10, 4)), "text": ""}],
                     "callers": 0, "unsure": 0, "caller_sites": []}],
           "libraries": ["Vault"], "callees": [{"callee": "vault.put", "calls": 1}]}
         ]}
        """)
    }

    @Test("The scan lists each family and each way")
    func theCensusListsEachFamilyAndEachWay() throws {
        let census = try Self.census()
        #expect(census.said == "2 families found in 13 files. 1 is done more than one way. 1 test file left out.")
        let cipher = census.families[0]
        #expect(cipher.heading == "Encryption (cipher)")
        #expect(cipher.counts == "4 ways, 10 uses")
        #expect(cipher.called == "AES.new 2, Fernet 2")
        #expect(census.families[1].heading == "vault")
        #expect(census.families[1].counts == "1 way, 1 use")
        let ways = cipher.ways
        #expect(ways[0].title == "app/security/crypto.py::seal")
        #expect(ways[0].detail == "6 callers (1 not sure)  \u{b7}  calls Fernet")
        #expect(ways[1].detail == "1 caller  \u{b7}  calls AES.new x2")
        #expect(ways[2].detail == "direct: nothing calls it  \u{b7}  calls Fernet")
        #expect(ways[3].title == "legacy/sync.py (top level)")
        #expect(ways[3].detail == "direct: at the top of the file  \u{b7}  calls AES.new")
        // Choosing a way goes to its name, or to its first call.
        #expect(ways[0].jump?.file == "app/security/crypto.py" && ways[0].jump?.at.line == 8)
        #expect(ways[3].jump?.file == "legacy/sync.py" && ways[3].jump?.at.line == 5)
        #expect(ways[0].callerSites[0].said == "app/accounts.py:7  in register")
        #expect(ways[0].callerSites[1].said == "tools/cli.py:4  at the top of the file  (not sure)")
        // Not done yet, and nothing found.
        #expect(Assertions.Census(files: 40, read: 12).said == "Counting the ways: 12 of 40 files read...")
        #expect(Assertions.Census(done: true).said.hasPrefix("Scan complete"))
    }

    private static func proposal() throws -> Assertions.Proposal {
        try decode("""
        {"kind": "cipher",
         "requirement": {"name": "One way to encrypt", "from": "", "to": "", "through": null,
           "message": "use app.security.crypto.seal", "calls": "cipher",
           "only_in": ["app/security/crypto.py::seal"], "by": null},
         "mark": {"name": "seal (the one way to encrypt)", "kind": "sanctioned"},
         "edits": [{"op": "put", "as": "mark", "rule": {"name": "seal (the one way to encrypt)"}},
                   {"op": "require", "requirement": {"name": "One way to encrypt"}}],
         "written": "[[require]]\\nname = \\"One way to encrypt\\"\\n",
         "allowed": 1,
         "breaks": [
          {"fingerprint": "1fa52a4e3eedb1bf", "requirement": "One way to encrypt",
           "file": "billing/export.py", "function": "export_rows", "at": \(place(5, 11)),
           "callee": "Fernet", "text": "return Fernet(key).encrypt(rows)",
           "said": "One way to encrypt: use app.security.crypto.seal"},
          {"fingerprint": "fd1c27e87a1da07f", "requirement": "One way to encrypt",
           "file": "legacy/sync.py", "function": null, "at": \(place(5, 9)),
           "callee": "AES.new", "text": "", "said": ""}],
         "already": [], "path": "/f/.drift/flow.toml", "problem": null}
        """)
    }

    @Test("A proposal shows what it writes, and the exceptions it allows")
    func aProposalShowsWhatItWritesAndTheDebt() throws {
        let proposal = try Self.proposal()
        let confirm = proposal.confirm()
        #expect(confirm.heading == "One way to encrypt")
        #expect(confirm.body == "Calls of cipher are made only in app/security/crypto.py::seal. The function is marked as the standard way.")
        #expect(confirm.written == "[[require]]\nname = \"One way to encrypt\"\n")
        #expect(confirm.debt == "2 calls violate it today. They are allowed as exceptions in .drift/accepted.toml, so the commit check blocks only what is new:")
        #expect(confirm.breaks == ["billing/export.py:6  Fernet  in export_rows", "legacy/sync.py:6  AES.new  at the top of the file"])
        #expect(confirm.canWrite)
        #expect(confirm.button == "Write and Allow 2")
        // What flow.accept is handed, after flow.config_edit took the
        // edits.
        #expect(try Self.json(Assertions.AcceptArguments(workspace: 3, breaks: proposal.accepts(), why: Assertions.whyBefore, by: " Ada "))
            == .object([
                "workspace": .number(3), "why": .string("there before the rule"), "by": .string("Ada"),
                "breaks": .array([
                    .object(["fingerprint": .string("1fa52a4e3eedb1bf"), "requirement": .string("One way to encrypt"),
                             "where": .string("billing/export.py:6")]),
                    .object(["fingerprint": .string("fd1c27e87a1da07f"), "requirement": .string("One way to encrypt"),
                             "where": .string("legacy/sync.py:6")]),
                ]),
            ]))
        // Nothing breaks it; it is there already; it cannot be written.
        var clean = proposal
        clean.breaks = []
        clean.mark = nil
        clean.already = ["Ciphers stay put"]
        let cleanConfirm = clean.confirm()
        #expect(cleanConfirm.debt == "Nothing violates it today.")
        #expect(cleanConfirm.button == "Write")
        #expect(cleanConfirm.body.hasSuffix("This folder already has a rule about the same calls: Ciphers stay put."))
        var refused = proposal
        refused.problem = "line 3: the file is not TOML"
        let refusedConfirm = refused.confirm()
        #expect(!refusedConfirm.canWrite)
        #expect(refusedConfirm.body.hasSuffix("It cannot be written: line 3: the file is not TOML"))
    }

    @Test("Who allows is git's name, or the login")
    func whoAccepts() {
        #expect(Assertions.who(gitName: "Ada Lovelace", login: "ada") == "Ada Lovelace")
        #expect(Assertions.who(gitName: "  ", login: "ada") == "ada")
        #expect(Assertions.who(gitName: nil, login: nil) == "someone")
        #expect(Assertions.acceptedSaid(written: 2, waitsForSeal: false) == "2 violations allowed in .drift/accepted.toml")
        #expect(Assertions.acceptedSaid(written: 1, waitsForSeal: true)
            == "1 violation allowed in .drift/accepted.toml. It waits for sign-off: Sign Off in the Flow Console, or drift gate seal")
        #expect(Assertions.acceptedSaid(written: 0, waitsForSeal: true) == "Allowed already: nothing was written")
    }

    // MARK: Make This the Sanctioned Way

    private static func symbol(_ name: String, _ kind: String, _ depth: Int, _ lines: (UInt64, UInt64)) -> OutlineSymbol {
        OutlineSymbol(
            name: name, kind: kind, depth: depth, line: lines.0, column: 4,
            start: TextPosition(line: lines.0, column: 0), end: TextPosition(line: lines.1, column: 0)
        )
    }

    @Test("The standard way is the function the caret is in")
    func theSanctionedWayIsTheFunctionTheCaretIsIn() {
        let symbols = [
            Self.symbol("KEY", "constant", 0, (2, 3)),
            Self.symbol("Vault", "class", 0, (5, 30)),
            Self.symbol("seal", "method", 1, (8, 20)),
            Self.symbol("inner", "function", 2, (10, 12)),
            Self.symbol("open", "method", 1, (22, 30)),
        ]
        func at(_ line: UInt64) -> Assertions.Function? {
            Assertions.function(at: TextPosition(line: line, column: 6), in: symbols)
        }
        let seal = at(8)
        #expect(seal?.name == "Vault.seal" && seal?.last == "seal" && seal?.line == 8)
        #expect(seal?.place(in: "app/security/crypto.py") == "app/security/crypto.py::Vault.seal")
        // In a function written inside it, it is still the outer one.
        #expect(at(11)?.name == "Vault.seal")
        #expect(at(25)?.name == "Vault.open")
        // On a class's own line, or at the top of the file, there is
        // none.
        #expect(at(6) == nil)
        #expect(at(2) == nil)
        #expect(at(40) == nil)
    }

    @Test("A function is offered the families it calls, or words of one's own")
    func aFunctionIsOfferedTheFamiliesItCalls() throws {
        let census = try Self.census()
        let seal = Assertions.Function(name: "seal", last: "seal", line: 8, column: 4)
        #expect(Assertions.sanctions(census, file: "app/security/crypto.py", function: seal) == [
            Assertions.Sanction(kind: "cipher", title: "Encryption (cipher): calls Fernet", place: "app/security/crypto.py::seal"),
            Assertions.Sanction(kind: "vault", title: "vault: calls vault.put", place: "app/security/crypto.py::seal"),
        ])
        // A function that calls no family is offered none.
        let other = Assertions.Function(name: "register", last: "register", line: 3, column: 4)
        #expect(Assertions.sanctions(census, file: "app/accounts.py", function: other).isEmpty)
        // Words of one's own: the mark alone, tied to the definition,
        // and the form to finish. No assertion is guessed.
        #expect(Assertions.kindWord(" Check the  Login! ") == "check-the-login")
        #expect(Assertions.kindWord("--") == "")
        let method = Assertions.Function(name: "Guard.require_login", last: "require_login", line: 14, column: 8)
        let own = try #require(Assertions.ownWords(file: "auth.py", function: method, words: " check the login "))
        #expect(own.kind == "check-the-login")
        #expect(try Self.json(own.edit) == .object([
            "op": .string("put"), "as": .string("mark"),
            "rule": .object([
                "name": .string("require_login (the one way to check the login)"),
                "kind": .string("check-the-login"),
                "symbols": .array([.string("require_login"), .string("*.require_login")]),
                "defined": .object(["file": .string("auth.py"), "line": .number(14)]),
            ]),
        ]))
        #expect(own.draft.kind == .through)
        #expect(own.draft.name == "One way to check the login")
        #expect(own.draft.through == "check-the-login")
        #expect(own.draft.byValue)
        #expect(Assertions.ownWords(file: "auth.py", function: method, words: " ?? ") == nil)
    }

    // MARK: Accepted breaks

    @Test("Allowed violations say who, when, why, and where")
    func acceptedBreaksSayWhoWhenWhyAndWhere() throws {
        let entries = [
            Assertions.AcceptedEntry(
                fingerprint: "gone", requirement: "Logins are checked", by: "Ada", at: "2026-12-01T09:30:00Z",
                why: "search is public", place: "db.py:2"
            ),
            Assertions.AcceptedEntry(
                fingerprint: "fd1c", requirement: "One way to encrypt", by: "Ada", at: "2026-12-09T10:00:00Z",
                why: "there before the assertion", place: "legacy/sync.py:9"
            ),
            Assertions.AcceptedEntry(fingerprint: "bare"),
        ]
        let checked = try Self.checked()
        let rows = Assertions.acceptedRows(entries, checked: checked)
        // What is still broken first; where it is now, not where it was.
        #expect(rows[0].fingerprint == "fd1c")
        #expect(rows[0].title == "legacy/sync.py:6  \u{b7}  One way to encrypt")
        #expect(rows[0].detail == "Ada, 2026-12-09: there before the assertion")
        #expect(rows[0].current == true)
        #expect(rows[0].jump == Assertions.Jump(file: "legacy/sync.py", line: 5, column: 11))
        #expect(rows[1].title == "db.py:2  \u{b7}  Logins are checked")
        #expect(rows[1].detail == "Ada, 2026-12-01: search is public  \u{b7}  no longer violated")
        #expect(rows[1].jump == Assertions.Jump(file: "db.py", line: 1, column: 0))
        #expect(rows[2].title == "Violation bare")
        #expect(rows[2].detail == "Nobody named: no reason given  \u{b7}  no longer violated")
        #expect(rows[2].jump == nil)
        // Before any check nothing is said to be gone.
        let unchecked = Assertions.acceptedRows(entries, checked: nil)
        #expect(unchecked[0].fingerprint == "gone")
        #expect(unchecked[0].current == nil)
        #expect(unchecked[0].detail == "Ada, 2026-12-01: search is public")
    }

    @Test("The folder's allowed exceptions are read from its file as TOML, comments and all")
    func acceptedFileIsRead() throws {
        let read = try Assertions.readAccepted("""
        # Breaks that were there before.

        [[accepted]]
        fingerprint = "fd1c"   # the old sync
        requirement = "One way to encrypt"
        by = "Ada"
        at = 2026-12-09T10:00:00Z   # a TOML date, as the engine writes it
        why = "there before the assertion"
        where = "legacy/sync.py:9"

        [[accepted]]
        fingerprint = 'bare'
        """)
        #expect(read == [
            Assertions.AcceptedEntry(
                fingerprint: "fd1c", requirement: "One way to encrypt", by: "Ada", at: "2026-12-09T10:00:00Z",
                why: "there before the assertion", place: "legacy/sync.py:9"
            ),
            Assertions.AcceptedEntry(fingerprint: "bare"),
        ])
        #expect(try Assertions.readAccepted("") == [])
        #expect(throws: Assertions.Unreadable.self) { try Assertions.readAccepted("[[accepted]]\nby = \"Ada\"\n") }
        #expect(throws: Assertions.Unreadable.self) { try Assertions.readAccepted("[[accepted]]\nfingerprint = \n") }
    }

    // MARK: The gate and the seal

    private static func hook(_ name: String, _ state: String, _ present: Bool) -> String {
        """
        {"name": "\(name)", "state": "\(state)", "program": "/usr/bin/drift-check",
         "program_present": \(present), "if_missing": "block", "chained": false}
        """
    }

    private static func gate(_ text: String) throws -> Assertions.Gate {
        .status(try decode(text))
    }

    @Test("The commit check strip says each state")
    func theGateStripSaysEachState() throws {
        let none = Assertions.Gate.noRepository.strip()
        #expect(none.title == "This folder is not in a git repository")
        #expect(none.install == nil && !none.uninstall && !none.ok)
        #expect(Assertions.Gate.unknown.strip().title == "Reading how the commit check stands")
        #expect(Assertions.Gate.failed("git is not installed").strip().lines == ["git is not installed"])

        let missing = [Self.hook("pre-commit", "missing", false), Self.hook("reference-transaction", "missing", false), Self.hook("pre-push", "missing", false)]
        let not = try Self.gate("""
        {"schema": 1, "ok": false, "in_place": false, "installed": null,
         "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
         "hooks": [\(missing.joined(separator: ","))], "branch": "main", "unchecked": [], "checked_now": [], "ledger": 0}
        """).strip()
        #expect(not.title == "The commit check is off")
        #expect(not.install == "Turn On Commit Check")
        #expect(!not.uninstall && !not.ok)
        #expect(not.lines[0].contains("pre-commit, reference-transaction and pre-push"))

        let good = [Self.hook("pre-commit", "drift", true), Self.hook("reference-transaction", "drift", true), Self.hook("pre-push", "drift", true)]
            .joined(separator: ",")
        let installed = #"{"at": "2026-12-09T10:00:00Z", "drift": "0.1.49", "commit": "abc", "hooks": "/r/.git/hooks"}"#
        let placed = try Self.gate("""
        {"ok": true, "in_place": true, "installed": \(installed),
         "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
         "hooks": [\(good)], "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4}
        """).strip()
        #expect(placed.title == "The commit check is on")
        #expect(placed.lines == [
            "pre-commit, reference-transaction and pre-push are drift's, and their program is there.",
            "Every commit of main made since was checked.",
        ])
        #expect(placed.ok && placed.uninstall && placed.install == nil && !placed.check)

        let round = try Self.gate("""
        {"ok": false, "in_place": true, "installed": \(installed),
         "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
         "hooks": [\(good)], "branch": null,
         "unchecked": [
          {"commit": "3f0c2a9b81d4e6770000", "subject": "skip the login", "checked": null},
          {"commit": "aaaabbbbccccdddd0000", "subject": "more", "checked": 1}],
         "checked_now": [], "ledger": 4}
        """).strip()
        #expect(round.title == "The commit check is on, and 2 commits went around it")
        #expect(round.lines[1] == "Never checked on what is checked out: made around the commit check, or brought in from elsewhere.")
        #expect(round.unchecked == [
            "3f0c2a9b81d4  skip the login",
            "aaaabbbbcccc  more  (checked now: it violates a rule, or its rules are not signed off)",
        ])
        #expect(round.check && !round.ok && round.uninstall)

        let broken = try Self.gate("""
        {"ok": false, "in_place": false, "installed": \(installed),
         "hooks_dir": "/r/hooks", "hooks_path": {"set": "hooks", "away": true},
         "hooks": [\(Self.hook("pre-commit", "drift", false)), \(Self.hook("reference-transaction", "other", false)),
                   \(Self.hook("pre-push", "drift", true))],
         "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4}
        """).strip()
        #expect(broken.title == "The commit check is NOT in place")
        #expect(broken.lines == [
            "pre-commit: its program /usr/bin/drift-check is gone",
            "reference-transaction: there, and not drift's",
            "core.hooksPath points git at /r/hooks, not where the commit check put its hooks: git does not run its hooks.",
            "Commits are not checked until it is put back.",
        ])
        #expect(broken.install == "Put It Back in Place")
        #expect(broken.uninstall)
    }

    @Test("The commit check strip says what the manifests list unrecorded, and what waits for a confirmation")
    func theGateStripSaysNewPackages() throws {
        let good = [Self.hook("pre-commit", "drift", true), Self.hook("reference-transaction", "drift", true), Self.hook("pre-push", "drift", true)]
            .joined(separator: ",")
        let installed = #"{"at": "2026-12-09T10:00:00Z", "drift": "0.1.64", "commit": "abc", "hooks": "/r/.git/hooks"}"#
        func strip(_ packages: String) throws -> Assertions.GateStrip {
            try Self.gate("""
            {"ok": true, "in_place": true, "installed": \(installed),
             "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
             "hooks": [\(good)], "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4\(packages)}
            """).strip()
        }
        let blocking = try strip(#", "unrecorded_dependencies": 2, "new_packages": "block", "unconfirmed_packages": 1"#)
        #expect(blocking.lines == [
            "pre-commit, reference-transaction and pre-push are drift's, and their program is there.",
            "Every commit of main made since was checked.",
            "2 dependencies the manifests list are not recorded in .drift/effects.lock (new packages block: a commit that adds one is refused). Record them: drift capabilities sync, or drift capabilities record NAME --none.",
            "1 package drift read waits for a person to confirm what it does: its calls do not block until one does (drift capabilities review).",
        ])
        let allowed = try strip(#", "unrecorded_dependencies": 1, "new_packages": "allow""#)
        #expect(allowed.lines[2]
            == "1 dependency the manifests list is not recorded in .drift/effects.lock (new packages do not block here: drift gate init holds them). Record them: drift capabilities sync, or drift capabilities record NAME --none.")
        let recorded = try strip(#", "unrecorded_dependencies": 0, "new_packages": "block", "unconfirmed_packages": 0"#)
        #expect(recorded.lines[2] == "New packages block, and every dependency the manifests list is recorded in .drift/effects.lock.")
        #expect(recorded.lines.count == 3)
        // An older drift-check says neither.
        #expect(try strip("").lines.count == 2)
    }

    private static func seal(_ text: String) throws -> Assertions.Seal {
        .status(try decode(text))
    }

    @Test("The sign-off strip says each state, with what is weaker first")
    func theSealStripSaysEachState() throws {
        let none = try Self.seal("""
        {"state": "none", "signer": null, "at": null, "serial": null, "blocks": false, "why": null, "files": [],
         "changes": [], "since": null, "first_use": false, "pinned": false, "how": "drift gate seal --init"}
        """)
        let noneStrip = none.strip()
        #expect(noneStrip.title == "Not signed off")
        #expect(noneStrip.start && !noneStrip.approve && noneStrip.ok)
        #expect(!none.waits)

        let sealed = try Self.seal("""
        {"state": "sealed", "signer": "ada@example.com", "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false,
         "why": null, "files": [], "changes": [], "since": null, "first_use": true, "pinned": false, "how": "drift gate seal"}
        """).strip()
        #expect(sealed.title == "Signed off by ada@example.com at 2026-12-09T10:00:00Z")
        #expect(sealed.ok && !sealed.approve && !sealed.start)
        #expect(sealed.lines[0].text.hasPrefix("The owners were first set here"))

        let stale = try Self.seal("""
        {"state": "stale", "signer": "ada@example.com", "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false,
         "why": ".drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z)",
         "files": [".drift/flow.toml", ".drift/accepted.toml"],
         "changes": [
          {"file": ".drift/flow.toml", "effect": "other", "said": "a comment changed"},
          {"file": ".drift/flow.toml", "effect": "stronger", "said": "requirement \\"One way to encrypt\\" added"},
          {"file": ".drift/accepted.toml", "effect": "weaker",
           "said": "break 1fa5 of \\"One way to encrypt\\" at billing/export.py:6 accepted by Ada: there before the assertion"},
          {"file": ".drift/flow.toml", "effect": "weaker", "said": "requirement \\"Logins are checked\\" taken out"}],
         "since": {"signer": "ada@example.com", "at": "2026-12-09T10:00:00Z"},
         "first_use": false, "pinned": false, "how": "drift gate seal"}
        """)
        #expect(stale.waits)
        let staleStrip = stale.strip()
        #expect(staleStrip.title == "CHANGED SINCE SIGN-OFF")
        #expect(staleStrip.approve && !staleStrip.start && !staleStrip.ok)
        #expect(staleStrip.lines.map { "\($0.weaker ? "!" : " ") \($0.text)" } == [
            "  .drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z).",
            "  What changed since the last sign-off by an owner (ada@example.com, 2026-12-09T10:00:00Z):",
            "! .drift/accepted.toml: break 1fa5 of \"One way to encrypt\" at billing/export.py:6 accepted by Ada: there before the assertion (weaker)",
            "! .drift/flow.toml: requirement \"Logins are checked\" taken out (weaker)",
            "  .drift/flow.toml: a comment changed",
            "  .drift/flow.toml: requirement \"One way to encrypt\" added (stronger)",
            "  2 of these make the commit check weaker.",
            "  This waits for sign-off: until an owner signs it off, the commit check refuses every commit.",
        ])

        let unsealed = try Self.seal(#"{"state": "unsealed", "why": "there is no .drift/seal", "changes": [], "since": null}"#).strip()
        #expect(unsealed.title == "NOT SIGNED OFF YET")
        #expect(unsealed.lines[0].text == "There is no .drift/seal.")
        #expect(unsealed.lines[1].text == "No sign-off by an owner is in the history before this, so all of it is new:")
        #expect(unsealed.lines[2].text == "Nothing in the three files: only the sign-off itself.")
        #expect(try Self.seal(#"{"state": "not_owner", "why": "x"}"#).strip().title == "SIGNED OFF BY NO OWNER")
        let failed = Assertions.Seal.failed("ssh-keygen could not be run").strip()
        #expect(failed.title == "How the sign-off stands could not be read")
        #expect(!failed.approve && !failed.start)
    }

    @Test("A seal that fails says why, and the command to run")
    func aSealThatFailsSaysWhy() {
        #expect(Assertions.sealFailed("ssh-keygen did not sign with the key: incorrect passphrase\n", starting: false)
            == "ssh-keygen did not sign with the key: incorrect passphrase\n\nA window cannot answer a key that asks at a terminal. Run this in a terminal, in the folder:\n\n    drift gate seal")
        #expect(Assertions.sealFailed("no key", starting: true).hasSuffix("    drift gate seal --init"))
    }

    @Test("Taking a violation back says whether it waits for sign-off")
    func takingABreakBack() {
        #expect(Assertions.unacceptedSaid(removed: ["abc"], waitsForSeal: false) == "The violation is no longer allowed: the commit check blocks it again")
        #expect(Assertions.unacceptedSaid(removed: ["abc"], waitsForSeal: true) == "The violation is no longer allowed. This waits for sign-off")
        #expect(Assertions.unacceptedSaid(removed: [], waitsForSeal: true) == "It was not an allowed exception: nothing was removed")
    }

    // MARK: The program the gate's hooks run, on a Mac

    @Test("Install names the drift command a person installed, so that the hooks outlive an update; else the app's own")
    func theGatesProgramOutlivesUpdates() {
        let app = "/Applications/drift.app"
        let helper = "\(app)/Contents/Helpers/drift-check"
        let launcher = "\(app)/Contents/Resources/drift"
        func found(_ files: [String: String]) -> Assertions.GateProgram {
            Assertions.gateProgram(
                app: app, home: "/Users/ada", searchPath: "/opt/homebrew/bin:/usr/bin",
                resolve: { files[$0] }
            )
        }
        // make install's launcher, which finds whichever drift is
        // installed when a hook runs.
        let installed = found(["/Users/ada/.local/bin/drift": "/Users/ada/.local/bin/drift", helper: helper])
        #expect(installed == Assertions.GateProgram(path: "/Users/ada/.local/bin/drift", said: nil))
        // Homebrew's, a link into the app: it moves with each update of
        // the cask.
        let brewed = found(["/opt/homebrew/bin/drift": launcher, helper: helper])
        #expect(brewed == Assertions.GateProgram(path: "/opt/homebrew/bin/drift", said: nil))
        // A drift on the path that is not drift's launcher is not one.
        let other = found(["/opt/homebrew/bin/drift": "/opt/homebrew/Cellar/drift-ci/1.0/bin/drift", helper: helper])
        #expect(other.path == helper)
        // With no launcher, the app's own program, said: it stays while
        // the app is where it is, and is updated in place.
        #expect(other.said == "The commit check's hooks run \(helper): they keep working as drift updates itself, and stop if the app is moved or deleted. Install the drift command (make install, or Homebrew) and turn the commit check on again to have them run that.")
        // A launcher from before the gate opens files and nothing else: a
        // hook that ran it would refuse every commit. The app's own is
        // named, and why.
        let old = Assertions.gateProgram(
            app: app, home: "/Users/ada", searchPath: nil,
            resolve: { ["/Users/ada/.local/bin/drift": "/Users/ada/.local/bin/drift", helper: helper][$0] },
            runsGate: { $0 != "/Users/ada/.local/bin/drift" }
        )
        #expect(old.path == helper)
        #expect(old.said?.contains("/Users/ada/.local/bin/drift is too old to run the commit check") == true)
        // Homebrew's stands where the one before it is too old.
        let next = Assertions.gateProgram(
            app: app, home: "/Users/ada", searchPath: "/opt/homebrew/bin",
            resolve: { ["/Users/ada/.local/bin/drift": "/Users/ada/.local/bin/drift", "/opt/homebrew/bin/drift": launcher, helper: helper][$0] },
            runsGate: { $0 != "/Users/ada/.local/bin/drift" }
        )
        #expect(next == Assertions.GateProgram(path: "/opt/homebrew/bin/drift", said: nil))
        // Nothing at all.
        let none = Assertions.gateProgram(app: app, home: "/Users/ada", searchPath: nil, resolve: { _ in nil })
        #expect(none.path == nil)
        #expect(none.said == Assertions.noGateProgram)
    }

    // MARK: Through drift-check, and the engine

    @Test("The commit check's program is read by its exit and its JSON: no repository, failed, or as it stands")
    func gateAndSealAreReadFromTheProgram() throws {
        let none = Assertions.Ran(
            exit: 2, out: #"{"schema": 1, "drift": "0.1.51", "repository": null, "problem": "no checkout", "ok": false, "in_place": false, "installed": null, "hooks": [], "unchecked": [], "exit": 2}"#,
            err: ""
        )
        #expect(Assertions.gate(none) == .noRepository)
        #expect(Assertions.gate(Assertions.Ran(exit: 2, out: "", err: "git is not installed\n")) == .failed("git is not installed"))
        let placed = Assertions.gate(Assertions.Ran(exit: 1, out: #"{"ok": false, "in_place": false, "installed": null, "repository": "/r"}"#, err: ""))
        #expect(placed.strip().title == "The commit check is off")
        #expect(Assertions.seal(Assertions.Ran(exit: 2, out: "", err: "ssh-keygen could not be run")) == .failed("ssh-keygen could not be run"))
        #expect(Assertions.seal(Assertions.Ran(exit: 1, out: #"{"state": "stale"}"#, err: "")).waits)
    }

    @Test("Signing off from the window says who signed off, what to commit, a plain key, or what to run instead")
    func sealingSays() throws {
        let after = try Self.seal(#"{"state": "sealed", "signer": "ada@example.com", "at": "2026-12-09T10:00:00Z", "serial": 4}"#)
        #expect(Assertions.sealed(Assertions.Ran(exit: 0, out: "drift gate seal: signed off\n", err: ""), starting: false, after: after, owners: false)
            == .done(said: "Signed off by ada@example.com (number 4). Commit .drift/seal with the change it signs off", warning: nil))
        #expect(Assertions.sealed(
            Assertions.Ran(exit: 0, out: "", err: "drift gate seal: warning: the key has no passphrase\n"), starting: true, after: after, owners: true
        ) == .done(
            said: "Signed off by ada@example.com (number 4). Commit .drift/seal and .drift/owners with the change it signs off",
            warning: "the key has no passphrase"
        ))
        #expect(Assertions.sealed(
            Assertions.Ran(exit: 0, out: "drift gate seal: already sealed by ada@example.com (2026-12-09T10:00:00Z); nothing changed since.\n", err: ""),
            starting: false, after: after, owners: false
        ) == .done(said: "Already signed off by ada@example.com (2026-12-09T10:00:00Z): nothing changed since", warning: nil))
        #expect(Assertions.sealed(Assertions.Ran(exit: 2, out: "", err: "incorrect passphrase"), starting: true, after: after, owners: false)
            == .failed(heading: "Signing off was not started", body: Assertions.sealFailed("incorrect passphrase", starting: true)))
        let round = Assertions.checkedRound(Assertions.Ran(exit: 1, out: """
        {"ok": false, "in_place": true, "installed": {}, "unchecked": [
          {"commit": "3f0c2a9b81d4e6770000", "subject": "skip the login", "checked": 1, "said": "Logins are checked: broken at db.py:2"},
          {"commit": "aaaabbbbccccdddd0000", "subject": "fine", "checked": 0}]}
        """, err: ""))
        #expect(round?.said == "1 of the commits that went around the commit check do not pass")
        #expect(round?.failing == ["Commit 3f0c2a9b81d4  skip the login\nLogins are checked: broken at db.py:2"])
        #expect(Assertions.checkedRound(Assertions.Ran(exit: 0, out: #"{"unchecked": []}"#, err: ""))?.said
            == "Every commit that went around the commit check passes, and is entered")
    }

    @Test("A scan, a way made the standard way, its exceptions allowed and taken back, through the engine")
    func adoptingThroughTheEngine() throws {
        let crypto = "from cryptography.fernet import Fernet\n\nKEY = b'k'\n\n\ndef seal(data):\n    return Fernet(KEY).encrypt(data)\n"
        let export = "from cryptography.fernet import Fernet\n\n\ndef export_rows(key, rows):\n    return Fernet(key).encrypt(rows)\n"
        let folder = try ScratchFolder(["app/crypto.py": crypto, "billing/export.py": export])
        let workspace = try Workspace.open(path: folder.path, in: Packs.session())
        try workspace.finishIndexing()
        let census = try workspace.startCensus()
        try workspace.waitForCensus(census)
        let found = try workspace.pollCensus(census)
        #expect(found.done)
        let cipher = try #require(found.families.first { $0.kind == "cipher" })
        #expect(cipher.heading == "Encryption (cipher)")
        let seal = try #require(cipher.ways.first { $0.function == "seal" })
        let proposal = try workspace.propose(census: census, kind: "cipher", places: [seal.place])
        #expect(proposal.breaks.map(\.file) == ["billing/export.py"])
        #expect(proposal.confirm().button == "Write and Allow 1")
        try workspace.editFlowConfig(proposal.edits.map(FlowConfig.Edit.raw))
        #expect(try workspace.flowConfig().requirements.first?.kind == .onlyHere)
        let accepted = try workspace.accept(proposal.accepts(), why: Assertions.whyBefore, by: "Ada")
        #expect(accepted.written == 1 && !accepted.waitsForSeal)
        let text = try String(contentsOf: folder.url.appendingPathComponent(".drift/accepted.toml"), encoding: .utf8)
        let entries = try Assertions.readAccepted(text)
        #expect(entries.map(\.fingerprint) == proposal.breaks.map(\.fingerprint))
        #expect(entries.first?.by == "Ada")
        #expect(entries.first?.at.map { Assertions.day($0).count } == 10)
        let removed = try workspace.unaccept(entries.map(\.fingerprint))
        #expect(removed.removed == entries.map(\.fingerprint))
        #expect(Assertions.unacceptedSaid(removed: removed.removed ?? [], waitsForSeal: removed.waitsForSeal)
            == "The violation is no longer allowed: the commit check blocks it again")
        withExtendedLifetime(folder) {}
    }

    // MARK: The page

    @Test("The top of the page says how the rules stand, all together")
    func theSummarySaysHowTheAssertionsStand() throws {
        let config = try Self.config()
        let checked = try Self.checked()
        let none = Assertions.summary([], checked: checked)
        #expect(none.tone == .info && none.title == "No rules yet")
        #expect(Assertions.summary(config.requirements, checked: nil) == Assertions.Stand(tone: .unknown, title: "2 rules, not checked yet"))
        let broken = Assertions.summary(config.requirements, checked: checked)
        #expect(broken.tone == .attention)
        #expect(broken.title == "1 of 2 rules violated, in 2 places")
        #expect(Assertions.summary([config.requirements[0]], checked: checked) == Assertions.Stand(tone: .good, title: "The rule holds"))
        let every = try Self.requirement(#"{"name": "Every write is encrypted", "to": "datastore"}"#)
        let holding = Assertions.summary([config.requirements[0], every], checked: checked)
        #expect(holding.tone == .good && holding.title == "All 2 rules hold")
        #expect(holding.detail == "1 not sure, which never blocks")
    }

    @Test("The page has three parts, each tab with how many it lists")
    func thePageHasThreeParts() {
        #expect(Assertions.Pane.allCases.map(\.title) == ["Rules", "Allowed Exceptions", "Standardize"])
        #expect(Assertions.Pane.accepted.tab(3) == "Allowed Exceptions (3)")
        #expect(Assertions.Pane.accepted.tab(0) == "Allowed Exceptions")
        #expect(Assertions.Pane.ways.tab(nil) == "Standardize")
    }

    @Test("A row opens by itself only when there is something to do about it")
    func aRowOpensOnlyWhenThereIsSomethingToDo() throws {
        let config = try Self.config()
        let checked = try Self.checked()
        #expect(Assertions.opensAtFirst(Assertions.standing(config.requirements[1], checked: checked)))
        #expect(!Assertions.opensAtFirst(Assertions.standing(config.requirements[0], checked: checked)))
        #expect(!Assertions.opensAtFirst(Assertions.standing(config.requirements[0], checked: nil)))
    }

    @Test("A form nobody typed in says what is still needed on one quiet line")
    func aFormSaysWhatIsStillNeeded() {
        #expect(Assertions.stillNeeded([]) == "")
        #expect(Assertions.stillNeeded(["Give it a name", "Choose the mark"]) == "Still needed: Give it a name  \u{b7}  Choose the mark")
    }

    @Test("Each strip has one sentence to show with its title, a mark, and the rest as details")
    func eachStripHasASummary() throws {
        let none = Assertions.Gate.noRepository.strip()
        #expect(none.tone == .info && none.summary == none.lines[0] && none.details.isEmpty)
        #expect(Assertions.Gate.unknown.strip().tone == .unknown)
        #expect(Assertions.Gate.failed("git is not installed").strip().tone == .attention)
        let good = [Self.hook("pre-commit", "drift", true), Self.hook("reference-transaction", "drift", true), Self.hook("pre-push", "drift", true)]
            .joined(separator: ",")
        let installed = try Self.gate("""
        {"schema": 1, "ok": true, "in_place": true,
         "installed": {"at": "2026-12-09T10:00:00Z", "drift": "0.1.49", "commit": "abc", "hooks": "/r/.git/hooks"},
         "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
         "hooks": [\(good)], "branch": "main", "unchecked": [], "checked_now": [], "ledger": 3,
         "unrecorded_dependencies": 19, "new_packages": "allow"}
        """).strip()
        #expect(installed.tone == .good)
        #expect(installed.summary == "Every commit of main made since was checked.")
        #expect(installed.notices.count == 1 && installed.notices[0].hasPrefix("19 dependencies the manifests list are not recorded"))
        #expect(installed.details == ["pre-commit, reference-transaction and pre-push are drift's, and their program is there."])

        let unsealed = try Self.seal(#"{"state": "none", "changes": []}"#).strip()
        #expect(unsealed.tone == .info && unsealed.summary == unsealed.lines[0].text && unsealed.details.isEmpty)
        let stale = try Self.seal(#"{"state": "stale", "why": "flow.toml changed", "changes": [{"file": "flow.toml", "effect": "weaker", "said": "an assertion was removed"}], "since": null}"#).strip()
        #expect(stale.tone == .attention)
        #expect(stale.summary == "This waits for sign-off: until an owner signs it off, the commit check refuses every commit.")
        #expect(stale.details.count == stale.lines.count - 1 && stale.details.contains { $0.weaker })
    }

    @Test("The button that opens a row says how many violations are under it")
    func whatIsUnderARow() {
        #expect(Assertions.underSaid(0) == "More")
        #expect(Assertions.underSaid(1) == "1 violation")
        #expect(Assertions.underSaid(12) == "12 violations")
    }

    @Test("A family whose way is chosen says so, and which way; one with none chosen offers each")
    func aChosenWayIsNotOfferedAgain() throws {
        let family = try #require(try Self.census().families.first { $0.kind == "cipher" })
        let seal = try #require(family.ways.first { $0.function == "seal" })
        let other = try #require(family.ways.first { $0.function != "seal" })
        #expect(Assertions.chosen(family, requirements: []) == nil)
        // An assertion about something else chooses nothing here.
        let elsewhere = FlowConfig.Requirement(name: "One way to hash", from: "", to: "", calls: "hash", onlyIn: [seal.place])
        #expect(Assertions.chosen(family, requirements: [elsewhere]) == nil)
        let one = FlowConfig.Requirement(name: "One way to encrypt", from: "", to: "", calls: "cipher", onlyIn: [seal.place])
        let chosen = try #require(Assertions.chosen(family, requirements: [elsewhere, one]))
        #expect(chosen.requirement == "One way to encrypt" && !chosen.byCapability)
        #expect(chosen.isChosen(seal) && !chosen.isChosen(other))
        #expect(chosen.said.hasPrefix("The standard way is chosen: only in app/security/crypto.py::seal (One way to encrypt)."))
        // Held as the capability it is read as: chosen too, and changed there.
        var read = family
        read.capability = "encryption"
        let over = FlowConfig.Requirement(name: "one way to encrypt", from: "", to: "", onlyIn: [seal.place], capability: "encryption")
        let held = try #require(Assertions.chosen(read, requirements: [over]))
        #expect(held.byCapability && held.isChosen(seal))
        #expect(Assertions.chosen(family, requirements: [over]) == nil)
    }

    @Test("A family whose standard is chosen leaves the list of what to choose: it is listed after, and not counted")
    func aFamilyAlreadyStandardizedIsListedLast() throws {
        let families = try Self.census().families
        let at = try #require(families.firstIndex { $0.kind == "cipher" })
        let seal = try #require(families[at].ways.first { $0.function == "seal" })
        let none = Assertions.listed(families, requirements: [])
        #expect(none.map(\.number) == Array(families.indices) && none.allSatisfy { $0.chosen == nil })
        #expect(Assertions.toChoose(families, requirements: []) == families.count)
        let one = FlowConfig.Requirement(name: "One way to encrypt", from: "", to: "", calls: "cipher", onlyIn: [seal.place])
        let listed = Assertions.listed(families, requirements: [one])
        // The rest keep their order and their numbers; the one chosen is last.
        #expect(listed.map(\.number) == families.indices.filter { $0 != at } + [at])
        #expect(listed.last?.chosen?.requirement == "One way to encrypt")
        #expect(listed.dropLast().allSatisfy { $0.chosen == nil })
        #expect(Assertions.toChoose(families, requirements: [one]) == families.count - 1)
        #expect(Assertions.alreadyStandardized(1) == "Already standardized (1)")
    }
}
