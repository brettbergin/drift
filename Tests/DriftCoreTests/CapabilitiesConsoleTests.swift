import Foundation
import Testing
@testable import DriftCore

/// What the Flow Console's Capabilities section and the editor's two
/// commands say: the same tests as drift for Linux's
/// (`linux/crates/drift-shell/src/capabilities/tests.rs` and
/// `lookalikes/tests.rs`), held to the engine's answers as they are
/// written (docs/commands.md), so that both shells say the same.
@Suite("Capabilities console")
struct CapabilitiesConsoleTests {
    private static func decode<T: Decodable>(_ text: String, as _: T.Type = T.self) throws -> T {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(T.self, from: Data(text.utf8))
    }

    /// An answer as the engine's session reads it: keys as they are.
    private static func value(_ text: String) throws -> JSONValue {
        try JSONDecoder().decode(JSONValue.self, from: Data(text.utf8))
    }

    private static func place(_ line: Int, _ column: Int, _ end: Int) -> String {
        "{\"line\": \(line), \"column\": \(column), \"end_line\": \(line), \"end_column\": \(end)}"
    }

    // MARK: A small shop that calls out over HTTP two ways

    private static func site(_ line: Int, _ text: String, holds: Bool) -> String {
        """
        {"effect": "net.http", "module": "fakehttp", "name": "get", "at": \(place(line, 11, 23)),
         "text": "\(text)", "indent": 4, "call": true, "native": false, "sure": true,
         "origin": "read", "certain": \(holds), "holds": \(holds),
         "package": {"name": "fakehttp", "version": "1.2.3", "how": "read"}}
        """
    }

    private static func way(_ function: String, _ file: String, _ via: String, _ from: String, sure: Bool, callers: Int) -> String {
        """
        {"kind": "\(callers > 0 ? "wrapper" : "direct")", "function": "\(function)", "file": "\(file)",
         "place": "\(file)::\(function)", "at": \(place(5, 4, 11)),
         "via": "\(via)", "language": "python", "from": "\(from)", "effects": ["net.http"],
         "sites": 2, "sure_sites": \(sure ? 2 : 0), "sure": \(sure),
         "shown": [\(site(7, "return fakehttp.post(url, body)", holds: sure)), \(site(8, "return fakehttp.get(url)", holds: sure))],
         "callers": \(callers), "unsure_callers": \(callers > 1 ? 1 : 0), "caller_files": \(min(callers, 2)),
         "users": \(callers + 1), "unsure_users": 0, "user_files": 2, "sanctioned": false, "pointed": false}
        """
    }

    private static func capability(_ name: String, _ title: String, quiet: Bool, more: Int, groups: String) -> String {
        """
        {"name": "\(name)", "title": "\(title)", "does": "call out over HTTP",
         "effects": ["net.http"], "except": [], "quiet": \(quiet), "folder": false,
         "ways_total": 3, "ways_sure": 2, "vias": 2, "files": 2, "sanctioned": [],
         "sanctioned_missing": [], "offset": 0, "more": \(more), "groups": \(groups)}
        """
    }

    private static func census() throws -> CapabilitiesConsole.Census {
        let request = way("request", "shop/net/client.py", "fakehttp", "package", sure: true, callers: 3)
        let push = way("push_invoice", "shop/billing/sync.py", "urllib", "runtime", sure: false, callers: 0)
        let groups = """
        [{"via": "fakehttp", "language": "python", "from": "package", "version": "1.2.3", "total": 1, "ways": [\(request)]},
         {"via": "urllib", "language": "python", "from": "runtime", "total": 2, "ways": [\(push)]}]
        """
        let http = capability("http", "HTTP calls", quiet: false, more: 1, groups: groups)
        var census: CapabilitiesConsole.Census = try decode("""
        {"done": true, "cancelled": false, "phase": "done", "files": 8, "read": 8,
         "tests_left_out": 2, "problems": [], "total": 3,
         "capabilities": [
          \(http),
          \(capability("logging", "Logging and output", quiet: true, more: 0, groups: "[]")),
          \(capability("config", "Configuration and secrets", quiet: false, more: 0, groups: "[]")),
          \(capability("clock", "Clock", quiet: true, more: 0, groups: "[]"))
         ]}
        """)
        census.firstPages()
        return census
    }

    private static func config(requirements: String) throws -> FlowConfig {
        try decode("""
        {"path": "/f/.drift/flow.toml", "exists": true, "version": "aa", "problem": null,
         "disable": [], "tests": false, "servers": false,
         "look": {"depth": 8, "returns": 1, "each": 3, "limit": 500}, "look_set": {},
         "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
         "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
         "rules": [], "requirements": \(requirements),
         "capabilities": [
          {"name": "http", "title": "HTTP calls", "does": "call out over HTTP",
           "effects": ["net.http"], "except": [], "quiet": false, "functions": [],
           "sanctioned": [], "folder": false, "weight": 100},
          {"name": "network", "title": "Other network", "does": "open a connection",
           "effects": ["net"], "except": ["net.http"], "quiet": false, "functions": [],
           "sanctioned": [], "folder": false, "weight": 90},
          {"name": "config", "title": "Configuration and secrets", "does": "read configuration",
           "effects": ["env"], "except": ["env.write"], "quiet": false, "functions": [],
           "sanctioned": [], "folder": false, "weight": 50}
         ],
         "reviews": {"fine": 0, "fix": 0, "problem": null},
         "reviews_path": "/f/.drift/flow-reviews.toml", "problems": []}
        """)
    }

    // MARK: The census

    @Test("The scan is said in the engine's order, with the quiet ones folded")
    func theCensusIsSaidInTheEnginesOrder() throws {
        let census = try Self.census()
        #expect(census.loud.map(\.name) == ["http", "config"])
        #expect(census.quiet.map(\.name) == ["logging", "clock"])
        #expect(census.quietSaid == "Everywhere by nature: Logging and output, Clock")
        #expect(census.said == "2 capabilities done in 8 files. 2 are done more than one way. 2 test files left out.")
        let http = try #require(census.capability("http"))
        #expect(http.heading == "HTTP calls: 3 ways in 2 files")
        #expect(http.counts == "2 sure, 1 not sure  \u{b7}  through 2 things")
    }

    @Test("A scan under way says what it is doing")
    func aCensusUnderWaySaysWhatItIsDoing() {
        var census = CapabilitiesConsole.Census(phase: "reading", files: 120, read: 40)
        #expect(census.working)
        #expect(census.said == "Reading the folder: 40 of 120 files read...")
        census.phase = "packages"
        #expect(census.said == "Reading the packages the folder imports...")
        census.phase = "counting"
        census.read = 120
        #expect(census.said.hasPrefix("Counting the ways: 120 files read"))
        census.cancelled = true
        #expect(census.said == "The scan was stopped.")
    }

    @Test("Groups say what their ways go through")
    func groupsSayWhatTheirWaysGoThrough() throws {
        let census = try Self.census()
        let http = try #require(census.capability("http"))
        #expect(http.groups[0].heading == "through fakehttp 1.2.3 (a package): 1 way")
        #expect(http.groups[1].heading == "through urllib (python's runtime): 2 ways")
        let own = CapabilitiesConsole.Group(language: "python", from: "own", total: 1)
        #expect(own.heading == "python's own names: 1 way")
    }

    @Test("A way says where it is, who calls it, and whether drift is sure")
    func aWaySaysWhereItIs() throws {
        let census = try Self.census()
        let http = try #require(census.capability("http"))
        let request = http.groups[0].ways[0]
        #expect(request.name == "request")
        #expect(request.detail
            == "shop/net/client.py:6  \u{b7}  wrapper  \u{b7}  3 callers in 2 files (2 sure, 1 not)  \u{b7}  reached from 4 places in 2 files")
        #expect(request.notSureSaid == nil)
        let lines = request.siteLines
        #expect(lines.sites[1].line == "9: return fakehttp.get(url)")
        #expect(lines.more == nil)
        let push = http.groups[1].ways[0]
        #expect(push.kindSaid == "direct")
        #expect(push.callersSaid == "no callers")
        #expect(push.notSure)
        #expect(push.notSureSaid?.hasPrefix("Not sure: no site of it holds") == true)
        #expect(push.shown[0].line == "8: return fakehttp.post(url, body)   (not sure)")
        let top: CapabilitiesConsole.Way = try Self.decode(#"{"file": "shop/boot.py", "at": null}"#)
        #expect(top.name == "top of shop/boot.py")
        #expect(top.at == nil)
    }

    @Test("A way's line under its name is short; its detail says it in full")
    func aWaysSummaryIsShort() throws {
        let census = try Self.census()
        let http = try #require(census.capability("http"))
        let request = http.groups[0].ways[0]
        #expect(request.summary == "shop/net/client.py:6  \u{b7}  wrapper  \u{b7}  3 callers  \u{b7}  reached from 4 places")
        let push = http.groups[1].ways[0]
        #expect(push.summary == "shop/billing/sync.py:6  \u{b7}  direct  \u{b7}  no callers  \u{b7}  reached from 1 place  \u{b7}  not sure")
        var standard = request
        standard.sanctioned = true
        #expect(standard.summary.hasPrefix("the standard way  \u{b7}  shop/net/client.py:6"))
    }

    @Test("A capability's heading line is short: how sure, through what, and whether it is enforced")
    func aCapabilitysSummaryIsShort() throws {
        let census = try Self.census()
        let http = try #require(census.capability("http"))
        #expect(http.summary == "2 sure, 1 not sure  \u{b7}  through 2 things")
        var allSure = http
        allSure.waysSure = allSure.waysTotal
        #expect(allSure.summary == "3 sure  \u{b7}  through 2 things")
        #expect(CapabilitiesConsole.enforcedSaid(nil) == "Not enforced")
    }

    @Test("Choosing a way is said short on its button, in full in its tooltip")
    func choosingAWayIsSaidShort() {
        #expect(CapabilitiesConsole.chooseLabel(held: false) == "Make Standard")
        #expect(CapabilitiesConsole.chooseLabel(held: true) == "Also Allow Here")
        #expect(CapabilitiesConsole.chooseTip(does: "hash", held: false)
            == "Make this the standard way to hash: what is there today is allowed as an exception, and the commit check refuses only a new way")
        #expect(CapabilitiesConsole.chooseTip(does: "hash", held: true)
            == "Make this one of the places the standard way to hash may be done too")
    }

    @Test("Ways come a page at a time, and each knows its page")
    func waysComeAPageAtATime() throws {
        var census = try Self.census()
        let http = try #require(census.capability("http"))
        #expect(http.shown == 2)
        let more = try #require(http.moreSaid)
        #expect(more.label == "Show 1 More")
        #expect(more.said == "1 more, less spread")
        #expect(http.nextPage(census: 7) == CapabilitiesConsole.PollArguments(capabilities: 7, capability: "http", offset: 2, limit: 50))
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = .sortedKeys
        let asked = String(decoding: try encoder.encode(http.nextPage(census: 7)), as: UTF8.self)
        #expect(asked == #"{"capabilities":7,"capability":"http","limit":50,"offset":2}"#)
        #expect(http.ways.allSatisfy { $0.page == CapabilitiesConsole.Page(offset: 0, limit: 2) })
        // The engine's next page: one more way through urllib, and one
        // through a group not seen yet.
        let ledgerWay = Self.way("ledger_status", "shop/billing/sync.py", "urllib", "runtime", sure: true, callers: 0)
        let ping = Self.way("ping", "shop/ping.py", "", "own", sure: true, callers: 0)
        let groups = """
        [{"via": "urllib", "language": "python", "from": "runtime", "total": 2, "ways": [\(ledgerWay)]},
         {"via": "", "language": "python", "from": "own", "total": 1, "ways": [\(ping)]}]
        """
        let next = Self.capability("http", "HTTP calls", quiet: false, more: 0, groups: groups)
        let page: CapabilitiesConsole.Census = try Self.decode("{\"done\": true, \"capabilities\": [\(next)]}")
        census.mergePage(page)
        let merged = try #require(census.capability("http"))
        #expect(merged.shown == 4)
        #expect(merged.moreSaid == nil)
        #expect(merged.groups.count == 3)
        #expect(merged.groups[1].ways.count == 2)
        let ledger = try #require(merged.way("shop/billing/sync.py::ledger_status|runtime|python|urllib"))
        #expect(ledger.page == CapabilitiesConsole.Page(offset: 2, limit: 2))
        #expect(merged.groups[0].ways[0].page == CapabilitiesConsole.Page(offset: 0, limit: 2))
    }

    @Test("A scan reads an engine with look-alikes and one without")
    func aCensusToleratesLookalikes() throws {
        let census = try Self.census()
        let http = try #require(census.capability("http"))
        #expect(http.lookalikes.isEmpty)
        let with: CapabilitiesConsole.Capability = try Self.decode("""
        {"name": "http", "lookalikes": [{"place": "shop/old.py::fetch", "matched": ["body"]}]}
        """)
        #expect(with.lookalikes.count == 1)
    }

    // MARK: Held, chosen, let go of

    @Test("A capability is held by a rule over it, and says its exceptions")
    func aCapabilityIsHeldByARequirement() throws {
        let config = try Self.config(requirements: """
        [{"name": "one way to read configuration", "from": "", "to": "", "calls": null,
          "only_in": ["shop/settings.py::setting"], "unknown": [], "capability": "config",
          "no_unrecorded": false},
         {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
          "only_in": [], "unknown": []}]
        """)
        #expect(CapabilitiesConsole.sideCount(config) == "1 enforced")
        #expect(FlowConsole.count(of: .capabilities, in: config) == "1 enforced")
        #expect(CapabilitiesConsole.held("http", config: config, checked: nil) == nil)
        let unchecked = try #require(CapabilitiesConsole.held("config", config: config, checked: nil))
        #expect(unchecked.said == "Enforced: only in shop/settings.py::setting. Not checked yet")
        let checked: ArchRules.Progress = try Self.decode("""
        {"done": true, "cancelled": false, "files": 1, "read": 1, "truncated": false, "problems": [],
         "requirements": [{"name": "one way to read configuration", "only_in": ["shop/settings.py::setting"],
                           "broken": 1, "uncertain": 2, "accepted": 3, "capability": "config"}],
         "broken": []}
        """)
        let held = try #require(CapabilitiesConsole.held("config", config: config, checked: checked))
        #expect(held.said == "Enforced: only in shop/settings.py::setting. 3 allowed as exceptions, 1 violated, 2 not sure")
        #expect(CapabilitiesConsole.enforcedSaid(unchecked) == "Enforced")
        #expect(CapabilitiesConsole.enforcedSaid(held) == "Enforced, 1 violated")
        #expect(config.requirements[0].sentence == "Calls that carry config are made only in shop/settings.py::setting")
        #expect(checked.requirements[0].said == "Calls that carry config are made only in shop/settings.py::setting")
        #expect(ArchRules.standing(of: "one way to read configuration", in: checked) == "1 call violates it")
        let none = try Self.config(requirements: "[]")
        #expect(CapabilitiesConsole.sideCount(none) == nil)
        #expect(none.capabilities?.count == 3)
    }

    @Test("Review legacy callers before writing a standard")
    func reviewLegacyCallers() throws {
        let proposal: CapabilitiesConsole.Proposal = try Self.decode("""
        {"capability":"config",
         "legacy":[{"helper":"old.py::read","callers":["jobs.py:4"],"ambiguous":["maybe.py:7"]}]}
        """)
        #expect(proposal.confirm().body.contains("Block new calls"))
    }

    private static func proposal() throws -> CapabilitiesConsole.Proposal {
        try decode("""
        {"capability": "http", "title": "HTTP calls",
         "requirement": {"name": "one way to call out over HTTP", "capability": "http",
                         "only_in": ["shop/net/client.py::request"],
                         "message": "Call out over HTTP with shop.net.client.request"},
         "edits": [],
         "written": "[[require]]\\nname = \\"one way to call out over HTTP\\"\\n",
         "path": "/f/.drift/flow.toml", "allowed": 2,
         "blocking": [
          {"fingerprint": "a", "requirement": "one way to call out over HTTP",
           "file": "shop/billing/sync.py", "function": "push_invoice",
           "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 16},
           "text": "with urlopen(url) as answer:", "said": "", "where": "shop/billing/sync.py:10",
           "callee": "urlopen", "door": "urllib.request.urlopen",
           "why": "urllib.request.urlopen reaches net.http (a door of the runtime)",
           "holds": true, "origin": "table"},
          {"fingerprint": "b", "file": "shop/billing/sync.py", "function": null,
           "at": {"line": 14, "column": 11}, "callee": "urlopen"}
         ],
         "not_sure": [{"fingerprint": "c", "file": "shop/jobs.py", "function": "poll",
                       "at": {"line": 3, "column": 4}, "callee": "conn.request"}],
         "files": [{"file": "shop/billing/sync.py", "blocking": 2, "not_sure": 0},
                   {"file": "shop/jobs.py", "blocking": 0, "not_sure": 1}],
         "lock": [{"package": "fakehttp", "version": "1.2.3", "names": ["fakehttp.post", "fakehttp.get"]}],
         "lock_changes": ["fakehttp 1.2.3 is added (read), with 2 of its names"],
         "already": null, "problems": []}
        """)
    }

    @Test("Choosing says what it writes, and splits what violates it into exceptions and not sure")
    func choosingSaysWhatItWrites() throws {
        let proposal = try Self.proposal()
        let confirm = proposal.confirm()
        #expect(confirm.heading == "one way to call out over HTTP")
        #expect(confirm.body
            == "Calls that carry http are made only in shop/net/client.py::request (HTTP calls). Elsewhere it says: Call out over HTTP with shop.net.client.request. 2 calls are inside the places.")
        #expect(confirm.written.hasPrefix("[[require]]"))
        #expect(confirm.blocking
            == "Will be allowed as exceptions: 2 calls violate it today that would block. Each is written to .drift/accepted.toml, so the commit check blocks only what is new.")
        #expect(confirm.notSure
            == "Said, not blocking: 1 call drift is not sure of. It is allowed too, so a lock written later does not make it new.")
        #expect(confirm.files == ["shop/billing/sync.py: 2 blocking", "shop/jobs.py: 0 blocking, 1 not sure"])
        #expect(confirm.lock == ["fakehttp 1.2.3: fakehttp.post, fakehttp.get"])
        #expect(confirm.button == "Write and Allow 3")
        #expect(proposal.blocking[0].line == "shop/billing/sync.py:10  urlopen  in push_invoice")
        #expect(proposal.blocking[1].line == "shop/billing/sync.py:15  urlopen  at the top of the file")
        #expect(confirm.breaks.map(\.line) == [
            "shop/billing/sync.py:10  urlopen  in push_invoice",
            "shop/billing/sync.py:15  urlopen  at the top of the file",
            "shop/jobs.py:4  conn.request  in poll   (not sure)",
        ])
        // As the Assertions section's confirmation shows it.
        let shown = confirm.shown
        #expect(shown.canWrite)
        #expect(shown.button == "Write and Allow 3")
        #expect(shown.written.contains("And .drift/effects.lock records:\n  fakehttp 1.2.3: fakehttp.post, fakehttp.get\n"))
        #expect(shown.debt.hasPrefix(confirm.blocking + "\n" + confirm.notSure))
        #expect(shown.parts.count == 3)

        var nothing = proposal
        nothing.blocking = []
        nothing.notSure = []
        nothing.already = "one way to call out over HTTP"
        let none = nothing.confirm()
        #expect(none.button == "Write")
        #expect(none.blocking == "Nothing that would block violates it today.")
        #expect(none.notSure == "")
        #expect(none.body.contains("This adds to one way to call out over HTTP, which the folder has."))
    }

    @Test("What promoting and demoting did is said")
    func whatPromotingAndDemotingDidIsSaid() throws {
        #expect(try CapabilitiesConsole.promotedSaid(Self.value("""
        {"requirement": {"name": "one way to call out over HTTP"},
         "wrote": {"flow": true, "lock": true, "accepted": 3}, "waits_for_seal": true}
        """)) == "one way to call out over HTTP is written, 3 calls allowed as exceptions, and the lock records what its packages do. It waits for sign-off: Sign Off under Rules")
        #expect(try CapabilitiesConsole.promotedSaid(Self.value("""
        {"requirement": {"name": "one way to hash"}, "wrote": {"flow": true, "lock": false, "accepted": 0},
         "waits_for_seal": false}
        """)) == "one way to hash is written")
        #expect(try CapabilitiesConsole.demotedSaid(Self.value("""
        {"capability": "http", "removed": ["one way to call out over HTTP"],
         "orphaned": [{"fingerprint": "a", "where": "x.py:1"}], "waits_for_seal": false}
        """)) == "one way to call out over HTTP is taken out. 1 entry it allowed is orphaned in .drift/accepted.toml: nothing is violated by it now, to take out under Allowed Exceptions")
    }

    // MARK: Packages

    @Test("Packages say how each is known, and what wants doing")
    func packagesSayHowEachIsKnown() throws {
        let packages: CapabilitiesConsole.Packages = try Self.decode("""
        {"done": true, "phase": "done", "locked": false,
         "packages": [
          {"language": "python", "name": "fakehttp", "direct": true, "version": "1.2.3",
           "found": "/s/fakehttp", "how": "read", "reaches": ["env", "net.http"], "native": false,
           "names": [{"name": "fakehttp.get", "calls": 1, "recorded": false, "unresolved": false}]},
          {"language": "python", "name": "speedy", "direct": true, "version": "3.1",
           "how": "read", "reaches": ["native"], "native": true, "names": []},
          {"language": "python", "name": "urllib3", "direct": false, "how": "read"}
         ],
         "unrecorded": ["fakehttp", "speedy"], "unrecorded_names": [], "unknown": ["absent"],
         "stale": [{"name": "old", "locked": "1.0", "installed": "2.0", "why": "1.0 is locked and 2.0 is installed"}]}
        """)
        #expect(packages.used.count == 2)
        #expect(packages.said.hasPrefix("The folder uses 2 packages. It has no effects lock"))
        let fakehttp = packages.packages[0]
        #expect(fakehttp.title == "fakehttp 1.2.3")
        #expect(fakehttp.detail == "python  \u{b7}  read where it is installed  \u{b7}  reaches env, net.http  \u{b7}  1 name called")
        #expect(packages.packages[1].detail.contains("compiled code: effects unknown"))
        let lists = packages.lists
        #expect(lists.map(\.title) == ["Unrecorded", "Unknown", "Stale"])
        #expect(lists[0].items == ["fakehttp", "speedy"])
        #expect(lists[2].items == ["old: 1.0 is locked and 2.0 is installed"])
        #expect(CapabilitiesConsole.Packages(done: true).lists.isEmpty)
        let written = try CapabilitiesConsole.lockSaid(Self.value("""
        {"written": true, "differs": true, "packages": 2,
         "changes": {"lines": ["fakehttp 1.2.3 is added (read), with 1 of its names"]}}
        """))
        #expect(written.heading == "The lock is written: 2 packages. It waits for sign-off, as any change to .drift does")
        #expect(written.lines == ["fakehttp 1.2.3 is added (read), with 1 of its names"])
        let same = try CapabilitiesConsole.lockSaid(Self.value(#"{"written": false, "differs": false, "packages": 2}"#))
        #expect(same.heading == "The lock records the packages as they are: nothing to change")
    }

    @Test("A package the lock records waits for a person to confirm it")
    func aRecordedPackageWaitsForAConfirmation() throws {
        let packages: CapabilitiesConsole.Packages = try Self.decode("""
        {"done": true, "phase": "done", "locked": true,
         "packages": [
          {"language": "javascript", "name": "pg", "direct": true, "version": "8.11.0", "how": "lock",
           "reaches": ["db", "env", "net"], "confirmed": ["env"],
           "names": [
            {"name": "pg.Client", "calls": 3, "recorded": true, "effects": [
              {"effect": "net", "certain": true, "inside": false},
              {"effect": "db", "certain": true, "inside": false},
              {"effect": "env", "certain": true, "inside": false}]},
            {"name": "pg.Pool", "calls": 1, "recorded": true, "effects": [
              {"effect": "net", "certain": true, "inside": false},
              {"effect": "fs.read", "certain": true, "inside": true},
              {"effect": "proc", "certain": false, "inside": false}]}]},
          {"language": "javascript", "name": "octokit", "direct": true, "how": "read",
           "names": [{"name": "octokit.request", "calls": 1, "effects": [{"effect": "net.http", "certain": true}]}]},
          {"language": "javascript", "name": "left", "direct": true, "how": "lock", "confirmed": ["net"],
           "names": [{"name": "left.go", "calls": 1, "effects": [{"effect": "net", "certain": true}]}]}
         ],
         "unrecorded": ["octokit"]}
        """)
        let pg = packages.packages[0]
        // What it reaches certainly, and not only inside, that nobody
        // confirmed: a guess and what is used inside wait for nothing.
        #expect(pg.unconfirmed == ["db", "net"])
        #expect(pg.canConfirm)
        #expect(pg.canUnconfirm)
        #expect(pg.detail.hasSuffix("confirmed: env  \u{b7}  not confirmed: db, net"))
        // What is read where installed is not the lock's to confirm.
        #expect(packages.packages[1].unconfirmed.isEmpty)
        #expect(!packages.packages[1].canConfirm)
        #expect(!packages.packages[1].canUnconfirm)
        let left = packages.packages[2]
        #expect(!left.canConfirm)
        #expect(left.canUnconfirm)
        #expect(packages.lists.map(\.title) == ["Unrecorded", "Not confirmed"])
        #expect(packages.lists[0].meaning.contains("until it is recorded and a person confirms it"))
        #expect(packages.lists[1].items == ["pg: db, net"])
        #expect(packages.lists[1].meaning.hasPrefix("Recorded in the lock as drift read them, and confirmed by no person"))
        // What Confirm and Unconfirm ask.
        let asked = try JSONEncoder().encode(CapabilitiesConsole.ConfirmArguments(workspace: 4, package: pg))
        #expect(try JSONDecoder().decode(JSONValue.self, from: asked) == .object([
            "workspace": .number(4), "package": .string("pg"), "language": .string("javascript"),
        ]))
        let one = try JSONEncoder().encode(CapabilitiesConsole.ConfirmArguments(workspace: 4, package: pg, effects: ["db"]))
        #expect(try JSONDecoder().decode(JSONValue.self, from: one)["effects"] == .array([.string("db")]))
        // And what came of it.
        #expect(try CapabilitiesConsole.confirmationSaid(Self.value("""
        {"package": "pg", "added": ["db", "net"], "confirmed": ["db", "env", "net"], "written": true, "waits_for_seal": true}
        """), confirm: true)
            == "pg: confirmed db, net. Its calls that reach them block from now on where they violate a rule. It waits for sign-off, as any change to .drift does")
        #expect(try CapabilitiesConsole.confirmationSaid(Self.value("""
        {"package": "pg", "removed": ["env"], "confirmed": [], "written": true, "waits_for_seal": false}
        """), confirm: false)
            == "pg: took back env. Its calls that reach it are said from now on, and do not block")
        #expect(try CapabilitiesConsole.confirmationSaid(Self.value(#"{"package": "pg", "added": []}"#), confirm: true)
            == "pg: nothing more to confirm")
        #expect(try CapabilitiesConsole.confirmationSaid(Self.value(#"{"package": "pg", "removed": []}"#), confirm: false)
            == "pg: nothing confirmed to take back")
    }

    @Test("What the manifests list unrecorded is listed, and recorded as reaching nothing")
    func whatTheManifestsListUnrecordedIsListed() throws {
        let packages: CapabilitiesConsole.Packages = try Self.decode("""
        {"done": true, "phase": "done", "locked": true, "packages": [],
         "not_recorded": [
          {"language": "javascript", "name": "left-pad", "file": "package.json",
           "at": {"line": 4, "column": 5, "end_line": 4, "end_column": 13}, "text": "\\"left-pad\\": \\"1.3.0\\",", "indent": 4},
          {"language": "go", "name": "github.com/google/uuid", "file": "tools/go.mod",
           "at": {"line": 6, "column": 1, "end_line": 6, "end_column": 23}, "text": "github.com/google/uuid v1.6.0", "indent": 1},
          {"language": "go"}]}
        """)
        // One that cannot be read is left out.
        #expect(packages.notRecorded.map(\.title) == ["left-pad", "github.com/google/uuid"])
        #expect(packages.notRecorded.map(\.detail) == ["javascript  \u{b7}  package.json:5", "go  \u{b7}  tools/go.mod:7"])
        let asked = try JSONEncoder().encode(CapabilitiesConsole.RecordNoneArguments(workspace: 7, packages.notRecorded[0]))
        #expect(try JSONDecoder().decode(JSONValue.self, from: asked) == .object([
            "workspace": .number(7), "packages": .array([.string("left-pad")]), "language": .string("javascript"), "none": .bool(true),
        ]))
        #expect(try CapabilitiesConsole.recordSaid(Self.value("""
        {"recorded": [{"language": "javascript", "name": "left-pad"}], "written": true, "waits_for_seal": true,
         "lines": ["left-pad is added, declared to reach nothing"]}
        """)) == "left-pad is recorded in the lock as reaching nothing. It waits for sign-off, as any change to .drift does")
        #expect(try CapabilitiesConsole.recordSaid(Self.value("""
        {"recorded": [{"name": "a"}, {"name": "b"}], "waits_for_seal": false}
        """)) == "a, b are recorded in the lock as reaching nothing")
        #expect(CapabilitiesConsole.notRecordedNote.hasPrefix("Listed in a manifest and not recorded in .drift/effects.lock"))
        #expect(CapabilitiesConsole.Packages(done: true).notRecorded.isEmpty)
    }

    @Test("A new package violations at its manifest's line, with no path, and says what to run")
    func aNewPackageBreaksAtItsLine() throws {
        let progress: ArchRules.Progress = try Self.decode("""
        {"done": true, "cancelled": false, "files": 1, "read": 1, "truncated": false, "problems": [],
         "requirements": [{"name": "New packages are recorded", "packages": "unrecorded", "broken": 1}],
         "broken": [{
          "requirement": "New packages are recorded", "uncertain": false,
          "said": "New packages are recorded: left-pad is not recorded in .drift/effects.lock",
          "file": "package.json", "at": {"line": 4, "column": 5, "end_line": 4, "end_column": 13},
          "fingerprint": "f", "package": {"language": "javascript", "name": "left-pad"}}]}
        """)
        let broken = progress.broken[0]
        #expect(broken.package == ArchRules.PackageBreak(language: "javascript", name: "left-pad"))
        #expect(broken.blocks)
        #expect(broken.path.sink.file == "package.json")
        #expect(broken.path.sink.at.line == 4)
        #expect(ArchRules.capabilityLines(progress, file: "package.json", line: 4, column: 5) == [
            "breaks: new package left-pad (javascript): .drift/effects.lock does not record it",
            "use:    drift capabilities sync records it where it is installed; drift capabilities record left-pad --none, where it is not",
        ])
        #expect(ArchRules.rows(of: progress)[0].detail == "package.json:5   left-pad is not recorded in .drift/effects.lock")
    }

    @Test("Packages waiting for a confirmation are reviewed apart, with what to confirm")
    func packagesWaitingAreReviewed() throws {
        let found: CapabilitiesConsole.Census = try Self.decode("""
        {"done": true, "phase": "done", "files": 9, "read": 9, "capabilities": [],
         "unconfirmed": [
          {"language": "javascript", "package": "pg", "version": "8.11.0", "how": "lock", "recorded": true,
           "effects": [
            {"effect": "db", "capabilities": ["database"], "via": "net.Socket", "chain": [], "names": ["pg.Client"], "files": 3, "calls": 5},
            {"effect": "net", "capabilities": ["database", "network"], "via": "net.Socket", "chain": [], "names": ["pg.Pool"], "files": 1, "calls": 1}],
           "confirmed": ["env"], "files": 3, "calls": 6,
           "first": {"file": "store.js", "at": {"line": 4, "column": 2}},
           "command": "drift capabilities confirm pg db net"},
          {"language": "javascript", "package": "octokit", "how": "read", "recorded": false,
           "effects": [{"effect": "net.http", "capabilities": ["http"], "names": ["octokit.request"], "files": 1, "calls": 2}],
           "files": 1, "calls": 2, "command": "drift capabilities sync && drift capabilities confirm octokit net.http"},
          {"version": 3}],
         "unconfirmed_more": 4}
        """)
        // One that cannot be read is left out.
        #expect(found.unconfirmed.count == 2)
        #expect(found.unconfirmedMore == 4)
        let pg = found.unconfirmed[0]
        #expect(pg.title == "pg 8.11.0")
        #expect(pg.detail == "as the lock records it  \u{b7}  3 files, 6 calls  \u{b7}  first at store.js:5  \u{b7}  confirmed: env")
        #expect(pg.effects.map(\.said) == [
            "db, for database: pg.Client, 3 files, 5 calls",
            "net, for database, network: pg.Pool, 1 file, 1 call",
        ])
        #expect(pg.canConfirm)
        // What is not recorded is synced first: drift cannot confirm it.
        let octokit = found.unconfirmed[1]
        #expect(!octokit.canConfirm)
        #expect(octokit.detail.hasPrefix("read where it is installed, not in the lock"))
        #expect(CapabilitiesConsole.reviewHeading(found.unconfirmed.count, more: found.unconfirmedMore)
            == "Not confirmed: 2 packages and 4 more")
        #expect(CapabilitiesConsole.reviewHeading(1, more: 0) == "Not confirmed: 1 package")
        #expect(CapabilitiesConsole.reviewNote.contains("never block until a person confirms"))
        // A census that says nothing of them has none.
        let old: CapabilitiesConsole.Census = try Self.decode(#"{"done": true, "capabilities": []}"#)
        #expect(old.unconfirmed.isEmpty)
        #expect(old.unconfirmedMore == 0)
        // A further page, as flow.capabilities_review answers it.
        let page: CapabilitiesConsole.Review = try Self.decode("""
        {"offset": 2, "unconfirmed": [{"language": "python", "package": "requests", "how": "lock", "recorded": true,
          "effects": [{"effect": "net.http", "capabilities": ["http"], "names": ["requests.get"], "files": 2, "calls": 2}],
          "files": 2, "calls": 2, "command": "drift capabilities confirm requests net.http"}], "more": 3}
        """)
        #expect(page.unconfirmed.map(\.package) == ["requests"])
        #expect(page.more == 3)
    }

    // MARK: Why a line is what it is

    @Test("A line says which capability it carries, and why")
    func aLineSaysWhichCapabilityItCarries() throws {
        let config = try Self.config(requirements: "[]")
        let defined = try #require(config.capabilities)
        let effects: CapabilitiesConsole.Effects = try Self.decode("""
        {"language": "python", "effects": [
          {"effect": "env", "module": "os", "name": "getenv",
           "at": {"line": 8, "column": 13, "end_line": 8, "end_column": 22}, "sure": true},
          {"effect": "net.raw", "module": "socket", "name": "socket",
           "at": {"line": 12, "column": 4, "end_line": 12, "end_column": 10}, "sure": true}
         ], "table_only": false, "problems": []}
        """)
        let sites = effects.on(8)
        #expect(sites.count == 1)
        #expect(CapabilitiesConsole.whyTitle(CapabilitiesConsole.carriedBy(sites, defined)) == "Why Is This Configuration and Secrets?")
        #expect(CapabilitiesConsole.whyTitle(CapabilitiesConsole.carriedBy(effects.on(12), defined)) == "Why Is This Other Network?")
        #expect(CapabilitiesConsole.whyTitle([]) == "Why Is This a Capability?")
        #expect(!defined[1].carries("net.http"))
        #expect(defined[0].carries("net.http"))
        #expect(!defined[0].carries("net.httpx"))

        let why: CapabilitiesConsole.Why = try Self.decode("""
        {"call": {"file": "shop/orders.py", "function": "place", "callee": "request",
                  "effects": [{"effect": "net.http", "sure": true, "depth": 1, "cut": false,
                               "lines": ["shop/orders.py:9  place calls request",
                                         "shop/net/client.py:8  request reaches fakehttp.post: net.http (read of its package)",
                                         "fakehttp/api.py:14  post calls request"]}]},
         "function": {"file": "shop/orders.py", "function": "place", "effects": []},
         "truncated": false}
        """)
        let shown = CapabilitiesConsole.whyShown(why, defined: defined, line: 8)
        #expect(shown.heading == "request reaches")
        #expect(shown.shown[0].heading == "HTTP calls: net.http, sure")
        #expect(shown.shown[0].steps[1] == CapabilitiesConsole.Step(
            text: "shop/net/client.py:8  request reaches fakehttp.post: net.http (read of its package)",
            file: "shop/net/client.py", line: 7
        ))
        #expect(CapabilitiesConsole.Step.parse("nothing here").file == nil)
        // A mention, no call: of the function's effects, those from the
        // line.
        let mention: CapabilitiesConsole.Why = try Self.decode("""
        {"call": null,
         "function": {"file": "shop/report.py", "function": "send_report", "effects": [
          {"effect": "env", "sure": true, "lines": ["shop/report.py:9  send_report reaches os.environ: env"]},
          {"effect": "net.http", "sure": true, "lines": ["shop/report.py:10  send_report calls request"]}]}}
        """)
        let here = CapabilitiesConsole.whyShown(mention, defined: defined, line: 8)
        #expect(here.heading == "send_report reaches")
        #expect(here.shown.count == 1)
        #expect(here.shown[0].heading == "Configuration and secrets: env, sure")
        #expect(CapabilitiesConsole.whyShown(mention, defined: defined, line: 2).shown.count == 2)
        let nothing = CapabilitiesConsole.whyShown(CapabilitiesConsole.Why(), defined: defined, line: 0)
        #expect(nothing.heading.hasPrefix("Nothing on this line"))
        #expect(nothing.shown.isEmpty)
    }

    /// What `arch.poll` says of a break of `http` at line 9 of
    /// `app/sync.py`, where `shown` is what is named; `mention` is the
    /// rest of its `capability`, from a comma on, or nothing for a call.
    private static func mentioned(_ mention: String) throws -> ArchRules.Progress {
        let end = #"{"rule": "http", "kind": "capability", "file": "app/sync.py", "function": null, "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 13}, "text": ""}"#
        return try decode("""
        {"done": true, "cancelled": false, "files": 1, "read": 1, "truncated": false, "problems": [],
         "requirements": [],
         "broken": [{
          "requirement": "one way to call out over HTTP", "uncertain": false,
          "said": "one way to call out over HTTP", "file": "app/sync.py",
          "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 13},
          "fingerprint": "a", "calls": "http", "callee": "KEPT", "shown": "KEPT",
          "only_in": ["app/net.py::request"],
          "path": {"source": \(end), "hops": [], "sink": \(end), "confidence": 1.0},
          "capability": {"capability": "http", "title": "HTTP calls", "shown": "KEPT",
                         "only_in": ["app/net.py::request"], "door": "http.client.HTTPSConnection",
                         "holds": true, "why": "said of it", "use": []\(mention)}
         }]}
        """)
    }

    @Test("A violation without a mention decodes, and is a call as it always was")
    func aBreakWithoutAMentionIsACall() throws {
        let progress = try Self.mentioned("")
        let called = try #require(progress.broken[0].capability)
        #expect(called.mention == nil)
        #expect(ArchRules.capabilityLines(progress, file: "app/sync.py", line: 9, column: 9) == [
            "breaks: http (HTTP calls): KEPT is called here, outside app/net.py::request",
            "why:    said of it",
        ])
        // One that says null of it is a call too.
        let null = try #require(try Self.mentioned(#", "mention": null"#).broken[0].capability)
        #expect(null.mention == nil)
        #expect(null.lines == called.lines)
    }

    @Test(
        "A door named and not called says what was done with it",
        arguments: [
            ("door", "is named here"),
            ("holder", "is handed on here"),
            ("member", "is handed on here"),
            ("made", "is made here"),
            ("imported", "is imported here"),
            ("loaded", "is taken in here"),
            ("hidden", "hides what it reaches here"),
            // A kind this drift does not know says what a call says.
            ("later", "is called here"),
        ]
    )
    func aMentionSaysWhatWasDone(kind: String, done: String) throws {
        let progress = try Self.mentioned(#", "mention": "\#(kind)""#)
        #expect(progress.broken[0].capability?.mention == kind)
        #expect(ArchRules.capabilityLines(progress, file: "app/sync.py", line: 9, column: 9) == [
            "breaks: http (HTTP calls): KEPT \(done), outside app/net.py::request",
            "why:    said of it",
        ])
    }

    @Test("A mention changes nothing of what waits or of an unrecorded package")
    func aMentionChangesOnlyTheBreaksLine() throws {
        var named = try #require(try Self.mentioned(#", "mention": "door""#).broken[0].capability)
        named.unrecordedPackage = "fakehttp"
        #expect(named.lines == [
            "breaks: unrecorded package fakehttp: .drift/effects.lock does not say what it does",
            "why:    said of it",
            "use:    run drift capabilities sync, and sign off what it writes",
        ])
    }

    @Test("What a later check says besides is read past: what it left out by rule, a violation's way, what may be a capability, a sign-off's pin")
    func whatALaterCheckSaysIsReadPast() throws {
        let end = #"{"rule": "http", "kind": "capability", "file": "app/net/raw.py", "function": null, "at": {"line": 4, "column": 5, "end_line": 4, "end_column": 11}, "text": ""}"#
        let progress: ArchRules.Progress = try Self.decode("""
        {"done": true, "cancelled": false, "files": 3, "read": 1, "truncated": false, "problems": [],
         "left_out": {"files": 2, "not_checked": 2, "by_rule": {"generated": 0, "encoding": 1, "size": 0, "language": 1, "unknown": 0},
                      "blocking": [{"file": "app/x.bin", "rule": "encoding"}]},
         "not_checked": 2, "check": {"unread": "block", "unsupported": "say", "truncated": "block"},
         "requirements": [{"name": "one way to call out over HTTP", "from": "", "to": "", "through": null,
                           "calls": "http", "only_in": ["app/net.py::request"], "broken": 0, "uncertain": 1,
                           "capability": "http", "may_be": ["net.raw", "proc"]}],
         "broken": [{
          "requirement": "one way to call out over HTTP", "uncertain": true, "way": "may",
          "said": "one way to call out over HTTP", "file": "app/net/raw.py",
          "at": {"line": 4, "column": 5, "end_line": 4, "end_column": 11},
          "fingerprint": "a", "calls": "http", "callee": "socket", "shown": "socket",
          "only_in": ["app/net.py::request"],
          "path": {"source": \(end), "hops": [], "sink": \(end), "confidence": 0.5},
          "capability": {"capability": "http", "title": "HTTP calls", "shown": "socket",
                         "only_in": ["app/net.py::request"], "door": "socket.socket", "holds": false,
                         "may_be": ["net.raw"], "way": "may", "why": "said of it", "use": []}
         }]}
        """)
        #expect(progress.requirements.count == 1)
        #expect(progress.broken.count == 1)
        #expect(progress.broken[0].uncertain)
        #expect(ArchRules.capabilityLines(progress, file: "app/net/raw.py", line: 4, column: 5) == [
            "breaks: http (HTTP calls): socket is called here, outside app/net.py::request",
            "why:    said of it",
        ])
        let seal = Assertions.seal(Assertions.Ran(
            exit: 0, out: #"{"state": "sealed", "signer": "a", "serial": 2, "pinned": true, "pin": {"file": ".git/drift/owners", "at": "x"}}"#, err: ""
        ))
        guard case let .status(status) = seal else {
            Issue.record("the sign-off's status was not read")
            return
        }
        #expect(status.state == "sealed")
        #expect(status.pinned)
    }

    @Test("A capability's violation says violations, why, and use")
    func aCapabilityBreakSaysBreaksWhyAndUse() throws {
        let end = #"{"rule": "http", "kind": "capability", "file": "shop/billing/sync.py", "function": null, "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 16}, "text": ""}"#
        let progress: ArchRules.Progress = try Self.decode("""
        {"done": true, "cancelled": false, "files": 1, "read": 1, "truncated": false, "problems": [],
         "requirements": [],
         "broken": [{
          "requirement": "one way to call out over HTTP", "uncertain": false,
          "said": "one way to call out over HTTP: Call out over HTTP with shop.net.client.request",
          "file": "shop/billing/sync.py",
          "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 16},
          "fingerprint": "a", "calls": "http", "callee": "urlopen", "shown": "urlopen",
          "only_in": ["shop/net/client.py::request"],
          "path": {"source": \(end), "hops": [], "sink": \(end), "confidence": 1.0},
          "capability": {"capability": "http", "title": "HTTP calls", "callee": "urlopen",
                         "shown": "urlopen", "only_in": ["shop/net/client.py::request"],
                         "effects": ["net.http"], "door": "urllib.request.urlopen",
                         "origin": "table", "via": [], "sure": true, "certain": true, "holds": true,
                         "why": "urllib.request.urlopen reaches net.http (a door of the runtime)",
                         "use": [{"place": "shop/net/client.py::request", "said": "shop.net.client.request",
                                  "file": "shop/net/client.py", "line": 6}]}
         }]}
        """)
        #expect(ArchRules.capabilityLines(progress, file: "shop/billing/sync.py", line: 9, column: 9) == [
            "breaks: http (HTTP calls): urlopen is called here, outside shop/net/client.py::request",
            "why:    urllib.request.urlopen reaches net.http (a door of the runtime)",
            "use:    shop.net.client.request, defined at shop/net/client.py:6",
        ])
        #expect(ArchRules.capabilityLines(progress, file: "shop/other.py", line: 9, column: 9).isEmpty)
        var unrecorded = try #require(progress.broken[0].capability)
        unrecorded.unrecordedPackage = "fakehttp"
        #expect(unrecorded.lines == [
            "breaks: unrecorded package fakehttp: .drift/effects.lock does not say what it does",
            "why:    urllib.request.urlopen reaches net.http (a door of the runtime)",
            "use:    run drift capabilities sync, and sign off what it writes",
        ])
    }

    @Test("A call waiting for a confirmation is said as not confirmed, with what to run")
    func aCallWaitingForAConfirmationIsSaid() throws {
        let end = #"{"rule": "http", "kind": "capability", "file": "shop/sync.js", "function": null, "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 9}, "text": ""}"#
        let progress: ArchRules.Progress = try Self.decode("""
        {"done": true, "cancelled": false, "files": 1, "read": 1, "truncated": false, "problems": [],
         "requirements": [],
         "broken": [{
          "requirement": "one way to call out over HTTP", "uncertain": true,
          "said": "one way to call out over HTTP: Call out over HTTP with shop.net.request",
          "file": "shop/sync.js",
          "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 9},
          "only_in": ["shop/net.js::request"],
          "path": {"source": \(end), "hops": [], "sink": \(end), "confidence": 1.0},
          "capability": {"capability": "http", "title": "HTTP calls", "shown": "octokit.request",
                         "only_in": ["shop/net.js::request"], "door": "octokit.request",
                         "sure": true, "certain": true, "holds": false,
                         "why": "octokit.request reaches net.http (read of its package); not confirmed: drift read it",
                         "use": [{"place": "shop/net.js::request", "said": "shop.net.request"}],
                         "unconfirmed": {"package": "octokit", "effects": ["net.http"], "recorded": true,
                                         "command": "drift capabilities confirm octokit net.http"}}
         }, {
          "requirement": "one way to call out over HTTP", "uncertain": true, "said": "not sure of this one",
          "file": "shop/other.js", "at": {"line": 1, "column": 0, "end_line": 1, "end_column": 3},
          "path": {"source": \(end), "hops": [], "sink": \(end), "confidence": 0.5}
         }]}
        """)
        let waiting = try #require(progress.broken[0].capability?.unconfirmed)
        #expect(waiting.command == "drift capabilities confirm octokit net.http")
        #expect(progress.broken[0].waitsForConfirmation)
        #expect(!progress.broken[1].waitsForConfirmation)
        #expect(!progress.broken[0].blocks)
        #expect(ArchRules.capabilityLines(progress, file: "shop/sync.js", line: 3, column: 4) == [
            "not confirmed: octokit.request would break 'http' if octokit net.http were confirmed",
            "why:    octokit.request reaches net.http (read of its package); not confirmed: drift read it",
            "run:    drift capabilities confirm octokit net.http",
        ])
        let rows = ArchRules.rows(of: progress)
        #expect(rows[0].detail.hasSuffix("(not confirmed)"))
        #expect(rows[1].detail.hasSuffix("(not sure)"))
        // What the lock does not record yet is synced first.
        var unsynced = try #require(progress.broken[0].capability)
        unsynced.unconfirmed?.effects = []
        unsynced.unconfirmed?.recorded = false
        #expect(unsynced.lines[0]
            == "not confirmed: octokit.request would break 'http' once .drift/effects.lock records what it calls of octokit")
    }

    @Test("A family the packs once listed reads as its capability, in the console too")
    func aFamilyReadsAsItsCapability() throws {
        let family: Assertions.Family = try Self.decode("""
        {"kind": "cipher", "title": "Encryption", "calls": 10, "uses": 10, "ways": [], "libraries": [],
         "callees": [], "capability": "encryption"}
        """)
        #expect(family.countsReadAs == "0 ways, 10 uses  \u{b7}  read as the capability encryption")
        let rule = FlowConfig.Rule(as: .mark, name: "Python cipher", kind: "cipher", from: "pack")
        var read = rule
        read.capability = "encryption"
        #expect(FlowConsole.detail(of: read) == FlowConsole.detail(of: rule) + " · read as the capability encryption")
        #expect(FlowConsole.Section.allCases.map(\.title) == ["Overview", "Sources & Sinks", "Rules", "Capabilities", "Reviews", "Look"])
    }

    // MARK: Look-alikes and pointing

    private static func alike(_ file: String, _ function: String, _ line: Int, _ score: Double) -> String {
        """
        {"file": "\(file)", "function": "\(function)", "place": "\(file)::\(function)",
         "at": \(place(line, 4, 17)), "score": \(score), "body": 0.71,
         "evidence": ["bodies 71% alike", "the same 2 parameters (amount, places)", "both return a value"],
         "suggested": true, "like": "app/money.py::round_money"}
        """
    }

    private static let pointedWay = """
    {"kind": "direct", "function": "round_money", "file": "app/money.py",
     "place": "app/money.py::round_money", "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 15},
     "via": "", "language": "python", "from": "pointed", "effects": [],
     "sites": 0, "sure_sites": 0, "sure": true, "shown": [], "callers": 1,
     "unsure_callers": 0, "caller_files": 1, "users": 1, "unsure_users": 0,
     "user_files": 1, "sanctioned": true, "pointed": true}
    """

    private static func money(lookalikes: String, more: Int, fingerprint: String) throws -> CapabilitiesConsole.Census {
        try decode("""
        {"done": true, "cancelled": false, "phase": "done", "files": 9, "read": 9,
         "tests_left_out": 0, "problems": [], "total": 1,
         "capabilities": [{
          "name": "money-rounding", "title": "Money rounding", "does": "round money",
          "effects": [], "except": [], "quiet": false, "folder": true,
          "ways_total": 1, "ways_sure": 1, "vias": 1, "files": 1,
          "sanctioned": ["app/money.py::round_money"], "sanctioned_missing": [],
          "offset": 0, "more": 0,
          "groups": [{"via": "", "language": "python", "from": "pointed", "total": 1, "ways": [\(pointedWay)]}],
          "lookalikes": \(lookalikes), "lookalikes_more": \(more), "fingerprint": \(fingerprint)}]}
        """)
    }

    @Test("A capability's look-alikes are suggestions, apart from its ways")
    func aCapabilitysLookalikesAreSuggestions() throws {
        let found = try Self.money(
            lookalikes: "[\(Self.alike("app/billing/totals.py", "rounded_total", 3, 0.824)), \(Self.alike("app/jobs/report.py", "to_cents", 10, 0.61))]",
            more: 3, fingerprint: "null"
        )
        let capability = found.capabilities[0]
        // Never counted: the census says one way, whatever is like it.
        #expect(capability.heading == "Money rounding: 1 way in 1 file")
        #expect(capability.ways.count == 1)
        let shown = try #require(CapabilitiesConsole.looksLike(capability))
        #expect(shown.heading == "Looks like the standard way: 2 functions and 3 more")
        #expect(shown.note.contains("never counted, never blocking"))
        let first = shown.lookalikes[0]
        #expect(first.name == "rounded_total")
        #expect(first.detail == "app/billing/totals.py:4  \u{b7}  82% alike  \u{b7}  like app/money.py::round_money")
        #expect(first.evidenceSaid == "bodies 71% alike; the same 2 parameters (amount, places); both return a value")
        #expect(shown.lookalikes[1].scoreSaid == "61% alike")
        #expect(CapabilitiesConsole.shapeSaid(capability) == nil)
        // Confirm and Dismiss are the engine's edits, by place.
        #expect(CapabilitiesConsole.confirmEdit("money-rounding", place: first.place) == .raw(.object([
            "op": .string("confirm"), "capability": .string("money-rounding"), "place": .string("app/billing/totals.py::rounded_total"),
        ])))
        #expect(CapabilitiesConsole.dismissEdit("money-rounding", place: "app/jobs/report.py::to_cents") == .raw(.object([
            "op": .string("dismiss"), "capability": .string("money-rounding"), "place": .string("app/jobs/report.py::to_cents"),
        ])))
        #expect(CapabilitiesConsole.decidedSaid(confirmed: false, lookalike: "to_cents", capability: "Money rounding")
            == "to_cents is not suggested for Money rounding again. Scanning again")
    }

    // MARK: Unclaimed packages

    private static func census(unclaimed: String, more: Int) throws -> CapabilitiesConsole.Census {
        try decode("""
        {"done": true, "phase": "done", "files": 9, "read": 9, "capabilities": [],
         "unclaimed": \(unclaimed), "unclaimed_more": \(more)}
        """)
    }

    private static let driver = """
    {"language": "javascript", "package": "pg", "version": "8.11.0",
     "reaches": "socket", "known": "reaches only a socket",
     "files": 3, "calls": 7, "names": ["pg.Client"],
     "first": {"file": "store.js", "at": {"line": 4, "column": 2}},
     "could": [
      {"capability": "database", "title": "Database access", "words": ["query"], "names": 2, "claims": ["net"]},
      {"capability": "http", "title": "HTTP calls", "words": [], "names": 0}],
     "suggested": true}
    """

    @Test("An unclaimed package is said with what is known and what it could be")
    func anUnclaimedPackageIsSaid() throws {
        let found = try Self.census(unclaimed: "[\(Self.driver), {\"version\": 3}]", more: 2)
        // One that cannot be read is left out.
        #expect(found.unclaimed.count == 1)
        let one = found.unclaimed[0]
        #expect(one.title == "pg 8.11.0")
        #expect(one.detail == "reaches only a socket  \u{b7}  3 files, 7 calls  \u{b7}  first at store.js:5")
        #expect(one.couldSaid == "Could be: Database access (query), HTTP calls")
        #expect(one.first?.at.line == 4)
        #expect(CapabilitiesConsole.unclaimedHeading(1, more: 0) == "Unclaimed packages: 1 package")
        #expect(CapabilitiesConsole.unclaimedHeading(found.unclaimed.count, more: found.unclaimedMore)
            == "Unclaimed packages: 1 package and 2 more")
        #expect(CapabilitiesConsole.unclaimedSuggestionsOnly.contains("never counted, never blocking"))
        // A census that says nothing of them has none.
        let old: CapabilitiesConsole.Census = try Self.decode(#"{"done": true, "capabilities": []}"#)
        #expect(old.unclaimed.isEmpty)
        #expect(old.unclaimedMore == 0)
    }

    @Test("The constants a package carries are said as evidence, in Unclaimed, Packages and Review")
    func theConstantsAPackageCarriesAreEvidence() throws {
        let sha = #"{"set": "SHA-256 round constants", "capability": "hashing", "found": 64, "needed": 16, "of": 64, "file": "tinysha/index.js", "line": 3, "said": "contains 64 of 64 SHA-256 round constants (tinysha/index.js:4)"}"#
        let found = try Self.census(unclaimed: """
        [{"language": "javascript", "package": "tinysha", "version": "1.0.0", "reaches": "nothing",
          "known": "reaches no door: code of its own", "files": 1, "calls": 1, "names": ["tinysha.mix"],
          "could": [{"capability": "hashing", "title": "Hashing", "words": [], "names": 0, "constants": ["SHA-256 round constants"]}],
          "constants": [\(sha), {"said": ""}, {"set": "x", "said": "contains 1 of 1 x (a.js:1)"}]}]
        """, more: 0)
        let one = found.unclaimed[0]
        #expect(one.could[0].constants == ["SHA-256 round constants"])
        #expect(one.evidence == [
            "Evidence for hashing: contains 64 of 64 SHA-256 round constants (tinysha/index.js:4)",
            "Evidence: contains 1 of 1 x (a.js:1)",
        ])
        #expect(try Self.census(unclaimed: "[\(Self.driver)]", more: 0).unclaimed[0].evidence.isEmpty)
        let packages: CapabilitiesConsole.Packages = try Self.decode("""
        {"done": true, "phase": "done", "locked": true, "packages": [
          {"language": "javascript", "name": "wire", "direct": true, "version": "2.0.0", "how": "lock", "reaches": ["net.raw"],
           "names": [{"name": "wire.attach", "calls": 1, "recorded": true, "effects": [{"effect": "net.raw", "certain": true}]}],
           "constants": [{"set": "Postgres startup codes", "capability": "database", "found": 2, "needed": 2, "of": 4,
                          "file": "wire/index.js", "line": 2, "said": "contains 2 of 4 Postgres startup codes (wire/index.js:3)"}]},
          {"language": "javascript", "name": "left-pad", "direct": true, "how": "lock", "names": []}]}
        """)
        #expect(packages.packages[0].evidence == ["Evidence for database: contains 2 of 4 Postgres startup codes (wire/index.js:3)"])
        // Evidence is for a person: it confirms nothing, and blocks nothing.
        #expect(packages.packages[0].unconfirmed == ["net.raw"])
        #expect(packages.packages[1].evidence.isEmpty)
        let review: CapabilitiesConsole.Review = try Self.decode("""
        {"offset": 0, "more": 0, "unconfirmed": [{"language": "javascript", "package": "wire", "how": "lock", "recorded": true,
          "effects": [{"effect": "net.raw", "capabilities": ["database"], "names": ["wire.attach"], "files": 1, "calls": 1}],
          "files": 1, "calls": 1, "command": "drift capabilities confirm wire net.raw", "constants": [\(sha)]}]}
        """)
        #expect(review.unconfirmed[0].evidence.count == 1)
    }

    @Test("Claim and Dismiss of a package are what the engine takes")
    func claimAndDismissAreWhatTheEngineTakes() throws {
        let one = try Self.census(unclaimed: "[\(Self.driver)]", more: 0).unclaimed[0]
        #expect(CapabilitiesConsole.dismissPackageEdits(one) == [
            .raw(.object(["op": .string("dismiss_package"), "capability": .string("database"), "package": .string("pg")])),
            .raw(.object(["op": .string("dismiss_package"), "capability": .string("http"), "package": .string("pg")])),
        ])
        #expect(CapabilitiesConsole.packageDecidedSaid(claimed: "database", package: "pg")
            == "pg is claimed for database: its calls carry it now. Scanning again")
        #expect(CapabilitiesConsole.packageDecidedSaid(claimed: nil, package: "pg")
            == "pg is not suggested again. Scanning again")
    }

    @Test("A capability with none shows none, and one that changed says so")
    func aCapabilityWithNoneShowsNone() throws {
        let found = try Self.money(
            lookalikes: "[]", more: 0,
            fingerprint: #"{"stored": "f1-0123456789ab", "now": "f1-ba9876543210", "changed": true}"#
        )
        let capability = found.capabilities[0]
        #expect(CapabilitiesConsole.looksLike(capability) == nil)
        #expect(CapabilitiesConsole.shapeSaid(capability)
            == "The function pointed at changed shape since it was (f1-0123456789ab is now f1-ba9876543210): its look-alikes are by what it is now")
        // An engine that says nothing of look-alikes reads as none.
        let old: CapabilitiesConsole.Census = try Self.decode(#"{"done": true, "capabilities": [{"name": "http", "groups": []}]}"#)
        #expect(CapabilitiesConsole.looksLike(old.capabilities[0]) == nil)
        #expect(old.capabilities[0].fingerprint == nil)
    }

    private static func pointed(fits: String, lookalikes: String, trivial: Bool) throws -> CapabilitiesConsole.Pointed {
        try decode("""
        {"capabilities": 7, "done": true,
         "function": {"file": "app/money.py", "function": "round_money",
                      "place": "app/money.py::round_money",
                      "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 15}},
         "fingerprint": {"file": "app/money.py", "function": "round_money",
                         "place": "app/money.py::round_money",
                         "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 15},
                         "effects_sure": [], "effects_unsure": [],
                         "shape": {"parameters": ["amount", "places"], "returns": true, "async": false},
                         "resolved": [], "calls": [{"name": "quantize"}], "tokens": 41,
                         "loops": false, "catches": false, "id": "f1-0123456789ab",
                         "body": "def F ( $1 , $2 = N ) :"},
         "trivial": \(trivial), "fits": \(fits), "named_by": [],
         "lookalikes": \(lookalikes), "more": 0}
        """)
    }

    @Test("Pointing at a function with no effect offers a capability of its own")
    func pointingAtAFunctionWithNoEffect() throws {
        let point = try Self.pointed(fits: "[]", lookalikes: "[\(Self.alike("app/billing/totals.py", "rounded_total", 3, 0.82))]", trivial: false)
        let offer = point.offer()
        #expect(offer.heading == "Make round_money the Standard Way")
        #expect(offer.looks == "round_money(amount, places)  \u{b7}  hands a value back  \u{b7}  reaches no effect")
        // Look-alikes first, as suggestions.
        #expect(offer.lookalikesHeading == "Looks like it: 1 function. Suggestions only: never counted, never blocking")
        #expect(offer.lookalikes[0].name == "rounded_total")
        #expect(offer.fit == nil)
        #expect(offer.fits.isEmpty)
        #expect(offer.name == "round-money")
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        let defined = point.defineArguments(workspace: 3, name: "money-rounding", title: "Money rounding", does: "round money", new: true)
        #expect(String(decoding: try encoder.encode(defined), as: UTF8.self)
            == #"{"capabilities":7,"does":"round money","file":"app/money.py","function":"round_money","name":"money-rounding","new":true,"title":"Money rounding","workspace":3}"#)
        #expect(point.defineArguments(workspace: 3, name: "money-rounding", title: " ", does: "", new: true).title == nil)
    }

    @Test("Pointing at one whose effects fit offers that capability, and not a quiet one")
    func pointingAtOneWhoseEffectsFit() throws {
        let point = try Self.pointed(fits: """
        [{"name": "logging", "title": "Logging and output", "weight": 1, "quiet": true,
          "sure": true, "ways_total": 40, "ways": []},
         {"name": "http", "title": "HTTP calls", "weight": 5, "quiet": false, "sure": true,
          "ways_total": 3, "ways": [{"place": "app/net/client.py::request", "kind": "wrapper",
                                     "via": "requests", "from": "package", "sanctioned": false}]}]
        """, lookalikes: "[]", trivial: false)
        let offer = point.offer()
        #expect(offer.fit?.called == "HTTP calls")
        #expect(offer.fits == [
            "Its effects fit Logging and output (40 ways): everywhere by nature, not offered",
            "Its effects fit HTTP calls (3 ways)",
        ])
        #expect(offer.lookalikesHeading == "Nothing in the folder looks like it")
        let small = try Self.pointed(fits: "[]", lookalikes: "[]", trivial: true).offer()
        #expect(small.lookalikesHeading.hasPrefix("Too small to compare"))
        let asked = CapabilitiesConsole.PointArguments(workspace: 3, file: "app/money.py", line: 4, column: 2)
        #expect(asked.of(census: 7) == CapabilitiesConsole.PointArguments(capabilities: 7, file: "app/money.py", line: 4, column: 2))
    }

    @Test("A capability's name is made of lower-case words")
    func aCapabilitysNameIsMadeOfLowerCaseWords() {
        #expect(CapabilitiesConsole.nameOf("roundMoney") == "round-money")
        #expect(CapabilitiesConsole.nameOf("Money.round_half_up") == "round-half-up")
        #expect(CapabilitiesConsole.nameOf("Money rounding") == "money-rounding")
        #expect(CapabilitiesConsole.nameOf("  ") == nil)
        #expect(CapabilitiesConsole.titleOf("  money rounding ") == "Money rounding")
    }

    @Test("What defining did is said in words")
    func whatDefiningDidIsSaid() throws {
        #expect(try CapabilitiesConsole.definedSaid(Self.value("""
        {"did": "defined", "capability": "money-rounding", "place": "app/money.py::round_money",
         "fingerprint": "f1-0123456789ab", "written": true, "waits_for_seal": true}
        """)) == "app/money.py::round_money is the standard way of money-rounding, a capability of the folder's own, by its fingerprint f1-0123456789ab. Nothing is enforced yet: Make This the Standard in Capabilities enforces it. It waits for sign-off")
        #expect(try CapabilitiesConsole.definedSaid(Self.value("""
        {"did": "sanctioned", "capability": "http", "place": "app/net/client.py::request", "written": false}
        """)) == "app/net/client.py::request is the standard way of http. It was so already. Nothing is enforced yet: Make This the Standard in Capabilities enforces it")
    }
}
