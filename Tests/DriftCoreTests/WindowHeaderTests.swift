import Foundation
import Testing
@testable import DriftCore

/// The window's header, held to the gate's JSON as docs/gate.md writes
/// it and to git's head as the engine gives it. The same cases as drift
/// for Linux's (`linux/crates/drift-shell/src/header.rs`), so that both
/// shells' headers say the same.
@Suite("Window header")
struct WindowHeaderTests {
    private static func ran(_ exit: Int32, _ out: String, err: String = "") -> Assertions.Ran {
        Assertions.Ran(exit: exit, out: out, err: err)
    }

    private static let requirement = """
    {"name": "One way to encrypt", "from": "", "to": "", "through": null, "message": null, "broken": 1,
     "calls": "cipher", "only_in": ["app/security/crypto.py"]}
    """

    private static func report(exit: Int, requirements: String = requirement, breaks: String = "[]", seal: String = "null") -> String {
        """
        {"schema": 1, "drift": "0.1.62", "folder": "/r", "mode": "worktree", "commit": null,
         "base": {"rev": "HEAD", "commit": "4f1e", "kept": true},
         "requirements": [\(requirements)],
         "counts": {"broken": 1, "reported": 1, "blocking": 1, "existing": 0, "accepted": 0, "not_sure": 0},
         "breaks": \(breaks), "not_sure": [], "truncated": false, "seal": \(seal),
         "problems": [], "notes": [], "exit": \(exit)}
        """
    }

    private static func broken(_ status: String, file: String = "app/billing/export.py", line: Int = 5) -> String {
        """
        {"requirement": "One way to encrypt", "message": null, "said": "One way to encrypt: Fernet is called outside its one way",
         "fingerprint": "b81b", "status": "\(status)", "uncertain": false, "by": "call", "only_here": null,
         "file": "\(file)", "line": \(line), "column": 12, "end_line": \(line), "end_column": 18,
         "steps": [], "sanctioned": null, "accepted": null}
        """
    }

    @Test("A tree that violates nothing new passes; what was violated before or is allowed does not count")
    func passes() {
        let gate = WindowHeader.gate(Self.ran(0, Self.report(exit: 0, breaks: "[\(Self.broken("existing")), \(Self.broken("accepted"))]")))
        #expect(gate == .passes)
        let light = gate.light
        #expect(light.tone == .good)
        #expect(light.label == "passes")
        #expect(light.tip == "Every rule holds: a commit of the working tree would pass the commit check")
    }

    @Test("What a commit would be refused for is counted and listed, each where it is")
    func refused() {
        let breaks = "[\(Self.broken("blocking")), \(Self.broken("existing")), \(Self.broken("blocking", file: "app/x.py", line: 9))]"
        let gate = WindowHeader.gate(Self.ran(1, Self.report(exit: 1, breaks: breaks)))
        let reasons = [
            WindowHeader.Reason(said: "One way to encrypt: Fernet is called outside its one way", file: "app/billing/export.py", line: 5, column: 12),
            WindowHeader.Reason(said: "One way to encrypt: Fernet is called outside its one way", file: "app/x.py", line: 9, column: 12),
        ]
        #expect(gate == .refused(reasons))
        #expect(gate.light.tone == .bad)
        #expect(gate.light.label == "2 refused")
        #expect(gate.light.tip == "A commit of the working tree would be refused, for 2 things: click to see them")
        #expect(reasons[0].place == "app/billing/export.py:5")
    }

    @Test("Rules that are not signed off refuse a commit too, and say how to sign them off")
    func unsealed() {
        let seal = """
        {"state": "unsealed", "signer": null, "at": null, "serial": null, "blocks": false,
         "why": "the assertions changed since they were sealed", "files": [".drift/flow.toml"], "changes": [],
         "since": null, "first_use": false, "pinned": false, "how": "drift gate seal"}
        """
        let gate = WindowHeader.gate(Self.ran(0, Self.report(exit: 0, seal: seal)))
        #expect(gate == .refused([WindowHeader.Reason(said: "Not signed off: the assertions changed since they were sealed (drift gate seal)", file: ".drift/flow.toml", line: nil, column: nil)]))
        #expect(gate.light.label == "1 refused")
        #expect(gate.light.tip == "A commit of the working tree would be refused, for 1 thing: click to see it")

        let sealed = seal.replacingOccurrences(of: "\"unsealed\"", with: "\"sealed\"")
        #expect(WindowHeader.gate(Self.ran(0, Self.report(exit: 0, seal: sealed))) == .passes)
        let none = seal.replacingOccurrences(of: "\"unsealed\"", with: "\"none\"")
        #expect(WindowHeader.gate(Self.ran(0, Self.report(exit: 0, seal: none))) == .passes)
    }

    /// The report with `leftOut` as its `left_out`.
    private static func report(exit: Int, leftOut: String) -> String {
        report(exit: exit).replacingOccurrences(of: #""truncated": false,"#, with: #""truncated": false, "left_out": \#(leftOut),"#)
    }

    @Test("A file not checked that the signed off rules hold refuses a commit too, with no violation")
    func notChecked() {
        let leftOut = """
        {"of": "folder", "files": 2, "not_checked": 2,
         "by_rule": {"encoding": 1, "size": 1, "language": 0, "unknown": 0},
         "blocking": [{"file": "app/billing/ping.py", "rule": "encoding"}, {"file": "app/big.py", "rule": "size"}],
         "listed": [], "judged": []}
        """
        let gate = WindowHeader.gate(Self.ran(1, Self.report(exit: 1, leftOut: leftOut)))
        #expect(gate == .refused([
            WindowHeader.Reason(
                said: "Not checked (encoding): [check] in .drift/flow.toml says a file drift did not read blocks",
                file: "app/billing/ping.py", line: nil, column: nil
            ),
            WindowHeader.Reason(
                said: "Not checked (size): [check] in .drift/flow.toml says a file drift did not read blocks",
                file: "app/big.py", line: nil, column: nil
            ),
        ]))
        #expect(gate.light.tone == .bad)
        #expect(gate.light.label == "2 refused")
        #expect(gate.reasons[0].place == "app/billing/ping.py")
    }

    @Test("What was left out and blocks nothing, and a report from before either was said, pass as they did")
    func leftOutThatBlocksNothing() {
        // Files left out, none of them blocking.
        let none = #"{"of": "folder", "files": 3, "not_checked": 3, "by_rule": {"language": 3}, "blocking": [], "listed": [], "judged": []}"#
        #expect(WindowHeader.gate(Self.ran(0, Self.report(exit: 0, leftOut: none))) == .passes)
        // A drift that says `left_out` and no `blocking` in it.
        let before = #"{"of": "folder", "files": 3, "by_rule": {"generated": 3}, "listed": [], "judged": []}"#
        #expect(WindowHeader.gate(Self.ran(0, Self.report(exit: 0, leftOut: before))) == .passes)
        #expect(WindowHeader.gate(Self.ran(0, Self.report(exit: 0, leftOut: "null"))) == .passes)
        // One that says no `left_out` at all.
        #expect(WindowHeader.gate(Self.ran(0, Self.report(exit: 0))) == .passes)
        // What this drift does not know of a report is not held against it.
        let later = Self.report(exit: 0).replacingOccurrences(of: #""truncated": false,"#, with: #""truncated": false, "check": {"truncated": "block", "unread": "say"},"#)
        #expect(WindowHeader.gate(Self.ran(0, later)) == .passes)
    }

    @Test("A check cut short that the signed off rules hold refuses a commit too")
    func cutShort() {
        let gate = WindowHeader.gate(Self.ran(3, Self.report(exit: 3)))
        #expect(gate == .refused([WindowHeader.Reason(
            said: "The check stopped at a bound before it could say ([look] in .drift/flow.toml), and [check] truncated there says that blocks",
            file: ".drift/flow.toml", line: nil, column: nil
        )]))
        #expect(gate.light.tone == .bad)
        #expect(gate.light.label == "1 refused")
        // With what else refuses it, after them, as drift for Linux lists it.
        let both = WindowHeader.gate(Self.ran(3, Self.report(exit: 3, breaks: "[\(Self.broken("blocking"))]")))
        #expect(both.reasons.count == 2)
        #expect(both.reasons[0].place == "app/billing/export.py:5")
        #expect(both.reasons[1].said.hasPrefix("The check stopped at a bound"))
        // A 3 with nothing of a report is still a check that was not made.
        #expect(WindowHeader.gate(Self.ran(3, "", err: "drift check: no\n")) == .cannotCheck("drift check: no"))
    }

    @Test("A folder that has no rules has nothing for the commit check to hold")
    func nothingAsserted() {
        let gate = WindowHeader.gate(Self.ran(0, Self.report(exit: 0, requirements: "")))
        #expect(gate == .nothingAsserted)
        #expect(gate.light.tone == .quiet)
        #expect(gate.light.label == "no rules")
    }

    @Test("A check that could not be made says why, from what it printed")
    func cannotCheck() {
        let gate = WindowHeader.gate(Self.ran(2, "", err: "drift check: .drift/flow.toml: expected `=`\nmore\n"))
        #expect(gate == .cannotCheck("drift check: .drift/flow.toml: expected `=`"))
        #expect(gate.light.tone == .warn)
        #expect(gate.light.label == "can't check")
        #expect(gate.light.tip == "The commit check could not check this folder: drift check: .drift/flow.toml: expected `=`")
        // What is not its JSON, even with a 0, is not believed.
        #expect(WindowHeader.gate(Self.ran(0, "not json")) == .cannotCheck("not json"))
    }

    @Test("While it is checking, and before, the light says so")
    func checking() {
        #expect(WindowHeader.Gate.checking.light == WindowHeader.Light(tone: .quiet, label: "checking", tip: "The commit check is checking the working tree"))
    }

    @Test("The branch, and how far it is from what it follows, by arrows")
    func branch() {
        #expect(WindowHeader.branch(Git.Head(commit: "4f1e2a3b9", branch: "main")) == "main")
        #expect(WindowHeader.branch(Git.Head(commit: "4f1e2a3b9", branch: "main", upstream: "origin/main", ahead: 2, behind: 1)) == "main \u{2191}2 \u{2193}1")
        #expect(WindowHeader.branch(Git.Head(commit: "4f1e2a3b9", branch: "fix", upstream: "origin/fix", ahead: 0, behind: 3)) == "fix \u{2193}3")
        #expect(WindowHeader.branch(Git.Head(commit: "4f1e2a3b9")) == "at 4f1e2a3")
        #expect(WindowHeader.branch(Git.Head(branch: "main")) == "main, no commits")
    }

    @Test("The folders: the one in front, and how many more")
    func folders() {
        #expect(WindowHeader.folders([], front: nil) == nil)
        #expect(WindowHeader.folders(["drift"], front: "drift") == "drift")
        #expect(WindowHeader.folders(["drift", "ghostgrid", "notes"], front: "ghostgrid") == "ghostgrid +2")
        #expect(WindowHeader.folders(["drift", "ghostgrid"], front: nil) == "drift +1")
    }

    @Test("The commit check is asked of the working tree against HEAD, as JSON")
    func arguments() {
        #expect(WindowHeader.checkArguments(folder: "/r") == ["check", "/r", "--base", "HEAD", "--format", "json"])
    }
}
