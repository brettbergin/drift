import Foundation

// The gate and the seal, as the Flow Console asks them: through the
// app's own `Contents/Helpers/drift-check` (docs/gate.md), run in the
// folder, its JSON read as `Assertions.GateStatus` and
// `Assertions.SealStatus`. No text of it is parsed but for the one line
// that says a seal stood as it was. Every run blocks, so the console
// runs them off the main thread.
//
// And the engine's side of adopting assertions: the census, what
// choosing a way would write, and accepting a break or taking it back
// (docs/commands.md).

extension Assertions {
    /// What a run of the gate's program came to.
    public struct Ran: Equatable, Sendable {
        public var exit: Int32
        public var out: String
        public var err: String

        public init(exit: Int32, out: String, err: String) {
            self.exit = exit
            self.out = out
            self.err = err
        }

        /// What it said went wrong: standard error, else what it printed,
        /// else its exit.
        public var why: String {
            let err = err.trimmingCharacters(in: .whitespacesAndNewlines)
            if !err.isEmpty { return err }
            let out = out.trimmingCharacters(in: .whitespacesAndNewlines)
            return out.isEmpty ? "drift-check stopped with \(exit)" : out
        }
    }

    private static func decode<T: Decodable>(_ text: String, as _: T.Type = T.self) -> T? {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(T.self, from: Data(text.utf8))
    }

    /// How the gate stands, from `gate status --json`: 0 all in place, 1
    /// not, 2 with no repository named, in no checkout; anything else,
    /// failed, with what it said.
    public static func gate(_ ran: Ran) -> Gate {
        let status: GateStatus? = decode(ran.out)
        switch (ran.exit, status) {
        case let (0, status?), let (1, status?): return .status(status)
        case let (2, status?) where status.repository == nil: return .noRepository
        default: return .failed(ran.why)
        }
    }

    /// How the seal stands, from `gate seal --status --json`: 0 sealed
    /// or not sealing, 1 not sealed; anything else, failed.
    public static func seal(_ ran: Ran) -> Seal {
        guard ran.exit == 0 || ran.exit == 1, let status: SealStatus = decode(ran.out) else { return .failed(ran.why) }
        return .status(status)
    }

    /// What sealing from the window came to.
    public enum Sealed: Equatable, Sendable {
        /// Sealed, or it stood: what the status line says, and the
        /// warning to show, if the key asks nothing.
        case done(said: String, warning: String?)
        /// It could not: what to show, under `heading`.
        case failed(heading: String, body: String)
    }

    /// What sealing came to, from its run and the seal's status read
    /// again after it. `owners` is whether the run wrote the owners file.
    public static func sealed(_ ran: Ran, starting: Bool, after: Seal, owners: Bool) -> Sealed {
        guard ran.exit == 0 else {
            return .failed(heading: starting ? "Signing off was not started" : "Not signed off", body: sealFailed(ran.why, starting: starting))
        }
        let warning = ran.err.split(separator: "\n").first { $0.hasPrefix("drift gate seal: warning:") }
            .map { $0.dropFirst("drift gate seal: warning:".count).trimmingCharacters(in: .whitespaces) }
        var signer = "an owner"
        var at = "no time said"
        var serial = "?"
        if case let .status(status) = after {
            signer = status.signer ?? signer
            at = status.at ?? at
            serial = status.serial.map(String.init) ?? serial
        }
        if ran.out.hasPrefix("drift gate seal: already sealed") {
            return .done(said: "Already signed off by \(signer) (\(at)): nothing changed since", warning: nil)
        }
        return .done(
            said: "Signed off by \(signer) (number \(serial)). Commit .drift/seal\(owners ? " and .drift/owners" : "") with the change it signs off",
            warning: warning
        )
    }

    /// What the check of the commits that went round the gate came to:
    /// the status line, and what each that does not pass said.
    public static func checkedRound(_ ran: Ran) -> (said: String, failing: [String])? {
        guard ran.exit == 0 || ran.exit == 1, let status: GateStatus = decode(ran.out) else { return nil }
        let failing = status.unchecked.compactMap { commit in
            commit.said.map { "Commit \(commit.commit.prefix(12))  \(commit.subject)\n\($0)" }
        }
        if failing.isEmpty { return ("Every commit that went around the commit check passes, and is entered", []) }
        return ("\(failing.count) of the commits that went around the commit check do not pass", failing)
    }

    /// Runs the gate's program in folders: what blocks, to be called off
    /// the main thread.
    public struct GateHelper: Sendable {
        /// The app's `drift-check`.
        public var program: String
        /// More of the environment it runs in: a test's own git settings.
        public var environment: [String: String]

        public init(program: String, environment: [String: String] = [:]) {
            self.program = program
            self.environment = environment
        }

        /// The helper of the app at `app`, if it has one.
        public static func of(app: URL) -> GateHelper? {
            let program = app.appendingPathComponent("Contents/Helpers/drift-check").path
            return FileManager.default.isExecutableFile(atPath: program) ? GateHelper(program: program) : nil
        }

        /// Runs it with `arguments` in `folder`, with nothing to read
        /// from, and a key's passphrase asked by the askpass program or
        /// the agent, never at a terminal.
        public func run(_ arguments: [String], in folder: String) -> Ran {
            Assertions.run(program, arguments, in: folder, environment: environment.merging(["SSH_ASKPASS_REQUIRE": "force"]) { $1 })
        }

        /// How the gate stands in `folder`. The program its hooks name,
        /// where that is another than this one, is asked whether it can
        /// run the gate: `gate status` sees only that it is there.
        public func status(of folder: String) -> Gate {
            let stands = gate(run(["gate", "status", "--json"], in: folder))
            guard case var .status(status) = stands else { return stands }
            var asked = [program: true]
            for (index, hook) in status.hooks.enumerated() where hook.state == "drift" && hook.programPresent {
                guard let named = hook.program else { continue }
                let runs = asked[named] ?? Assertions.runsGate(named, environment: environment)
                asked[named] = runs
                status.hooks[index].programRunsGate = runs
            }
            if status.hooks.contains(where: { !$0.programRunsGate }) {
                status.inPlace = false
                status.ok = false
            }
            return .status(status)
        }

        public func seal(of folder: String) -> Seal {
            Assertions.seal(run(["gate", "seal", "--status", "--json"], in: folder))
        }
    }

    /// Whether `program`, a drift command or a `drift-check`, can run the
    /// gate. One from before it takes `gate` for a file to open, and
    /// fails.
    public static func runsGate(_ program: String, environment: [String: String] = [:]) -> Bool {
        run(program, ["gate", "--help"], in: "/", environment: environment).exit == 0
    }

    /// Runs `program` with `arguments` in `folder` and waits for it.
    public static func run(_ program: String, _ arguments: [String], in folder: String, environment: [String: String] = [:]) -> Ran {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: program)
        process.arguments = arguments
        process.currentDirectoryURL = URL(fileURLWithPath: folder)
        process.environment = ProcessInfo.processInfo.environment.merging(environment) { $1 }
        let out = Pipe()
        let err = Pipe()
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = out
        process.standardError = err
        do {
            try process.run()
        } catch {
            return Ran(exit: -1, out: "", err: "\(program) could not be run: \(error.localizedDescription)")
        }
        // Read both as it runs, so that neither fills and holds it up.
        let group = DispatchGroup()
        nonisolated(unsafe) var errData = Data()
        group.enter()
        DispatchQueue.global().async {
            errData = err.fileHandleForReading.readDataToEndOfFile()
            group.leave()
        }
        let outData = out.fileHandleForReading.readDataToEndOfFile()
        group.wait()
        process.waitUntilExit()
        return Ran(
            exit: process.terminationStatus, out: String(decoding: outData, as: UTF8.self), err: String(decoding: errData, as: UTF8.self)
        )
    }

    /// What git says `key` is in `folder` (`user.name`), if anything.
    /// Blocks.
    public static func gitConfig(_ key: String, in folder: String, environment: [String: String] = [:]) -> String? {
        let ran = run("/usr/bin/env", ["git", "config", "--get", key], in: folder, environment: environment)
        let value = ran.out.trimmingCharacters(in: .whitespacesAndNewlines)
        return ran.exit == 0 && !value.isEmpty ? value : nil
    }
}

extension Workspace {
    /// Sets a census of the folder going (`flow.census_start`), in place
    /// of any it had. Its number.
    public func startCensus() throws(EngineError) -> UInt64 {
        struct Arguments: Encodable { var workspace: UInt64 }
        struct Started: Decodable { var census: UInt64 }
        let started: Started = try session.run(.flowCensusStart, Arguments(workspace: id))
        return started.census
    }

    private struct Census: Encodable { var census: UInt64 }

    /// How the census is getting on, and what it found once done.
    public func pollCensus(_ census: UInt64) throws(EngineError) -> Assertions.Census {
        try session.run(.flowCensusPoll, Census(census: census))
    }

    /// Calls the census off.
    public func cancelCensus(_ census: UInt64) {
        _ = try? session.run(.flowCensusCancel, Census(census: census), as: Nothing.self)
    }

    /// Does not return until the census is over. For tests.
    public func waitForCensus(_ census: UInt64) throws(EngineError) {
        let _: Nothing = try session.run(.flowCensusWait, Census(census: census))
    }

    /// What making `places` the only ones the calls of `kind` are made
    /// in would write, and break. Nothing is written.
    public func propose(census: UInt64, kind: String, places: [String]) throws(EngineError) -> Assertions.Proposal {
        struct Arguments: Encodable {
            var census: UInt64
            var kind: String
            var places: [String]
        }
        return try session.run(.flowCensusPropose, Arguments(census: census, kind: kind, places: places))
    }

    /// What accepting or taking back breaks did.
    public struct AcceptedAnswer: Decodable, Equatable, Sendable {
        public var path: String
        /// How many entries `flow.accept` wrote.
        public var written: Int?
        /// The fingerprints `flow.unaccept` took out.
        public var removed: [String]?
        public var waitsForSeal: Bool
    }

    /// Accepts `breaks` in the folder's `.drift/accepted.toml`, for `why`,
    /// by `by` (`flow.accept`).
    @discardableResult
    public func accept(_ breaks: [Assertions.AcceptBreak], why: String, by: String) throws(EngineError) -> AcceptedAnswer {
        try session.run(.flowAccept, Assertions.AcceptArguments(workspace: id, breaks: breaks, why: why, by: by))
    }

    /// Takes back the accepted breaks of `fingerprints` (`flow.unaccept`).
    @discardableResult
    public func unaccept(_ fingerprints: [String]) throws(EngineError) -> AcceptedAnswer {
        struct Arguments: Encodable {
            var workspace: UInt64
            var fingerprints: [String]
        }
        return try session.run(.flowUnaccept, Arguments(workspace: id, fingerprints: fingerprints))
    }
}
