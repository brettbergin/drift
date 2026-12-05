import Foundation
import Testing
@testable import DriftCore

/// The features drift starts by itself: a folder of them, each a folder
/// whose feature.toml says how to run it.
@Suite("Features drift starts")
struct FeatureProgramsTests {
    private let home = URL(fileURLWithPath: "/Users/me", isDirectory: true)

    /// A features folder of its own, gone when the test is over.
    private final class Folder {
        // Short: what is started here is told a socket's path, and is
        // run from here.
        let url = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")
        init() throws { try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true) }
        deinit { try? FileManager.default.removeItem(at: url) }

        /// A feature called `name` whose feature.toml says `toml`, with
        /// `files` beside it.
        func feature(_ name: String, _ toml: String?, files: [String: String] = [:]) throws {
            let folder = url.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            if let toml { try Data(toml.utf8).write(to: folder.appendingPathComponent("feature.toml")) }
            for (file, text) in files { try Data(text.utf8).write(to: folder.appendingPathComponent(file)) }
        }

        func read(_ file: String) -> String? {
            try? String(contentsOf: url.appendingPathComponent(file), encoding: .utf8)
        }
    }

    /// What a runner said did not start, as it says it: from its own
    /// queue.
    private final class Heard: @unchecked Sendable {
        private let lock = NSLock()
        private var heard: [(name: String, why: String)] = []

        func add(_ name: String, _ why: String) {
            lock.lock()
            heard.append((name, why))
            lock.unlock()
        }

        var all: [(name: String, why: String)] {
            lock.lock()
            defer { lock.unlock() }
            return heard
        }
    }

    /// Waits until `holds`, for up to ten seconds.
    private func wait(_ what: String, until holds: () -> Bool) {
        let deadline = Date().addingTimeInterval(10)
        while Date() < deadline {
            if holds() { return }
            Thread.sleep(forTimeInterval: 0.01)
        }
        Issue.record("never came about: \(what)")
    }

    // MARK: Where they are

    @Test("The features folder is beside the keys file, and moves with drift's config; DRIFT_FEATURES_DIR names it outright")
    func whereTheyAre() {
        #expect(FeatureFolder.locate(environment: [:], homeDirectory: home).directory.path == "/Users/me/.config/drift/features")
        #expect(FeatureFolder.locate(environment: ["DRIFT_CONFIG_DIR": "/elsewhere"], homeDirectory: home).directory.path == "/elsewhere/features")
        #expect(FeatureFolder.locate(environment: ["XDG_CONFIG_HOME": "/dots"], homeDirectory: home).directory.path == "/dots/drift/features")
        let named = FeatureFolder.locate(environment: ["DRIFT_FEATURES_DIR": "/scratch/f", "DRIFT_CONFIG_DIR": "/elsewhere"], homeDirectory: home)
        #expect(named.directory.path == "/scratch/f")
        #expect(FeatureFolder.locate(environment: ["DRIFT_FEATURES_DIR": ""], homeDirectory: home).directory.path == "/Users/me/.config/drift/features")
    }

    @Test("Each folder whose feature.toml says how to run it is a feature; what cannot be run is said, and the rest is left alone")
    func reading() throws {
        let folder = try Folder()
        try folder.feature("todo", "id = \"todo\"\nrun = [\"python3\", \"todo.py\"]\n")
        try folder.feature("notes", "run = [\"./notes\"]\n")
        try folder.feature("readme-only", nil, files: ["README.md": "not a feature\n"])
        try folder.feature("no-run", "id = \"no-run\"\n")
        try folder.feature("bad-run", "run = \"python3 x.py\"\n")
        try folder.feature("empty-run", "run = []\n")
        try folder.feature("broken", "run = [\n")
        try Data("a file, not a folder\n".utf8).write(to: folder.url.appendingPathComponent("stray.toml"))

        let found = FeatureFolder(directory: folder.url).programs()
        #expect(found.programs.map(\.name) == ["notes", "todo"])
        #expect(found.programs.first { $0.name == "todo" }?.run == ["python3", "todo.py"])
        #expect(found.programs.first { $0.name == "todo" }?.folder.path == folder.url.appendingPathComponent("todo").path)
        #expect(found.problems.map(\.name) == ["bad-run", "broken", "empty-run", "no-run"])
        for problem in found.problems { #expect(problem.message.contains("run"), "\(problem)") }

        let nowhere = FeatureFolder(directory: folder.url.appendingPathComponent("nothing-here")).programs()
        #expect(nowhere.programs.isEmpty && nowhere.problems.isEmpty, "no folder is no features")
    }

    // MARK: Running them

    @Test("Each is started from its own folder, told where drift listens, and stopped when drift stops")
    func starting() throws {
        let folder = try Folder()
        let script = "echo \"$DRIFT_SOCKET\" > ../$1.said; pwd >> ../$1.said; exec sleep 30\n"
        try folder.feature("one", "run = [\"/bin/sh\", \"start.sh\", \"one\"]\n", files: ["start.sh": script])
        try folder.feature("two", "run = [\"sh\", \"start.sh\", \"two\"]\n", files: ["start.sh": script])
        let found = FeatureFolder(directory: folder.url).programs()
        let runner = FeatureRunner(
            programs: found.programs, socket: "/tmp/drift-x/ctl.sock", environment: ["PATH": "/usr/bin:/bin"], queue: DispatchQueue(label: "features")
        )
        let failures = Heard()
        runner.onFailure = failures.add
        runner.start()
        wait("both to say where they are") { folder.read("one.said")?.split(separator: "\n").count == 2 && folder.read("two.said")?.split(separator: "\n").count == 2 }
        for name in ["one", "two"] {
            let said = (folder.read("\(name).said") ?? "").split(separator: "\n").map(String.init)
            #expect(said.first == "/tmp/drift-x/ctl.sock")
            // /tmp is /private/tmp, said either way.
            #expect(said.last?.hasSuffix(folder.url.lastPathComponent + "/\(name)") == true, "\(said)")
        }
        let started = runner.processIDs
        #expect(started.count == 2)

        runner.stop()
        wait("them to stop") { started.values.allSatisfy { kill($0, 0) != 0 } }
        #expect(runner.processIDs.isEmpty)
        Thread.sleep(forTimeInterval: 0.3)
        #expect(runner.processIDs.isEmpty, "nothing stopped by drift is started again")
        #expect(failures.all.isEmpty)
    }

    @Test("One that stops is started again, a little later each time it stops at once; that it did not start is said once")
    func restarting() throws {
        let folder = try Folder()
        try folder.feature("flaky", "run = [\"/bin/sh\", \"start.sh\"]\n", files: [
            "start.sh": "echo started >> ../flaky.starts; echo 'flaky: no drift here' >&2; exit 3\n",
        ])
        let runner = FeatureRunner(
            programs: FeatureFolder(directory: folder.url).programs().programs, socket: "/tmp/drift-x/ctl.sock",
            environment: [:], backoff: FeatureRunner.Backoff(first: 0.05, longest: 0.2, steady: 5), queue: DispatchQueue(label: "features")
        )
        let failures = Heard()
        runner.onFailure = failures.add
        runner.start()
        wait("it to be started five times") { (folder.read("flaky.starts") ?? "").split(separator: "\n").count >= 5 }
        runner.stop()
        #expect(Array(runner.waits.prefix(4)) == [0.05, 0.1, 0.2, 0.2], "twice as long each time, up to the longest")
        let said = failures.all
        try #require(said.count == 1, "said once: \(said)")
        #expect(said[0].name == "flaky")
        #expect(said[0].why.contains("3"), "\(said[0].why)")
        #expect(said[0].why.contains("no drift here"), "what it said as it stopped: \(said[0].why)")

        let starts = folder.read("flaky.starts")
        Thread.sleep(forTimeInterval: 0.4)
        #expect(folder.read("flaky.starts") == starts, "once drift stops it, it is not started again")
    }

    @Test("One that ran for a while before it stopped is started again at once, and is not said to have failed")
    func steady() throws {
        let folder = try Folder()
        try folder.feature("steady", "run = [\"/bin/sh\", \"start.sh\"]\n", files: [
            "start.sh": "echo started >> ../steady.starts; sleep 0.3; exit 0\n",
        ])
        let runner = FeatureRunner(
            programs: FeatureFolder(directory: folder.url).programs().programs, socket: "/tmp/drift-x/ctl.sock",
            environment: [:], backoff: FeatureRunner.Backoff(first: 0.05, longest: 5, steady: 0.2), queue: DispatchQueue(label: "features")
        )
        let failures = Heard()
        runner.onFailure = failures.add
        runner.start()
        wait("it to be started three times") { (folder.read("steady.starts") ?? "").split(separator: "\n").count >= 3 }
        runner.stop()
        #expect(runner.waits.allSatisfy { $0 == 0.05 }, "\(runner.waits)")
        #expect(failures.all.isEmpty)
    }

    @Test("One that cannot be run at all is said not to have started")
    func notThere() throws {
        let folder = try Folder()
        try folder.feature("missing", "run = [\"/no/such/program\"]\n")
        let runner = FeatureRunner(
            programs: FeatureFolder(directory: folder.url).programs().programs, socket: "/tmp/drift-x/ctl.sock",
            environment: [:], backoff: FeatureRunner.Backoff(first: 0.05, longest: 0.1, steady: 5), queue: DispatchQueue(label: "features")
        )
        let failures = Heard()
        runner.onFailure = failures.add
        runner.start()
        wait("it to be said") { !failures.all.isEmpty }
        Thread.sleep(forTimeInterval: 0.3)
        runner.stop()
        #expect(failures.all.count == 1, "\(failures.all)")
        #expect(failures.all.first?.name == "missing")
        #expect(failures.all.first?.why.contains("/no/such/program") == true, "\(failures.all)")
    }
}

/// The features folder is read again when it changes: what is new is
/// started, what has gone is stopped, and what is run another way is
/// run that way.
@Suite("Features drift starts, as the folder changes")
struct FeatureFolderChangesTests {
    private let folder = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")

    private func feature(_ name: String, run: String = "start.sh", says: String = "started") throws {
        let its = folder.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: its, withIntermediateDirectories: true)
        try Data("echo \(says) >> ../\(name).starts; exec sleep 600\n".utf8).write(to: its.appendingPathComponent(run))
        try Data("run = [\"/bin/sh\", \"\(run)\"]\n".utf8).write(to: its.appendingPathComponent("feature.toml"))
    }

    private func starts(_ name: String) -> [String] {
        let text = (try? String(contentsOf: folder.appendingPathComponent("\(name).starts"), encoding: .utf8)) ?? ""
        return text.split(separator: "\n").map(String.init)
    }

    /// Waits until `holds`, for up to thirty seconds.
    private func wait(_ what: String, until holds: () -> Bool) {
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline {
            if holds() { return }
            Thread.sleep(forTimeInterval: 0.01)
        }
        Issue.record("never came about: \(what)")
    }

    @Test("A feature put in the folder later is started, one taken out is stopped, and one left alone is left running")
    func update() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        try feature("first")
        let features = FeatureFolder(directory: folder)
        let runner = FeatureRunner(
            programs: features.programs().programs, socket: "/tmp/drift-x/ctl.sock", environment: [:],
            backoff: FeatureRunner.Backoff(first: 0.05, longest: 0.2, steady: 5), queue: DispatchQueue(label: "features")
        )
        defer { runner.stop() }
        runner.start()
        wait("the first to start") { starts("first").count == 1 }
        let first = try #require(runner.processIDs["first"])

        try feature("second")
        runner.update(programs: features.programs().programs)
        wait("the second to start") { starts("second").count == 1 }
        #expect(runner.processIDs["first"] == first, "what was running is left running")
        let second = try #require(runner.processIDs["second"])

        // Read again with nothing changed: nothing is started again.
        runner.update(programs: features.programs().programs)
        #expect(runner.processIDs == ["first": first, "second": second])

        try FileManager.default.removeItem(at: folder.appendingPathComponent("first"))
        runner.update(programs: features.programs().programs)
        wait("the first to stop") { kill(first, 0) != 0 }
        #expect(runner.processIDs == ["second": second])
        Thread.sleep(forTimeInterval: 0.3)
        #expect(starts("first").count == 1, "what was taken out is not started again")
    }

    @Test("A feature whose feature.toml says to run it another way is stopped and run that way")
    func changedRun() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        try feature("only")
        let features = FeatureFolder(directory: folder)
        let runner = FeatureRunner(
            programs: features.programs().programs, socket: "/tmp/drift-x/ctl.sock", environment: [:],
            backoff: FeatureRunner.Backoff(first: 0.05, longest: 0.2, steady: 5), queue: DispatchQueue(label: "features")
        )
        defer { runner.stop() }
        runner.start()
        wait("it to start") { starts("only").count == 1 }
        let before = try #require(runner.processIDs["only"])

        try feature("only", run: "other.sh", says: "another way")
        runner.update(programs: features.programs().programs)
        wait("it to be run the other way") { starts("only") == ["started", "another way"] }
        wait("the old one to stop") { kill(before, 0) != 0 }
        #expect(runner.processIDs["only"] != before)
        #expect(runner.waits.isEmpty, "it was not waited on as one that stopped by itself is")
    }

    @Test("A folder that is watched says when a feature is put in it")
    func watched() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        // Not there yet: making it is noticed too.
        let features = FeatureFolder(directory: folder)
        let seen = DispatchSemaphore(value: 0)
        let watcher = features.watch(queue: DispatchQueue(label: "features.watch")) { seen.signal() }
        defer { watcher?.stop() }
        try #require(watcher != nil)
        // The system takes a moment to start watching.
        Thread.sleep(forTimeInterval: 0.5)
        try feature("late")
        #expect(seen.wait(timeout: .now() + 30) == .success)
        #expect(features.programs().programs.map(\.name) == ["late"])
    }
}
