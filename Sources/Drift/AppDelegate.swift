import AppKit
import DriftCore
import DriftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, AppActions {
    /// The one engine every window's document lives in.
    private var session: EngineSession?
    private var editors: [EditorWindowController] = []
    /// Files asked for before launch finished (Finder, `drift <file>`),
    /// each with who asked, which says where it opens.
    private var pendingFiles: [(path: String, asked: OpenRoute.Asked)] = []
    /// `drift --wait` requests that arrived before launch finished.
    private var pendingWaits: [WaitRequest] = []
    /// The tokens to announce when a window closes: the `drift --wait`
    /// requests that are waiting on it.
    private var waiters: [ObjectIdentifier: [String]] = [:]
    /// Whether this run's windows are the session to remember. Not when
    /// drift was only started to edit a file for something that waits
    /// (git's commit message): the session from before stays as it was.
    private var keepsSession = false
    /// Whether anything has asked drift to open something this run.
    private var askedToOpen = false
    private var launched = false
    private var quickEditObserver: NSObjectProtocol?
    private var quickEditPingObserver: NSObjectProtocol?
    /// Where the open files and their windows are remembered between
    /// runs. Nil when this run must not touch it (the smoke check).
    private var sessionStore: SessionStore?
    private var sessionSave: Timer?
    /// Writes the session file, and the drafts of documents that were
    /// never saved.
    private var keeper: SessionKeeper?
    /// Where the folders and files opened lately are remembered. Nil
    /// when this run must not touch it (the smoke check).
    private var recentStore: RecentStore?
    private var recentItems = RecentItems()
    /// What has been looked for, in every window's find bar and search
    /// panel; kept with the session.
    private let searchHistories = SearchHistories()
    /// The look every window uses: the settings', at the font
    /// size chosen with View > Increase and Decrease Font Size.
    private var theme = EditorTheme.standard
    /// The look as the settings give it.
    private var configTheme = EditorTheme.standard
    /// The size chosen with the keys, if one is.
    private var fontSize = FontSize()
    /// What the config last resolved to, so a change that changes
    /// nothing restyles nothing.
    private var lastLook: (appearance: Appearance, dark: Bool)?
    /// The themes the settings named that there are none of: each is
    /// said once.
    private var missingThemesSaid: Set<String> = []
    /// What the colors of syntax roles last were, for the same reason.
    private var themeOverrides = ThemeOverrides()
    /// Which key each command has: drift's defaults with the keys file
    /// on top. The menus are built from it.
    private var keymap: Keymap?
    /// Watches drift's settings folder: with a settings database, so
    /// that a settings file put there is taken in at once; without one,
    /// so that saving the keys file rebinds at once and saving the
    /// settings applies them at once.
    private var keysWatcher: DirectoryWatcher?
    /// Where what the person set is: drift's settings database, opened
    /// at launch, or without one the files of the settings folder.
    private var configLocation = DriftConfigLocation.locate()
    /// The settings database, while drift keeps its settings in one.
    /// Nil in a run that is only a check (the smoke check, a
    /// benchmark), which reads the files and changes nothing, and when
    /// the database could not be opened.
    private var settingsDatabase: EngineSettingsDatabase?
    /// Asks the database once a second whether anything changed it:
    /// another window's Settings, `drift ctl`, another drift.
    private var settingsPoll: Timer?
    /// What was said to be wrong with a settings file taken in: each
    /// thing once.
    private var importProblemsSaid: Set<String> = []
    /// What the settings say, over drift's standard settings.
    private var settings = Settings()
    /// Looks for newer releases and installs one when asked. Nil in a
    /// run that is only a check (the smoke check, a benchmark).
    private var updates: UpdateController?
    private var watchedKeysDirectory: URL?
    /// The Settings window, once it has been asked for.
    private var settingsWindow: SettingsWindowController?
    private var noticesWindow: NoticesWindowController?
    private var appearanceObserver: NSKeyValueObservation?
    /// The socket that programs outside drift drive it and add to it
    /// by (`drift ctl`, features). Nil when the settings say not to
    /// listen, when another drift has the socket, and in a run that is
    /// only a check.
    private var control: ControlServer?
    /// The Features menu: what those programs have added.
    private var featuresMenu: FeaturesMenu?
    /// Whether this run listens at all: not a smoke check or a benchmark.
    private var mayListen = false
    /// The features drift starts from its features folder, while it
    /// listens. Nil until it listens and knows where tools are.
    private var featureRunner: FeatureRunner?
    /// Says when the features folder changes, while drift runs what
    /// is in it.
    private var featuresWatcher: DirectoryWatcher?
    /// What has been said to be wrong with the features folder and
    /// with features' settings: each is said once.
    private var featureProblemsSaid: Set<String> = []
    /// Where the person's shell looks for programs, once it has said:
    /// where a feature's program is looked for.
    private var toolFolders: [String]?

    func applicationDidFinishLaunching(_ notification: Notification) {
        // False when drift was started to open something: a file, which
        // is already in `pendingFiles` by now, or a URL (`drift --wait`,
        // Quick Look), which only arrives after this method returns. It
        // is also false after drift was killed or crashed, when nothing
        // is on its way; so false means "maybe", not "yes".
        let plainLaunch = notification.userInfo?[NSApplication.launchIsDefaultUserInfoKey] as? Bool ?? true
        let options = CommandLine.arguments
        func option(_ flag: String) -> String? {
            options.firstIndex(of: flag).flatMap { $0 + 1 < options.count ? options[$0 + 1] : nil }
        }

        // For scripts: update now, with no window (Scripts/check-update.sh).
        if options.contains("--update-now") {
            UpdateController.runNow(resultFile: option("--update-result"))
            return
        }

        // Nothing else may call the engine until this succeeds: it checks
        // that the engine linked into this build is the one the app expects.
        do {
            session = try EngineSession()
        } catch {
            // A drift started from Finder has nobody reading standard
            // error, so this goes to the log as well.
            DriftLog.problem(
                "the engine in this build does not match the app (\(error)). Rebuild with make.", category: "app"
            )
            exit(1)
        }
        findLanguagePacks()
        let onlyChecking = options.contains("--smoke") || options.contains("--benchmark")
            || options.contains("--benchmark-preview")
        if !onlyChecking { openSettingsDatabase() }
        // One line for each start, before anything else is reported, so
        // that what follows it in the log is known to be from this
        // build. A smoke check or a benchmark is not a start worth
        // finding later.
        if !options.contains("--smoke"), !options.contains("--benchmark"), !options.contains("--benchmark-preview") {
            let bundle = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "unbundled"
            DriftLog.note("started: drift \(bundle) engine \(Engine.version) abi \(Engine.linkedABI)", category: "app")
        }
        reloadKeys()
        reloadSettings()
        reloadTheme()
        if !options.contains("--smoke"), !options.contains("--benchmark"), !options.contains("--benchmark-preview") {
            findLanguageServers()
            // What git says is taken in while anything asked of it is
            // unanswered.
            session?.git.listensWhenAsked = true
            mayListen = true
            useControlSocket()
        } else {
            usesGit = false
        }
        // Light and dark each have their own scheme.
        appearanceObserver = NSApp.observe(\.effectiveAppearance) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.reloadTheme() }
        }
        launched = true

        if let file = option("--benchmark"), let report = option("--report") {
            runBenchmark(file: file, reportPath: report)
            return
        }
        if let file = option("--benchmark-preview"), let report = option("--report") {
            runPreviewBenchmark(file: file, reportPath: report)
            return
        }
        if !options.contains("--smoke") {
            sessionStore = .standard()
            recentStore = .standard()
            recentItems = recentStore?.load() ?? RecentItems()
            startUpdates(options)
        }
        let files = pendingFiles + Self.filesNamed(in: options).map { (path: $0, asked: OpenRoute.Asked.here) }
        let waits = pendingWaits
        pendingFiles = []
        pendingWaits = []
        for file in files { open(path: file.path, asked: file.asked) }
        for request in waits { openAndWait(request) }
        if editors.isEmpty {
            if plainLaunch || sessionStore == nil {
                startWithNothingAskedFor()
            } else {
                // A URL may be on its way. Restoring the last session
                // before it arrives would put those windows up for a
                // `drift --wait`, so give it a moment first.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [self] in
                    guard editors.isEmpty else { return }
                    // Asked for something that could not be opened: an
                    // empty document, and the saved session left alone.
                    if askedToOpen { openUntitled() } else { startWithNothingAskedFor() }
                }
            }
        }
        if NSApp.activationPolicy() == .regular { NSApp.activate() }
        listenForQuickEditRequests()

        // After an update, tell the helper this version started: it is
        // waiting to decide between keeping it and rolling back.
        if let health = option("--confirm-update"),
           let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String {
            try? Data(version.utf8).write(to: URL(fileURLWithPath: health), options: .atomic)
            DriftLog.note("updated: this is drift \(version)", category: "update")
        }

        if options.contains("--smoke") {
            // Let AppKit finish ordering the real window behind the desktop.
            DispatchQueue.main.async { [self] in runSmokeCheck() }
        }
    }

    /// Nothing was asked for: carry on where the last run left off, or
    /// with an empty document if there is nowhere to carry on from.
    private func startWithNothingAskedFor() {
        keepsSession = true
        let store = sessionStore
        let session = store?.load()?.restorable { name in store?.hasDraft(named: name) ?? false }
        // Before the windows, so each has its chips from the start.
        if let session, let engine = self.session { session.restorePins(in: engine) }
        if let history = session?.history {
            searchHistories.find = SearchHistory(history.find)
            searchHistories.search = SearchHistory(history.search)
        }
        searchHistories.onChange = { [weak self] in self?.scheduleSessionSave() }
        for saved in session?.windows ?? [] {
            var controller: EditorWindowController?
            if let path = saved.path {
                controller = openWindow(path: path)
            } else if let name = saved.draft, let text = store?.readDraft(named: name) {
                // A document that was never saved: its text, unsaved
                // still, and kept from here on under the same name.
                controller = openUntitled(text: text)
                controller?.draftName = name
            } else if saved.folder != nil {
                // A window on a folder with nothing open in it.
                controller = openUntitled()
            }
            if let folder = saved.folder, let engine = self.session,
               let workspace = try? Workspace.open(path: folder, in: engine) {
                controller?.openFolder(workspace)
            }
            // The window's other tabs, each a file or a draft.
            controller?.restore(saved) { [self] tab in
                guard let engine = self.session else { return nil }
                if let path = tab.path {
                    guard let document = try? EditorDocument.open(path: path, in: engine) else { return nil }
                    // A file that is open in another window stays there.
                    let elsewhere = editors.contains { other in
                        other !== controller && other.tabs.contains { $0.id == document.id }
                    }
                    return elsewhere ? nil : document
                }
                guard let name = tab.draft, let text = store?.readDraft(named: name) else { return nil }
                return try? EditorDocument.untitled(in: engine, text: text)
            }
        }
        if editors.isEmpty { openUntitled() }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
        true
    }

    /// Coming back to drift is when a config edited elsewhere takes effect.
    func applicationDidBecomeActive(_: Notification) {
        guard launched else { return }
        reloadTheme()
        reloadKeys()
        reloadSettings()
    }

    func applicationWillTerminate(_: Notification) {
        // The features drift started stop with it, and the socket's
        // file goes with the drift that made it.
        featureRunner?.stop()
        control?.stop()
        saveSession()
        // Whoever is waiting on a window has waited long enough.
        for token in waiters.values.joined() { announce(.closed, for: token) }
        waiters = [:]
    }

    /// Saves the session soon. Carets move constantly; the file is written
    /// at most twice a second.
    private func scheduleSessionSave() {
        guard sessionStore != nil, sessionSave == nil else { return }
        sessionSave = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { _ = self?.saveSession() }
        }
    }

    /// Writes the session and its drafts now. False if this run's
    /// windows are not being kept, or they could not be written.
    @discardableResult
    private func saveSession() -> Bool {
        sessionSave?.invalidate()
        sessionSave = nil
        guard let sessionStore, launched, keepsSession else { return false }
        // Back to front, so restoring in order leaves the same window on top.
        let order = Array(NSApp.orderedWindows.reversed())
        let windows = editors
            .sorted { first, second in
                let a = first.window.flatMap { order.firstIndex(of: $0) } ?? 0
                let b = second.window.flatMap { order.firstIndex(of: $0) } ?? 0
                return a < b
            }
        let keeper = keeper ?? SessionKeeper(store: sessionStore)
        self.keeper = keeper
        do {
            try keeper.save(windows)
            return true
        } catch {
            DriftLog.problem("could not save the session: \(error)", category: "session")
            return false
        }
    }

    // MARK: The settings database

    /// Opens drift's settings database (docs/config.md, The settings
    /// database), takes in the settings files drift read before, and
    /// asks once a second whether anything changed it. One that cannot
    /// be opened is said, and the files are read as they were.
    private func openSettingsDatabase() {
        guard let session else { return }
        let located = DriftConfigLocation.locate()
        do {
            let database = try EngineSettingsDatabase(session: session, path: EngineSettingsDatabase.path(for: located))
            settingsDatabase = database
            configLocation = DriftConfigLocation(directory: located.directory, database: database)
        } catch {
            DriftLog.problem(
                "the settings database could not be opened: the settings files are read instead", detail: "\(error)",
                category: "config"
            )
            configLocation = located
            return
        }
        // The keys the commands come with, kept beside the person's.
        do {
            try settingsDatabase?.seedKeys(MainMenu.keymapDefaults)
        } catch {
            DriftLog.problem("the commands' keys could not be seeded", detail: "\(error)", category: "keys")
        }
        takeInSettingsFiles()
        settingsPoll = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.settingsChangedElsewhere() }
        }
    }

    /// Takes any settings file in the settings folder (config.toml,
    /// keys.toml, theme.toml, a theme's file) into the database, which
    /// renames it `.imported`. Says whether any was.
    @discardableResult
    private func takeInSettingsFiles() -> Bool {
        guard let settingsDatabase, KeptSettings.filesWaiting(in: configLocation.directory) else { return false }
        do {
            let taken = try settingsDatabase.importFiles(from: configLocation.directory)
            for problem in taken.problems where importProblemsSaid.insert("\(problem.file): \(problem.message)").inserted {
                DriftLog.problem(
                    "a settings file was not taken into the database", detail: "\(problem.file): \(problem.message)",
                    category: "config"
                )
            }
            if !taken.files.isEmpty {
                DriftLog.note("took \(taken.files.count) settings files into the database", category: "config")
            }
            return !taken.files.isEmpty
        } catch {
            DriftLog.problem("the settings files could not be taken in", detail: "\(error)", category: "config")
            return false
        }
    }

    /// What the database holds was changed, here or elsewhere: every
    /// window takes it in.
    private func settingsChangedElsewhere() {
        guard let settingsDatabase, !settingsDatabase.changedElsewhere().isEmpty else { return }
        reloadKeys()
        reloadSettings()
        reloadTheme()
        if let window = settingsWindow { window.update(context: window.context) }
    }

    /// The settings folder changed. With a database only a settings
    /// file to take in matters; without one, every file is read again.
    private func settingsFolderChanged() {
        if settingsDatabase != nil {
            guard takeInSettingsFiles() else { return }
            // Read now, not at the next look: what was taken in is new.
            settingsDatabase?.changedElsewhere()
        }
        reloadKeys()
        reloadSettings()
        reloadTheme()
    }

    /// Reads the keys again and rebuilds the menus if any command's key
    /// has changed. Called at launch, when the settings change, and
    /// when drift becomes active.
    private func reloadKeys() {
        let location = configLocation
        let keymap = Keymap(defaults: MainMenu.keymapDefaults, file: location.readKeys())
        if keymap != self.keymap {
            for diagnostic in keymap.diagnostics {
                DriftLog.problem("\(location.place(of: .keys, line: diagnostic.line)): \(diagnostic.message)", category: "keys")
            }
            self.keymap = keymap
            let menu = MainMenu.build(keymap: keymap)
            NSApp.mainMenu = menu
            NSApp.windowsMenu = menu.items.first { $0.submenu?.title == "Window" }?.submenu
            // A bar made again has what features added put back in it,
            // on the keys the file gives them.
            featuresMenu?.keymap = keymap
            featuresMenu?.update(menu)
        }

        // The file's folder, or until there is one, the nearest folder
        // above it that exists, where it would be made.
        var folder = location.directory.standardizedFileURL
        var isDirectory: ObjCBool = false
        while !(FileManager.default.fileExists(atPath: folder.path, isDirectory: &isDirectory) && isDirectory.boolValue),
              folder.path != "/" {
            folder = folder.deletingLastPathComponent()
        }
        if folder != watchedKeysDirectory {
            watchedKeysDirectory = folder
            keysWatcher = DirectoryWatcher(directories: [folder]) { [weak self] in
                MainActor.assumeIsolated { self?.settingsFolderChanged() }
            }
        }
    }

    /// Reads the settings again. Called at launch, when they change,
    /// and when drift becomes active.
    ///
    /// A window opened from here on starts as the settings say. A
    /// setting that has changed also switches the windows that are open,
    /// so that a change shows at once; a window's own switch (View >
    /// Soft Wrap) still changes that window alone afterwards.
    private func reloadSettings() {
        let location = configLocation
        let settings = Settings(file: location.readConfig())
        // A feature's settings are in the same file, and are its own
        // to be told of.
        useFeatureSettings()
        guard settings != self.settings else { return }
        for diagnostic in settings.diagnostics {
            DriftLog.problem("\(location.place(of: .config, line: diagnostic.line)): \(diagnostic.message)", category: "config")
        }
        let before = self.settings
        self.settings = settings
        if settings.aiProvider != before.aiProvider || settings.localPort != before.localPort {
            for editor in editors { editor.configureChat(settings) }
        }
        if settings.softWrap != before.softWrap {
            for editor in editors { editor.wrapsLines = settings.softWrap }
        }
        updates?.asksByItself = settings.checksForUpdates
        updates?.interval = TimeInterval(settings.updateIntervalMinutes * 60)
        if settings.servers != before.servers {
            // The engine reads what is set of servers itself.
            try? session?.languageServers.readSettings(in: location)
        }
        if settings.languageServers != before.languageServers {
            useLanguageServers()
        }
        if settings.controlSocket != before.controlSocket {
            useControlSocket()
        }
        control?.requiresToken = settings.controlRequiresToken
        if settings.flowAutoLook != before.flowAutoLook || settings.flowGroupBy != before.flowGroupBy {
            for editor in editors {
                editor.flowAutoLook = settings.flowAutoLook
                editor.flowGroupingSetting = settings.flowGroupBy
                editor.updateFlowConsoles()
            }
        }
        if settings.usesGit != before.usesGit {
            for editor in editors { editor.usesGit = usesGit && settings.usesGit }
        }
    }

    // MARK: The control channel

    /// Listens on the socket for programs that drive drift and add to
    /// it, or stops listening, as the settings say.
    private func useControlSocket() {
        let wanted = mayListen && settings.controlSocket
        if wanted, control == nil, let session {
            var shell = ControlShell(
                say: { [weak self] text in self?.frontEditor()?.say(text) },
                commands: { [weak self] in
                    MainMenu.described(keymap: self?.keymap ?? Keymap(defaults: MainMenu.keymapDefaults, file: nil))
                },
                run: { [weak self] id, done in self?.runFromOutside(id, then: done) ?? .notNow },
                // A program's asking does not take the keyboard from
                // whoever is typing.
                showPanel: { [weak self] id in self?.frontEditor()?.showFeaturePanel(id: id, takingKeyboard: false) }
            )
            shell.windows = { [weak self] in
                guard let self else { return [] }
                let front = frontEditor()
                // The one in front first.
                let inOrder = editors.filter { $0 === front } + editors.filter { $0 !== front }
                return inOrder.map { $0.described(front: $0 === front) }
            }
            shell.open = { [weak self] path in self?.openFromOutside(path) ?? false }
            shell.addFolder = { [weak self] path in self?.addFolderFromOutside(path) ?? false }
            shell.engineAsked = { [weak self] changed in
                for editor in self?.editors ?? [] { editor.engineWasAskedFromOutside(changed) }
            }
            shell.key = { [weak self] id in self?.keymap?.key(for: id)?.description }
            do {
                let server = try ControlServer(path: Control.socketPath(), session: session, shell: shell)
                server.requiresToken = settings.controlRequiresToken
                server.features.onChange = { [weak self] in self?.featuresChanged() }
                control = server
                let menu = FeaturesMenu(server: server)
                menu.keymap = keymap
                featuresMenu = menu
                for editor in editors { editor.control = server }
                DriftLog.note("listening for programs on the socket", category: "control")
                useFeatureSettings()
                startFeatures()
            } catch {
                // Another drift may have it: this one goes on without.
                DriftLog.problem("not listening for programs on the socket", detail: "\(error)", category: "control")
            }
        } else if !wanted, let server = control {
            // What programs had added goes, and with it the menu and
            // any panel a window showed; and the features drift started.
            featureRunner?.stop()
            featureRunner = nil
            featuresWatcher?.stop()
            featuresWatcher = nil
            server.stop()
            control = nil
            featuresMenu = nil
            for editor in editors { editor.control = nil }
            DriftLog.note("stopped listening for programs on the socket", category: "control")
        }
    }

    /// Starts the features in the features folder, once drift listens
    /// and knows where the person's tools are: a feature is run as
    /// their shell would run it.
    private func startFeatures() {
        guard featureRunner == nil, let control, knowsWhereToolsAre else { return }
        let folder = FeatureFolder.locate()
        let found = folder.programs()
        sayFeatureProblems(found.problems)
        var environment = ProcessInfo.processInfo.environment
        if let toolFolders { environment["PATH"] = toolFolders.joined(separator: ":") }
        // Each is given a token of its own, by which drift knows it
        // when it connects, and what its feature.toml allows it.
        let programs = found.programs.map { program -> FeatureProgram in
            var known = program
            let token = Control.newToken()
            known.token = token
            control.admit(token: token, as: Control.Identity(name: program.name, permissions: program.permissions))
            return known
        }
        let runner = FeatureRunner(programs: programs, socket: control.path, environment: environment)
        runner.onFailure = { [weak self] name, why in
            MainActor.assumeIsolated { self?.featureDidNotStart(name, why) }
        }
        featureRunner = runner
        runner.start()
        // A feature put in the folder later is started then, and one
        // taken out is stopped.
        featuresWatcher = folder.watch { [weak self] in
            MainActor.assumeIsolated { self?.rereadFeatures() }
        }
        if !found.programs.isEmpty {
            DriftLog.note("starting \(found.programs.count) feature(s) from \(folder.directory.path)", category: "control")
        }
    }

    /// Reads the features folder again: it has changed. What is new
    /// in it is started, what has gone from it is stopped, and each
    /// feature's settings are what its feature.toml says now.
    private func rereadFeatures() {
        guard let featureRunner else { return }
        let found = FeatureFolder.locate().programs()
        sayFeatureProblems(found.problems)
        featureRunner.update(programs: found.programs)
        useFeatureSettings()
    }

    /// Says what is wrong with the features folder: each thing once.
    private func sayFeatureProblems(_ problems: [FeatureFolder.Problem]) {
        for problem in problems where featureProblemsSaid.insert("\(problem.name): \(problem.message)").inserted {
            featureDidNotStart(problem.name, problem.message)
        }
    }

    /// Works out each feature's settings, from what its feature.toml
    /// declares and what the settings file gives in its place, and has
    /// the control channel tell the features whose settings changed.
    private func useFeatureSettings() {
        guard let control else { return }
        let location = configLocation
        let resolved = FeatureSettings.resolve(programs: FeatureFolder.locate().programs().programs, file: location.readConfig())
        for problem in resolved.problems {
            let said = "\(location.place(of: .config, line: problem.line)): \(problem.message)"
            if featureProblemsSaid.insert(said).inserted { DriftLog.problem(said, category: "config") }
        }
        control.setFeatureSettings(resolved.settings)
    }

    /// Says, in the log and the status line, that a feature did not
    /// start. The runner says so once for each.
    private func featureDidNotStart(_ name: String, _ why: String) {
        DriftLog.problem("the feature \(name) did not start: \(why)", category: "control")
        frontEditor()?.say("The feature \(name) did not start: \(why)")
    }

    /// What features have added has changed: the menu and the windows
    /// show it as it is now.
    private func featuresChanged() {
        if let menu = NSApp.mainMenu { featuresMenu?.update(menu) }
        for editor in editors { editor.featuresChanged() }
    }

    /// Opens the file or the folder at `path` for a program outside
    /// drift, as the launcher does: a file as a tab of the window in
    /// front, a folder in a window on it. Whether it could.
    private func openFromOutside(_ path: String) -> Bool {
        askedToOpen = true
        return open(path: path) != nil
    }

    /// Adds the folder at `path` to the window in front, as Add Folder
    /// to Window does (`drift --add`), and brings that window forward.
    /// With no window, or only a Quick Edit one, a window opens on it.
    private func addFolderFromOutside(_ path: String) -> Bool {
        askedToOpen = true
        guard let front = frontEditor(), !front.isQuickEdit else { return open(path: path) != nil }
        let added = front.addFolder(path: path)
        front.window?.makeKeyAndOrderFront(nil)
        if NSApp.activationPolicy() == .regular { NSApp.activate() }
        return added
    }

    /// Runs one of the menus' commands for a program outside drift, in
    /// the window in front, as choosing it there would. drift may be
    /// behind other apps when it is asked, with no window the key one,
    /// so the asking starts at that window's view with the keyboard.
    ///
    /// The command is done a moment after it is said to be run, and
    /// `done` is called when it has been: one that puts up a sheet has
    /// been done when the sheet is up, and one that ends drift never is.
    private func runFromOutside(_ id: String, then done: @escaping () -> Void) -> ControlShell.Ran {
        guard let menu = NSApp.mainMenu else { return .notNow }
        let window = frontEditor()?.window
        return MainMenu.run(id, in: menu, from: window?.firstResponder ?? window) { work in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    work()
                    done()
                }
            }
        }
    }

    // MARK: Language servers

    /// Whether the search path of the person's shell has been asked
    /// for and answered, or given up on. Until then no window shows a
    /// file to a server: a server that is there would be said to be
    /// missing.
    private var knowsWhereToolsAre = false

    /// The language servers drift gets itself, when one a file needs
    /// is found nowhere and the settings let it.
    private lazy var serverSupply = ServerSupply.standard(
        resources: Bundle.main.resourceURL ?? URL(fileURLWithPath: "/nonexistent")
    )

    /// Gets `missing`'s server, if drift ships with it and may get it,
    /// and has every window show its files to it once it is got. True
    /// if it is being got.
    private func getServer(_ missing: LanguageServers.Missing) -> Bool {
        guard settings.getsServers, let provide = missing.provide else { return false }
        DriftLog.note("getting \(missing.name) by \(provide.by)", category: "lsp")
        serverSupply.get(provide, program: missing.program, path: toolFolders ?? ShellPath.current) { [weak self] result in
            guard let self else { return }
            switch result {
            case .success:
                DriftLog.note("got \(missing.name)", category: "lsp")
                frontEditor()?.say("\(missing.name) is ready.")
                useLanguageServers()
            case let .failure(failure):
                DriftLog.problem("could not get \(missing.name)", detail: "\(failure)", category: "lsp")
                frontEditor()?.say(ServerSupply.notice(for: missing, failure: failure))
            }
        }
        return true
    }

    /// Whether windows ask git anything: not while the app is only
    /// being started to be measured or checked.
    private var usesGit = true

    /// Asks the person's login shell where their tools are, away from
    /// the main thread, and has the windows show their files to
    /// language servers once it is known. An app started from the Dock
    /// is given a search path with nothing a person installed on it.
    private func findLanguageServers() {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let folders = ShellPath.ask()
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    // What drift got itself is looked for after
                    // anything installed (ServerSupply).
                    let path = (folders ?? ShellPath.current) + [self.serverSupply.bin.path]
                    try? self.session?.languageServers.configure(path: path)
                    if let folders {
                        // git is looked for in the same places: the
                        // one a person installed, before the system's.
                        try? self.session?.git.configure(path: folders)
                        for editor in self.editors { editor.refreshGit() }
                    } else {
                        DriftLog.note("the shell did not say where tools are; servers are looked for on the app's own path", category: "lsp")
                    }
                    self.toolFolders = folders
                    self.knowsWhereToolsAre = true
                    self.useLanguageServers()
                    self.startFeatures()
                }
            }
        }
    }

    /// Has every window use language servers, or not, as the settings
    /// say; and lets them all go if not.
    private func useLanguageServers() {
        let wanted = settings.languageServers && knowsWhereToolsAre
        for editor in editors {
            editor.usesLanguageServers = wanted
            if wanted { editor.attachToServers() }
        }
        if !settings.languageServers { try? session?.languageServers.stop() }
    }

    // MARK: Languages

    /// Tells the engine where the language packs and their grammars are:
    /// in the app, where `Scripts/bundle.sh` put them.
    private func findLanguagePacks() {
        guard let session, let packs = Bundle.main.resourceURL?.appendingPathComponent("packs"),
              let grammars = Bundle.main.privateFrameworksURL?.appendingPathComponent("grammars")
        else { return }
        do {
            for problem in try session.configureSyntax(packs: packs, grammars: grammars).problems {
                DriftLog.problem("language pack \(problem)", category: "syntax")
            }
        } catch {
            DriftLog.problem("the language packs could not be read: \(error)", category: "syntax")
        }
        // What Flow finds in files is kept beyond this run, so that
        // no look, census, or check reads a file through again that
        // drift has read before.
        do {
            try session.keepFlowFindings()
        } catch {
            DriftLog.problem("Flow's findings will not be kept: \(error)", category: "flow")
        }
    }

    /// Reports what has gone wrong loading a language since last asked:
    /// a file of that language then has only the colors any text has.
    private func reportLanguageProblems() {
        for problem in (try? session?.syntaxProblems()) ?? [] {
            DriftLog.problem("language \(problem)", category: "syntax")
        }
    }

    // MARK: Updates

    private func startUpdates(_ options: [String]) {
        let updates = UpdateController(sessionFile: sessionStore?.file)
        updates.asksByItself = settings.checksForUpdates
        updates.interval = TimeInterval(settings.updateIntervalMinutes * 60)
        updates.onChange = { [weak self] in
            guard let self else { return }
            let notice = self.updates?.notice
            for editor in editors {
                editor.updateLabel = notice?.label
                editor.updateHelp = notice?.help
                editor.updateProgress = notice?.progress
            }
        }
        self.updates = updates
        updates.start()
        // Once the windows are up: what the helper said of the update
        // that started this drift, if one did and it did not take.
        DispatchQueue.main.async { updates.report(launchOptions: options) }
    }

    /// drift > Settings, and File > Settings: the one Settings window,
    /// for the folders of the window that was in front.
    @objc func showSettings(_: Any?) {
        let location = configLocation
        let context = SettingsWindowController.Context(
            location: location,
            folders: frontEditor()?.folders.map(\.root) ?? [],
            version: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "",
            features: FeatureFolder.locate().programs().programs,
            servers: (try? session?.languageServers.known()) ?? [],
            serverBin: serverSupply.bin.path
        )
        if let settingsWindow, settingsWindow.context.location == location {
            settingsWindow.update(context: context)
        } else {
            let controller = SettingsWindowController(context: context)
            controller.onApply = { [weak self] written in self?.settingsApplied(written) }
            controller.onOpenFile = { [weak self] file in self?.openSettingsFile(file) }
            controller.onCheckForUpdates = { [weak self] in self?.checkForUpdates(nil) }
            controller.onOpenFlowConsole = { [weak self] folder, section in self?.openFlowConsole(of: folder, at: section) }
            settingsWindow = controller
        }
        settingsWindow?.restyle(theme)
        settingsWindow?.showWindow(nil)
        settingsWindow?.window?.makeKeyAndOrderFront(nil)
    }

    /// Opens the Flow Console of `folder` at `section`, in the window
    /// on it in front; or, with none on it, says so.
    private func openFlowConsole(of folder: String, at section: FlowConsole.Section) {
        let window = (frontEditor().map { [$0] } ?? []) + editors
        guard let editor = window.first(where: { $0.folders.contains { $0.root == folder } }),
              let workspace = editor.folders.first(where: { $0.root == folder })
        else { return }
        editor.window?.makeKeyAndOrderFront(nil)
        editor.openFlowConsole(in: workspace, at: section)
    }

    /// Sets the setting called `name`, as the Settings window would on
    /// Apply, and takes it in now.
    private func setSetting(_ name: String, to value: TOMLValue) {
        var draft = SettingsDraft()
        draft.set(name, to: value, in: .config)
        do {
            let written = try SettingsStore(location: configLocation).apply(draft)
            settingsApplied(written)
            if let window = settingsWindow { window.update(context: window.context) }
        } catch {
            DriftLog.problem("A setting could not be written", detail: "\(name): \(error)", category: "settings")
        }
    }

    /// The Settings window changed these: what they say is taken in
    /// now, without waiting to be told they changed.
    private func settingsApplied(_ written: [SettingsFile]) {
        // What this drift changed is not news a second from now.
        settingsDatabase?.changedElsewhere()
        reloadKeys()
        reloadSettings()
        reloadTheme()
        // A folder's own settings for its servers are the engine's to
        // read; it reads them when it reads yours.
        let forServers = written.contains { if case .projectServers = $0 { true } else { false } }
        if forServers {
            try? session?.languageServers.readSettings(in: configLocation)
        }
        // A folder's rules for flow are checked again by the windows
        // that check them.
        for file in written {
            guard case let .projectFlow(folder) = file else { continue }
            for editor in editors { editor.architectureRulesChanged(in: folder) }
        }
    }

    /// Opens one of the files the Settings window writes, in an editor
    /// window: made empty first if it is not there, so that there is
    /// something to open.
    private func openSettingsFile(_ file: URL) {
        if !FileManager.default.fileExists(atPath: file.path) {
            do {
                try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
                try Data().write(to: file)
            } catch {
                report(error, doing: "make the file")
                return
            }
        }
        _ = open(path: file.path)
    }

    /// drift > Third-Party Notices: the file the bundle carries.
    @objc func showNotices(_: Any?) {
        if noticesWindow == nil {
            guard let file = Bundle.main.url(forResource: "THIRD_PARTY_NOTICES", withExtension: "txt") else {
                DriftLog.problem("the app carries no third-party notices", category: "app")
                return
            }
            do {
                var text = try String(contentsOf: file, encoding: .utf8)
                if let sdk = Bundle.main.url(forResource: "COPILOT_NOTICES", withExtension: "txt") {
                    text += "\n" + (try String(contentsOf: sdk, encoding: .utf8))
                }
                noticesWindow = NoticesWindowController(text: text)
            } catch {
                report(error, doing: "read the third-party notices")
                return
            }
        }
        noticesWindow?.restyle(theme)
        noticesWindow?.showWindow(nil)
        noticesWindow?.window?.makeKeyAndOrderFront(nil)
    }

    /// drift > Check for Updates.
    @objc func checkForUpdates(_: Any?) {
        let updates = updates ?? UpdateController(sessionFile: sessionStore?.file)
        self.updates = updates
        updates.checkNow(over: NSApp.keyWindow)
    }

    /// View > Increase Font Size.
    @objc func increaseFontSize(_: Any?) {
        fontSize.increase(config: configFontSize)
        restyle()
    }

    /// View > Decrease Font Size.
    @objc func decreaseFontSize(_: Any?) {
        fontSize.decrease(config: configFontSize)
        restyle()
    }

    /// View > Reset Font Size.
    @objc func resetFontSize(_: Any?) {
        fontSize.reset()
        restyle()
    }

    /// The size the settings give the editor's text.
    private var configFontSize: Double {
        Double(configTheme.font.pointSize)
    }

    /// Gives every window the config's look at the size chosen, if one
    /// is.
    private func restyle() {
        theme = fontSize.chosen.map { configTheme.withFontSize(CGFloat($0)) } ?? configTheme
        for editor in editors { editor.theme = theme }
        settingsWindow?.restyle(theme)
        noticesWindow?.restyle(theme)
    }

    /// Reads the look again (the settings' `[appearance]`, your themes,
    /// the colors of syntax roles) and restyles every window if what
    /// they say has changed. Called at launch, when the settings change,
    /// when drift becomes active, and when the Mac goes between light
    /// and dark.
    private func reloadTheme() {
        // The colors of roles go on top of the theme's.
        let location = configLocation
        let overrides = ThemeOverrides(file: location.readTheme())
        if overrides != themeOverrides {
            for diagnostic in overrides.diagnostics {
                DriftLog.problem("\(location.place(of: .theme, line: diagnostic.line)): \(diagnostic.message)", category: "theme")
            }
        }
        let asked = Settings(file: location.readConfig())
        let look = EditorTheme.look(settings: asked, location: location, overrides: overrides)
        for name in Set([asked.themeDark, asked.themeLight]).sorted() where Themes.named(name, in: location) == nil {
            if missingThemesSaid.insert(name).inserted {
                DriftLog.problem("there is no theme of the name the settings give", detail: name, category: "theme")
            }
        }
        if let lastLook, lastLook.appearance == look.appearance, lastLook.dark == look.dark, overrides == themeOverrides {
            return
        }
        lastLook = (look.appearance, look.dark)
        themeOverrides = overrides
        configTheme = look.theme
        Rice.families = look.theme.fontFamilies
        restyle()
    }

    /// Quitting asks each window with unsaved changes to a file, in turn.
    /// Any Cancel cancels the quit. A document that has never been saved
    /// is not asked about: the session keeps its text, and it comes back
    /// with its window next time.
    func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply {
        // Only once the drafts are on disk: if they could not be written,
        // every unsaved document is asked about, as it used to be.
        let keepsDrafts = saveSession()
        for editor in editors where editor.window != nil {
            if !editor.mayCloseEveryTab(keepingDrafts: keepsDrafts && !editor.isTransient) {
                // If this quit was to install an update, that is off too.
                updates?.quitWasCalledOff()
                return .terminateCancel
            }
        }
        return .terminateNow
    }

    // MARK: Opening

    /// The files named on the command line (`Drift notes.txt`): every
    /// argument that is an existing file and not a flag or a flag's value.
    static func filesNamed(in arguments: [String]) -> [String] {
        let flagsWithValues: Set<String> = [
            "--update-result", "--confirm-update", "--benchmark", "--benchmark-preview", "--report", "--at",
        ]
        var files: [String] = []
        var skipNext = true // the program's own path
        for argument in arguments {
            if skipNext {
                skipNext = false
                continue
            }
            if argument.hasPrefix("-") {
                // AppKit's own options (-NSSomething value) take a value too.
                skipNext = flagsWithValues.contains(argument) || !argument.hasPrefix("--")
                continue
            }
            var isDirectory: ObjCBool = false
            let path = URL(fileURLWithPath: argument).standardizedFileURL.path
            // A file to open, or a folder to open a window on.
            if FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory) {
                files.append(path)
            }
        }
        return files
    }

    /// Files and folders from Finder, `drift://open` from `drift
    /// <file>`, `drift://wait` from `drift --wait`, and
    /// `drift://quick-edit` from Quick Look.
    func application(_: NSApplication, open urls: [URL]) {
        askedToOpen = true
        for url in urls {
            if url.isFileURL {
                // A plain file is one Finder opened: Quick Edit, unless
                // a window is on its folder. The launcher says so when
                // a file is its own.
                open(path: url.path, asked: .fromFinder)
            } else if let request = WaitRequest(url: url) {
                openAndWait(request)
            } else if let request = OpenRequest(url: url) {
                // Open to every local process, like the routes below: all
                // it does is open a file that exists.
                if FileManager.default.fileExists(atPath: request.path) { open(path: request.path) }
            } else {
                openQuickEdit(url)
            }
        }
        // drift is not left without a window by a request it refused.
        if launched, editors.isEmpty { openUntitled() }
    }

    // MARK: drift --wait

    /// Opens the file a `drift --wait` names and remembers to say when
    /// its window closes. Like the quick-edit route this is open to every
    /// local process, so all it does is open a regular file that exists
    /// and announce the token it was given.
    private func openAndWait(_ request: WaitRequest) {
        guard launched else {
            pendingWaits.append(request)
            return
        }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: request.path, isDirectory: &isDirectory), !isDirectory.boolValue else {
            announce(.refused, for: request.token)
            return
        }
        let before = editors.count
        guard let controller = open(path: request.path, asked: .forWaiter) else {
            announce(.refused, for: request.token)
            return
        }
        // A window made for the request is not one to come back to. A
        // file that was already open keeps its place in the session.
        if editors.count > before { controller.isTransient = true }
        waiters[ObjectIdentifier(controller), default: []].append(request.token)
        announce(.opened(pid: ProcessInfo.processInfo.processIdentifier), for: request.token)
        if NSApp.activationPolicy() == .regular { NSApp.activate() }
    }

    private func announce(_ notice: WaitNotice, for token: String) {
        DistributedNotificationCenter.default().postNotificationName(
            WaitNotice.name, object: token, userInfo: notice.userInfo, deliverImmediately: true
        )
    }

    @objc func newDocument(_: Any?) {
        keepsSession = true
        openUntitled()
    }

    /// A window on a new document: empty, or holding `text` that was
    /// never saved.
    @discardableResult
    private func openUntitled(text: String = "") -> EditorWindowController? {
        guard let session else { return nil }
        do {
            return show(try EditorDocument.untitled(in: session, text: text))
        } catch {
            report(error, doing: "create a document")
            return nil
        }
    }

    /// File > Close when the key window is not an editor (the About
    /// panel): an editor window answers this itself, pane by pane.
    @objc func closePane(_: Any?) {
        NSApp.keyWindow?.performClose(nil)
    }

    @objc func openDocument(_: Any?) {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        // A folder chosen is opened as a folder: a window on it.
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        guard panel.runModal() == .OK else { return }
        for url in panel.urls { open(path: url.path) }
    }

    /// Opens the file at `path`, or opens a window on it if it is a
    /// folder. A file that is already open somewhere is shown there.
    /// One that something is waiting on (`drift --wait`) gets a window
    /// of its own, so that closing the window says the waiting is over,
    /// and such windows do not make this run's windows the session to
    /// remember.
    ///
    /// Who asked says where a file opens (`OpenRoute`): one from
    /// Finder or the space-bar preview gets a Quick Edit window, unless
    /// a window is on its folder.
    @discardableResult
    private func open(path: String, asked: OpenRoute.Asked = .here) -> EditorWindowController? {
        guard launched, let session else {
            pendingFiles.append((path, asked))
            return nil
        }
        let forWaiter = asked == .forWaiter
        var isDirectory: ObjCBool = false
        if !forWaiter, FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory), isDirectory.boolValue {
            return openFolder(path: path)
        }
        do {
            let document = try EditorDocument.open(path: path, in: session)
            let existing = editors.first { window in window.tabs.contains { $0.id == document.id } }
            let home = editors.first { !$0.isTransient && $0.folder(of: path) != nil }
            let front = frontEditor()
            let route = OpenRoute.route(
                asked: asked, isOpen: existing != nil, hasFolderWindow: home != nil, hasFrontWindow: front != nil
            )
            // A Quick Edit window, like a waiter's, is not something
            // for the next start to bring back.
            if route != .quickEdit, route != .whereItIs, !forWaiter { keepsSession = true }
            if route != .whereItIs, !forWaiter, let real = try? document.info().path {
                noteRecent(real, folder: false)
            }
            switch route {
            case .whereItIs:
                existing?.open(document)
                existing?.window?.makeKeyAndOrderFront(nil)
                return existing
            case .folderWindow, .frontWindow:
                let window = (route == .folderWindow ? home : front) ?? show(document)
                window.openInPlaceOfBlank(document)
                window.window?.makeKeyAndOrderFront(nil)
                scheduleSessionSave()
                return window
            case .quickEdit:
                let window = show(document)
                window.beQuickEdit()
                return window
            case .ownWindow:
                return show(document)
            }
        } catch {
            report(error, doing: "open \((path as NSString).lastPathComponent)")
            return nil
        }
    }

    /// Opens the folder at `path`: in the window that is already on it,
    /// or in the window in front if that has no folder and nothing in
    /// it yet, or else in a new window.
    @discardableResult
    private func openFolder(path: String) -> EditorWindowController? {
        guard let session else { return nil }
        keepsSession = true
        do {
            let workspace = try Workspace.open(path: path, in: session)
            noteRecent(workspace.root, folder: true)
            if let existing = editors.first(where: { $0.folders.contains { $0.id == workspace.id } }) {
                existing.window?.makeKeyAndOrderFront(nil)
                return existing
            }
            let window: EditorWindowController
            if let front = frontEditor(), front.workspace == nil, front.tabs.count == 1, untouched(front.tabs[0]) != nil {
                window = front
            } else {
                window = show(try EditorDocument.untitled(in: session))
            }
            window.openFolder(workspace)
            window.window?.makeKeyAndOrderFront(nil)
            scheduleSessionSave()
            return window
        } catch {
            report(error, doing: "open the folder \((path as NSString).lastPathComponent)")
            return nil
        }
    }

    /// A window of its own on the file at `path`, as a saved session
    /// brings one back. Nil if the file cannot be opened or is already
    /// open in a window.
    private func openWindow(path: String) -> EditorWindowController? {
        guard let session, let document = try? EditorDocument.open(path: path, in: session) else { return nil }
        if editors.contains(where: { window in window.tabs.contains { $0.id == document.id } }) { return nil }
        keepsSession = true
        return show(document)
    }

    /// Remembers that the folder or the file at `path` was opened.
    private func noteRecent(_ path: String, folder: Bool) {
        if folder {
            recentItems.note(folder: path)
        } else {
            recentItems.note(file: path)
        }
        do {
            try recentStore?.save(recentItems)
        } catch {
            // The error may name a file: only standard error sees it.
            DriftLog.problem("could not save what was opened lately", detail: "\(error)", category: "session")
        }
    }

    /// The editor window a new file opens in: the one with the
    /// keyboard, or failing that the one opened last. Not a window that
    /// someone is waiting on.
    private func frontEditor() -> EditorWindowController? {
        let usual = editors.filter { !$0.isTransient }
        return usual.first { $0.window?.isKeyWindow == true } ?? usual.first { $0.window?.isMainWindow == true }
            ?? usual.last
    }

    /// `tab` if it is a never-saved document with nothing in it.
    private func untouched(_ tab: WindowTab) -> WindowTab? {
        guard let info = try? tab.document.info(), info.path == nil, !info.dirty, info.length == 0 else { return nil }
        return tab
    }

    @discardableResult
    private func show(_ document: EditorDocument) -> EditorWindowController {
        let controller = EditorWindowController(document: document, theme: theme)
        // A window from a saved session is then put back as it was.
        controller.configureChat(settings)
        controller.onAISettings = { [weak self] in
            self?.showSettings(nil)
            self?.settingsWindow?.select(.ai)
        }
        controller.wrapsLines = settings.softWrap
        controller.usesLanguageServers = settings.languageServers && knowsWhereToolsAre
        controller.getServer = { [weak self] missing in self?.getServer(missing) ?? false }
        controller.usesGit = usesGit && settings.usesGit
        controller.flowAutoLook = settings.flowAutoLook
        controller.flowGroupingSetting = settings.flowGroupBy
        controller.onSetting = { [weak self] name, value in self?.setSetting(name, to: value) }
        controller.control = control
        controller.onClose = { [weak self] closed in
            guard let self else { return }
            editors.removeAll { $0 === closed }
            for token in waiters.removeValue(forKey: ObjectIdentifier(closed)) ?? [] {
                announce(.closed, for: token)
            }
            scheduleSessionSave()
        }
        controller.onStateChange = { [weak self] in self?.scheduleSessionSave() }
        controller.histories = searchHistories
        // What one window picks out in the text, or pins, every window
        // on the same engine shows.
        controller.onHighlightChange = { [weak self, weak controller] in
            for other in self?.editors ?? [] where other !== controller {
                other.highlightsChangedElsewhere()
            }
        }
        // What is gone from the disk is not offered.
        controller.recents = { [weak self] in self?.recentItems.existing() ?? RecentItems() }
        controller.onOpenPath = { [weak self] path in self?.open(path: path) }
        // A Quick Edit window that became a window of the IDE is part
        // of what the next start brings back.
        controller.onPromote = { [weak self] promoted in
            guard let self else { return }
            keepsSession = true
            if let folder = promoted.workspace?.root { noteRecent(folder, folder: true) }
            scheduleSessionSave()
        }
        // And one whose file's folder already has a window joins it.
        controller.windowOnFolder = { [weak self, weak controller] path in
            self?.editors.first { $0 !== controller && !$0.isTransient && $0.folder(of: path) != nil }
        }
        // Open Folder finds a window already on the folder among these,
        // and a folder it opens is remembered as Open... remembers one.
        controller.windowsOfTheApp = { [weak self] in self?.editors ?? [] }
        controller.onFolderOpened = { [weak self] opened in
            // The folder added last: the one, for Open Folder.
            guard let self, let folder = opened.folders.last?.root else { return }
            keepsSession = true
            noteRecent(folder, folder: true)
            scheduleSessionSave()
        }
        // A tab taken out to a window of its own gets one as any other
        // is made, so the session keeps it.
        controller.newWindow = { [weak self] document in self?.show(document) }
        // A file one window renamed or moved may be a tab of another.
        controller.treeFiles.onMoved = { [weak self, weak controller] documents in
            for other in self?.editors ?? [] where other !== controller {
                other.documentsWereMoved(documents)
            }
        }
        reportLanguageProblems()
        controller.versionLabel = VersionLabel.text(bundleInfo: Bundle.main.infoDictionary)
        controller.updateLabel = updates?.notice?.label
        controller.updateHelp = updates?.notice?.help
        controller.updateProgress = updates?.notice?.progress
        controller.onUpdate = { [weak self, weak controller] in self?.updates?.present(over: controller?.window) }
        if let front = editors.last?.window {
            // Each new window steps down and right from the last.
            controller.window?.setFrameTopLeftPoint(NSPoint(x: front.frame.minX + 28, y: front.frame.maxY - 28))
        }
        editors.append(controller)
        controller.showWindow(nil)
        // Its file is shown to a server now, on its own or in Quick
        // Edit; one of a folder is again when the window is put on it.
        if controller.usesLanguageServers { controller.attachToServers() }
        scheduleSessionSave()
        return controller
    }

    private func report(_ error: any Error, doing what: String) {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "drift could not \(what)."
        if case let EngineError.command(_, message) = error {
            alert.informativeText = message
        } else {
            alert.informativeText = "\(error)"
        }
        alert.runModal()
    }

    // MARK: Hand-off from Quick Look

    /// The Quick Look extension cannot open URLs from its sandbox, so it
    /// posts the same request as a distributed notification instead.
    private func listenForQuickEditRequests() {
        quickEditObserver = DistributedNotificationCenter.default().addObserver(
            forName: QuickEditRequest.notificationName, object: nil, queue: .main
        ) { [weak self] note in
            guard let text = note.object as? String, let url = URL(string: text) else { return }
            MainActor.assumeIsolated { self?.openQuickEdit(url) }
        }
        // A preview asks whether drift is here before it shows a button
        // that only a running drift can answer. The answer carries the
        // word the question came with, and nothing else.
        quickEditPingObserver = DistributedNotificationCenter.default().addObserver(
            forName: QuickEditRequest.pingName, object: nil, queue: .main
        ) { note in
            guard let word = note.object as? String, WaitRequest.isToken(word) else { return }
            DistributedNotificationCenter.default().postNotificationName(
                QuickEditRequest.pongName, object: word, userInfo: nil, deliverImmediately: true
            )
        }
    }

    /// Both routes are open to every local process, so only the one shape
    /// QuickEditRequest accepts, naming a regular file that exists, does
    /// anything, and all it does is open that file: in Quick Edit, or
    /// in the window that is on its folder.
    private func openQuickEdit(_ url: URL) {
        guard let request = QuickEditRequest(url: url) else { return }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: request.path, isDirectory: &isDirectory),
              !isDirectory.boolValue
        else { return }
        open(path: request.path, asked: .fromFinder)
        if NSApp.activationPolicy() == .regular { NSApp.activate() }
    }

    // MARK: Benchmark

    private var benchmark: EditorBenchmark?

    /// `Drift --benchmark <file> --report <json>`: opens the file, measures
    /// the editor on it (see EditorBenchmark), writes the report, exits.
    /// With `--wrap` the text is wrapped, in a window narrow enough that
    /// most lines of the benchmark's file take more than one row. With
    /// `--at line:column` the typing is done there, for a file whose
    /// weight is in one long line.
    private func runBenchmark(file: String, reportPath: String) {
        guard let session else { fail("benchmark: no engine") }
        let started = DispatchTime.now().uptimeNanoseconds
        let document: EditorDocument
        do {
            document = try EditorDocument.open(path: file, in: session)
        } catch {
            fail("benchmark: cannot open \(file): \(error)")
        }
        let openMs = Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000
        // The same size every time, so the numbers compare.
        let wraps = CommandLine.arguments.contains("--wrap")
        let controller = EditorWindowController(
            document: document, theme: theme, contentSize: NSSize(width: wraps ? 560 : 1400, height: 900)
        )
        controller.wrapsLines = wraps
        editors.append(controller)
        controller.showWindow(nil)
        if NSApp.activationPolicy() == .regular { NSApp.activate() }
        let info = try? document.info()
        let bytes = (try? FileManager.default.attributesOfItem(atPath: file)[.size] as? UInt64) ?? 0
        var typeAt: TextPosition?
        if let index = CommandLine.arguments.firstIndex(of: "--at"), index + 1 < CommandLine.arguments.count {
            let parts = CommandLine.arguments[index + 1].split(separator: ":").compactMap { UInt64($0) }
            if parts.count == 2 { typeAt = TextPosition(line: parts[0], column: parts[1]) }
        }
        let benchmark = EditorBenchmark(
            view: controller.editor, file: (file as NSString).lastPathComponent, bytes: bytes,
            lines: info?.lines ?? 1, startedAt: started, openMs: openMs, typeAt: typeAt
        ) { report in
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            do {
                try encoder.encode(report).write(to: URL(fileURLWithPath: reportPath))
            } catch {
                FileHandle.standardError.write(Data("benchmark: cannot write \(reportPath): \(error)\n".utf8))
                exit(1)
            }
            exit(0)
        }
        self.benchmark = benchmark
        benchmark.start()
    }

    /// `Drift --benchmark-preview <file> --report <json>`: shows the
    /// file as the space-bar preview does, once cold and then again
    /// (see PreviewBenchmark), writes the report, exits. No window is
    /// shown.
    private func runPreviewBenchmark(file: String, reportPath: String) {
        guard let session else { fail("benchmark: no engine") }
        do {
            let report = try PreviewBenchmark.measure(url: URL(fileURLWithPath: file), session: session)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            try encoder.encode(report).write(to: URL(fileURLWithPath: reportPath))
        } catch {
            fail("benchmark: cannot preview \(file): \(error)")
        }
        exit(0)
    }

    // MARK: Smoke check

    /// `make smoke`: a window is up, it is glass, and text typed into its
    /// editor comes back from the engine. Prints one line and exits 0, or
    /// says what is wrong and exits 1.
    private func runSmokeCheck() {
        guard let controller = editors.first, let window = controller.window else {
            fail("smoke: no editor window")
        }
        guard window.isVisible else { fail("smoke: the editor window is not visible") }
        guard !NSApp.isActive, NSApp.activationPolicy() == .accessory, window.alphaValue == 0 else {
            fail("smoke: the check activated the app or presented its window")
        }
        guard window.contentView === controller.glass, !window.isOpaque else {
            fail("smoke: the window is not glass")
        }
        let typed = "drift \(Engine.version)"
        controller.editor.insertText(typed, replacementRange: NSRange(location: NSNotFound, length: 0))
        let shown = controller.editorDocument.session.withViewport(document: controller.editorDocument.id, firstLine: 0, count: 1) { viewport in
            viewport.line_count > 0
                ? String(decoding: UnsafeBufferPointer(start: viewport.lines[0].text, count: Int(viewport.lines[0].text_len)), as: UTF8.self)
                : ""
        }
        guard shown == typed else {
            fail("smoke: typed \"\(typed)\", the engine holds \"\(shown ?? "nothing")\"")
        }
        guard window.isDocumentEdited else { fail("smoke: the window does not show the document as edited") }
        let bundle = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "unbundled"
        let size = window.frame.size
        // An app with no language packs paints every file alike: the
        // bundle was put together without them.
        let languages = (try? controller.editorDocument.session.languages().count) ?? 0
        guard languages > 0 else { fail("smoke: the app has no language packs") }
        // Nor one whose tree has no pictures: the bundle has no icons
        // folder, or what is in it cannot be drawn.
        guard let icons = FileIconImages.standard,
              icons.image(named: icons.icons.file(named: "main.py"), side: 16, scale: 2) != nil
        else { fail("smoke: the app has no file icons") }
        print("drift \(bundle) engine \(Engine.version) abi \(Engine.linkedABI) window \(Int(size.width))x\(Int(size.height)) editor ok languages \(languages)")
        exit(0)
    }

    private func fail(_ message: String) -> Never {
        FileHandle.standardError.write(Data((message + "\n").utf8))
        exit(1)
    }
}

extension AppDelegate: NSMenuItemValidation {
    /// The font size items are off where they would do nothing: at the
    /// largest and smallest sizes, and Reset while the config's size is
    /// drawn. The delegate's other items are always on.
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        switch item.action {
        case #selector(increaseFontSize(_:)): fontSize.canIncrease(config: configFontSize)
        case #selector(decreaseFontSize(_:)): fontSize.canDecrease(config: configFontSize)
        case #selector(resetFontSize(_:)): fontSize.canReset
        default: true
        }
    }
}
