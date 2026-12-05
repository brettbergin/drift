import Foundation

// The features drift starts by itself. A features folder holds a
// folder for each, and each has a feature.toml that says how to run
// it, as `make feature` writes one:
//
//     id = "todo"
//     run = ["python3", "todo.py"]
//
//     [settings]
//     greeting = "hello"
//
// drift runs that from the feature's folder when it starts listening,
// with `DRIFT_SOCKET` saying where; starts it again if it stops, a
// little later each time it stops at once; and stops it when drift
// stops. The folder is read again when it changes. What a feature
// adds, it adds by connecting, as any program does (docs/extending.md).
// Its settings are what `[settings]` declares, with what the settings
// file gives in their place under `[features.<id>]`.

/// A feature drift starts: what it is called, where it is, and how it
/// is run.
public struct FeatureProgram: Equatable, Sendable {
    /// Its folder's name.
    public var name: String
    public var folder: URL
    /// The program and its arguments, run from `folder`. The program is
    /// looked for on the search path unless it is a path.
    public var run: [String]
    /// What it calls itself when it connects: `id` in its
    /// feature.toml, or its folder's name. Its settings are under it.
    public var id: String
    /// The settings it declares, each with what it is unless the
    /// settings file says otherwise.
    public var settings: [String: TOMLValue]
    /// What it may ask of drift: what `permissions` in its feature.toml
    /// lists. Nil if the file says nothing of it, which allows it
    /// everything, as a feature was before there was anything to say.
    public var permissions: Set<Control.Permission>?
    /// What it is to give drift to be known by (`connection.identify`),
    /// handed to it as `DRIFT_TOKEN`. Nil until drift gives it one.
    public var token: String?

    public init(name: String, folder: URL, run: [String], id: String? = nil, settings: [String: TOMLValue] = [:],
        permissions: Set<Control.Permission>? = nil
    ) {
        self.name = name
        self.folder = folder
        self.run = run
        self.id = id ?? name
        self.settings = settings
        self.permissions = permissions
    }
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
            var id = name
            if case let .string(said)? = file.entries.first(where: { $0.path == "id" })?.value, !said.isEmpty { id = said }
            var settings: [String: TOMLValue] = [:]
            for entry in file.entries where entry.path.hasPrefix("settings.") {
                settings[String(entry.path.dropFirst("settings.".count))] = entry.value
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
            programs.append(FeatureProgram(
                name: name, folder: folder, run: run, id: id, settings: settings, permissions: permissions
            ))
        }
        return (programs, problems)
    }

    /// Watches the folder, and says when anything in it changed: a
    /// feature put in, taken out, or its feature.toml written. Until
    /// the folder is there, the nearest folder above it that is, is
    /// watched, so that making it is noticed. `onChange` is called on
    /// `queue`.
    public func watch(queue: DispatchQueue = .main, onChange: @escaping @Sendable () -> Void) -> DirectoryWatcher? {
        var watched = directory.standardizedFileURL
        var isDirectory: ObjCBool = false
        while !(FileManager.default.fileExists(atPath: watched.path, isDirectory: &isDirectory) && isDirectory.boolValue),
              watched.path != "/" {
            watched = watched.deletingLastPathComponent()
        }
        return DirectoryWatcher(directories: [watched.resolvingSymlinksInPath()], queue: queue, onChange: onChange)
    }
}

/// Features' settings: what each declares in its feature.toml, with
/// what the settings file gives in its place.
public enum FeatureSettings {
    /// Something in the settings file that is not a feature's setting.
    public struct Problem: Equatable, Sendable {
        /// The line it is on, counted from 1.
        public var line: Int
        public var message: String
    }

    /// Each feature's settings, by its id. A feature of `programs` has
    /// what it declares, and in the place of each what `file` gives
    /// under `[features.<id>]`, if that is the kind of thing the
    /// declared one is; what is not, and what it does not declare, is
    /// a problem and is left out. A feature that is not of `programs`
    /// (one a person runs by hand) declares nothing drift can read,
    /// and has what the file gives it, as it is.
    public static func resolve(
        programs: [FeatureProgram], file: TOMLDocument?
    ) -> (settings: [String: [String: JSONValue]], problems: [Problem]) {
        var settings: [String: [String: JSONValue]] = [:]
        var declared: [String: [String: TOMLValue]] = [:]
        for program in programs where !program.settings.isEmpty {
            declared[program.id] = program.settings
            settings[program.id] = program.settings.mapValues(json)
        }
        var problems: [Problem] = []
        for entry in file?.entries ?? [] where entry.path.hasPrefix("features.") {
            let parts = entry.path.dropFirst("features.".count).split(separator: ".", maxSplits: 1).map(String.init)
            guard parts.count == 2 else { continue }
            let (feature, key) = (parts[0], parts[1])
            guard let declares = declared[feature] else {
                settings[feature, default: [:]][key] = json(entry.value)
                continue
            }
            guard let standard = declares[key] else {
                problems.append(Problem(line: entry.line, message: "the feature \(feature) has no setting named \(key)"))
                continue
            }
            guard kind(standard) == kind(entry.value) else {
                problems.append(Problem(
                    line: entry.line, message: "features.\(feature).\(key) is \(kind(standard)), as its feature.toml has it"
                ))
                continue
            }
            settings[feature]?[key] = json(entry.value)
        }
        return (settings, problems)
    }

    /// What kind of thing a value is, in words.
    private static func kind(_ value: TOMLValue) -> String {
        switch value {
        case .string: "words in quotes"
        case .integer, .float: "a number"
        case .boolean: "true or false"
        case .array: "a list"
        }
    }

    /// A value as a feature is told it.
    private static func json(_ value: TOMLValue) -> JSONValue {
        switch value {
        case let .string(text): .string(text)
        case let .integer(number): .number(Double(number))
        case let .float(number): .number(number)
        case let .boolean(flag): .bool(flag)
        case let .array(values): .array(values.map(json))
        }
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

    /// Takes `programs` as the features there are now: one that is new
    /// is started, one that is no longer there is stopped, and one
    /// that is to be run another way is stopped and run that way. One
    /// that is as it was is left as it is, running or waiting.
    public func update(programs: [FeatureProgram]) {
        let updating = { [self] in
            let wanted = Dictionary(programs.map { ($0.name, $0) }) { first, _ in first }
            for (name, feature) in features where wanted[name]?.run != feature.program.run || wanted[name]?.folder != feature.program.folder {
                // Its ending is not heard of: it is not this feature's
                // process any more.
                feature.process?.terminate()
                features[name] = nil
            }
            for name in wanted.keys.sorted() {
                guard let program = wanted[name] else { continue }
                if features[name] != nil {
                    features[name]?.program = program
                } else {
                    features[name] = Running(program: program, wait: backoff.first)
                    if !stopped { launch(name) }
                }
            }
        }
        if DispatchQueue.getSpecific(key: Self.onQueue) == ObjectIdentifier(self) {
            updating()
        } else {
            queue.sync(execute: updating)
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
