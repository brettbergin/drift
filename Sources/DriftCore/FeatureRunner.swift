import Foundation

// The features drift starts by itself. A features folder holds a
// folder for each, and each has a feature.toml that says how to run
// it, as `make feature` writes one:
//
//     run = ["python3", "todo.py"]
//
// drift runs that from the feature's folder when it starts listening,
// with `DRIFT_SOCKET` saying where; starts it again if it stops, a
// little later each time it stops at once; and stops it when drift
// stops. What a feature adds, it adds by connecting, as any program
// does (docs/extending.md).

/// A feature drift starts: what it is called, where it is, and how it
/// is run.
public struct FeatureProgram: Equatable, Sendable {
    /// Its folder's name.
    public var name: String
    public var folder: URL
    /// The program and its arguments, run from `folder`. The program is
    /// looked for on the search path unless it is a path.
    public var run: [String]
    /// What it may ask of drift: what `permissions` in its feature.toml
    /// lists. Nil if the file says nothing of it, which allows it
    /// everything, as a feature was before there was anything to say.
    public var permissions: Set<Control.Permission>?
    /// What it is to give drift to be known by (`connection.identify`),
    /// handed to it as `DRIFT_TOKEN`. Nil until drift gives it one.
    public var token: String?
}

/// Where the features drift starts are: a folder of them.
public struct FeatureFolder: Equatable, Sendable {
    /// Names the folder outright, for tests and for trying a feature out.
    public static let overrideVariable = "DRIFT_FEATURES_DIR"

    /// A feature that cannot be started, and why.
    public struct Problem: Equatable, Sendable {
        public var name: String
        public var message: String
    }

    public var directory: URL

    public init(directory: URL) {
        self.directory = directory
    }

    /// `$DRIFT_FEATURES_DIR`, else `features` in drift's config folder
    /// (`~/.config/drift/features`), beside the keys file.
    public static func locate(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        homeDirectory: URL = FileManager.default.homeDirectoryForCurrentUser
    ) -> FeatureFolder {
        if let override = environment[overrideVariable], !override.isEmpty {
            return FeatureFolder(directory: URL(fileURLWithPath: override, isDirectory: true))
        }
        let config = DriftConfigLocation.locate(environment: environment, homeDirectory: homeDirectory)
        return FeatureFolder(directory: config.directory.appendingPathComponent("features", isDirectory: true))
    }

    /// The features in the folder, in order of name, and what is wrong
    /// with those that cannot be run. A folder with no feature.toml is
    /// not a feature, and is passed over; so is the folder that is not
    /// there.
    public func programs() -> (programs: [FeatureProgram], problems: [Problem]) {
        let manager = FileManager.default
        let names = (try? manager.contentsOfDirectory(atPath: directory.path)) ?? []
        var programs: [FeatureProgram] = []
        var problems: [Problem] = []
        for name in names.sorted() {
            let folder = directory.appendingPathComponent(name, isDirectory: true)
            var isDirectory: ObjCBool = false
            guard manager.fileExists(atPath: folder.path, isDirectory: &isDirectory), isDirectory.boolValue else { continue }
            let manifest = folder.appendingPathComponent("feature.toml")
            guard let data = try? Data(contentsOf: manifest) else { continue }
            let file = TOMLDocument.parse(String(decoding: data, as: UTF8.self))
            if let wrong = file.diagnostics.first {
                problems.append(Problem(name: name, message: "feature.toml:\(wrong.line): \(wrong.message), so it has no run"))
                continue
            }
            var run: [String] = []
            if case let .array(words)? = file.entries.first(where: { $0.path == "run" })?.value {
                run = words.compactMap { word in
                    if case let .string(text) = word { text } else { nil }
                }
                if run.count != words.count { run = [] }
            }
            guard let program = run.first, !program.isEmpty else {
                problems.append(Problem(
                    name: name, message: "feature.toml does not say how to run it: run = [\"program\", \"argument\", ...]"
                ))
                continue
            }
            // What it is allowed (docs/extending.md, Permissions).
            var permissions: Set<Control.Permission>?
            if let said = file.entries.first(where: { $0.path == "permissions" })?.value {
                switch Control.Permission.read(said) {
                case let .success(read):
                    permissions = read
                case let .failure(wrong):
                    problems.append(Problem(name: name, message: "feature.toml: \(wrong.message)"))
                    continue
                }
            }
            programs.append(FeatureProgram(name: name, folder: folder, run: run, permissions: permissions))
        }
        return (programs, problems)
    }
}

/// Runs the features drift starts, for as long as drift wants them.
///
/// One that stops is started again: at once if it had run a while, and
/// otherwise after a wait that doubles each time it stops at once, up
/// to a longest. That one stopped at once, or could not be run, is
/// said once (`onFailure`), with what it last wrote to its standard
/// error; drift goes on trying.
///
/// Everything it does is done on `queue`, and `onFailure` is called
/// there.
public final class FeatureRunner: @unchecked Sendable {
    /// How long to wait before starting a feature again.
    public struct Backoff: Equatable, Sendable {
        /// After it first stops at once.
        public var first: TimeInterval
        /// The most it is waited for.
        public var longest: TimeInterval
        /// How long a feature has to run to be said to have started:
        /// one that stops later is started again at once.
        public var steady: TimeInterval

        public init(first: TimeInterval = 1, longest: TimeInterval = 60, steady: TimeInterval = 10) {
            self.first = first
            self.longest = longest
            self.steady = steady
        }
    }

    /// A feature, and how it is getting on.
    private struct Running {
        var program: FeatureProgram
        var process: Process?
        var startedAt = Date()
        /// What it waits before it is next started, if it stops at once.
        var wait: TimeInterval
        /// Whether its not starting has been said.
        var said = false
        /// The end of what it has written to its standard error.
        var complaint = Data()
    }

    private let socket: String
    private let environment: [String: String]
    private let backoff: Backoff
    private let queue: DispatchQueue
    private var features: [String: Running] = [:]
    private var stopped = true

    /// Called, on `queue`, with a feature's name and why, when it does
    /// not start: once for each.
    public var onFailure: (String, String) -> Void = { _, _ in }

    /// Each wait before a feature was started again, in order: for a
    /// test to see.
    var waits: [TimeInterval] {
        queue.sync { recordedWaits }
    }

    private var recordedWaits: [TimeInterval] = []

    /// Runs `programs`, telling each that drift listens at `socket`.
    /// Each is given `environment` as well.
    public init(
        programs: [FeatureProgram], socket: String, environment: [String: String], backoff: Backoff = Backoff(),
        queue: DispatchQueue = .main
    ) {
        self.socket = socket
        self.environment = environment
        self.backoff = backoff
        self.queue = queue
        for program in programs {
            features[program.name] = Running(program: program, wait: backoff.first)
        }
    }

    deinit {
        for feature in features.values { feature.process?.terminate() }
    }

    /// The process of each feature that is running, by its name.
    public var processIDs: [String: Int32] {
        let read = { self.features.compactMapValues { $0.process?.processIdentifier } }
        return DispatchQueue.getSpecific(key: Self.onQueue) == ObjectIdentifier(self) ? read() : queue.sync(execute: read)
    }

    private static let onQueue = DispatchSpecificKey<ObjectIdentifier>()

    /// Starts every feature.
    public func start() {
        queue.setSpecific(key: Self.onQueue, value: ObjectIdentifier(self))
        queue.async { [self] in
            stopped = false
            for name in features.keys.sorted() { launch(name) }
        }
    }

    /// Stops every feature, and starts none again. Done when it
    /// returns, unless it is called on `queue`, when it is done there.
    public func stop() {
        let stopping = { [self] in
            stopped = true
            for (name, feature) in features {
                feature.process?.terminate()
                features[name]?.process = nil
            }
        }
        if DispatchQueue.getSpecific(key: Self.onQueue) == ObjectIdentifier(self) {
            stopping()
        } else {
            queue.sync(execute: stopping)
        }
    }

    /// Says, once, that `name` did not start.
    private func failed(_ name: String, _ why: String) {
        guard let feature = features[name], !feature.said else { return }
        features[name]?.said = true
        onFailure(name, why)
    }

    /// Starts the feature `name`.
    private func launch(_ name: String) {
        guard !stopped, let feature = features[name], feature.process == nil else { return }
        let process = Process()
        // Looked for on the search path it is given, as a shell would.
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = feature.program.run
        process.currentDirectoryURL = feature.program.folder
        var told = environment.merging(["DRIFT_SOCKET": socket]) { _, ours in ours }
        // Its own token, and never one drift itself was started with.
        told[Control.tokenVariable] = feature.program.token
        process.environment = told
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = FileHandle.nullDevice
        // What it writes to its standard error is read as it comes, so
        // that it never waits on drift to write more.
        let complaints = Pipe()
        process.standardError = complaints
        let allRead = DispatchSemaphore(value: 0)
        let runner = Weakly(self)
        complaints.fileHandleForReading.readabilityHandler = { [queue] handle in
            let data = handle.availableData
            guard !data.isEmpty else {
                handle.readabilityHandler = nil
                allRead.signal()
                return
            }
            queue.async { runner.held?.heard(data, from: name, process: process) }
        }
        process.terminationHandler = { [queue] ended in
            // What it wrote last is read before it is said to have
            // ended, unless something it started still holds it open.
            _ = allRead.wait(timeout: .now() + 0.5)
            queue.async { runner.held?.ended(name, process: ended) }
        }
        features[name]?.complaint = Data()
        features[name]?.startedAt = Date()
        do {
            try process.run()
            features[name]?.process = process
        } catch {
            failed(name, "\(feature.program.run.joined(separator: " ")) could not be run: \(error.localizedDescription)")
            again(name)
        }
    }

    /// Keeps the end of what `name` wrote to its standard error.
    private func heard(_ data: Data, from name: String, process: Process) {
        guard features[name]?.process === process else { return }
        var complaint = (features[name]?.complaint ?? Data()) + data
        if complaint.count > 4096 { complaint = complaint.suffix(4096) }
        features[name]?.complaint = complaint
    }

    /// `name` has stopped: it is started again, unless drift has
    /// stopped it.
    private func ended(_ name: String, process: Process) {
        guard let feature = features[name], feature.process === process else { return }
        features[name]?.process = nil
        guard !stopped else { return }
        if Date().timeIntervalSince(feature.startedAt) >= backoff.steady {
            // It had started: whatever stopped it, it is started again.
            features[name]?.wait = backoff.first
        } else {
            let said = String(decoding: feature.complaint, as: UTF8.self)
                .split(whereSeparator: \.isNewline).last.map { ": \($0)" } ?? ""
            failed(name, "it stopped at once, with status \(process.terminationStatus)\(said)")
        }
        again(name)
    }

    /// Starts `name` again after its wait, and makes its next longer.
    private func again(_ name: String) {
        guard let wait = features[name]?.wait else { return }
        recordedWaits.append(wait)
        features[name]?.wait = min(wait * 2, backoff.longest)
        queue.asyncAfter(deadline: .now() + wait) { [weak self] in self?.launch(name) }
    }
}

/// A runner, as the threads that read and wait on its programs hold it:
/// it may be gone by the time they have something to say.
private final class Weakly: @unchecked Sendable {
    weak var held: FeatureRunner?

    init(_ held: FeatureRunner) {
        self.held = held
    }
}
