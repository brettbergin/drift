import AppKit
import DriftCore

/// The status line reserves its leading edge for the two commands. A long
/// message, including wide characters, cannot draw behind the buttons.
private final class WorkStatusField: NSTextField {
    var controlsWidth: CGFloat = 0 {
        didSet { if controlsWidth != oldValue { needsDisplay = true } }
    }

    override func draw(_ dirtyRect: NSRect) {
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        let text = bounds.divided(atDistance: controlsWidth, from: .minXEdge).remainder
        NSBezierPath(rect: text).addClip()
        super.draw(dirtyRect)
    }
}

/// One editor window: glass, its documents in one or more panes, and a
/// slim status line.
///
/// A window has tabs, one for each document open in it, and panes, each
/// showing one of them. It owns each document's life on disk: save, save
/// as, revert, the "save changes?" question on close, and noticing when
/// the file changed underneath it. It also owns the panes: splitting,
/// closing, moving the keyboard between them, and keeping every pane
/// current with what the others type. The menus' actions reach it
/// through the responder chain.
@MainActor
public final class EditorWindowController: NSWindowController, NSWindowDelegate, NSMenuItemValidation {
    /// The editor commands, the status line, and the palette act on:
    /// that of the pane with the keyboard; while a Markdown preview has
    /// it, one on the preview's file (see `followSource`).
    public internal(set) var editor: EditorView
    /// The pane with the keyboard. It shows `editor`, or a Markdown
    /// preview.
    public internal(set) var keyPane: PaneLayout.Pane = 0
    /// The panes and the dividers between them.
    public let grid: PaneGridView
    /// The document the pane with the keyboard shows, through that
    /// pane's view of it.
    public var editorDocument: EditorDocument { editor.document }
    /// The window's tabs, in their order: its documents, and the
    /// Markdown previews of them (see
    /// EditorWindowController+MarkdownPreview.swift).
    public internal(set) var strip: [any PaneTab]
    var pinnedTabs: Set<DocumentID> = []
    /// The documents open in this window, in the order of their tabs.
    /// Never empty while the window is open.
    public var tabs: [WindowTab] { strip.compactMap { $0 as? WindowTab } }
    /// For each pane, the view it has on each document it has shown.
    /// One of them is the one it shows now.
    var paneViews: [PaneLayout.Pane: [DocumentID: EditorView]] = [:]
    /// Which tabs each pane holds: what its own bar shows while the
    /// window is split. Kept whole by `settlePaneTabs`.
    var paneTabs = PaneTabs(pane: 0, tabs: [])
    /// Each pane's own tab bar, while the window is split.
    var paneBars: [PaneLayout.Pane: TabBarView] = [:]
    /// Called once, when the window has closed and its documents with it.
    public var onClose: ((EditorWindowController) -> Void)?
    /// Called when anything a saved session records has changed: a
    /// caret, a file, the tabs, the panes, or the window's place.
    public var onStateChange: (() -> Void)?
    /// Called when the tabs, or what one of them says, have changed.
    var onTabsChange: (() -> Void)?

    /// The tab of the document `editor` shows: the one the pane with
    /// the keyboard shows, or the file of the preview it shows.
    public var currentTab: WindowTab {
        tabs.first { $0.id == editor.document.id } ?? tabs[0]
    }

    /// The tab the pane with the keyboard shows: a document's, or a
    /// Markdown preview's.
    public var currentItem: any PaneTab {
        shownID(in: keyPane).flatMap(item) ?? currentTab
    }

    /// The tab numbered `id`, of either kind.
    func item(_ id: DocumentID) -> (any PaneTab)? {
        strip.first { $0.id == id }
    }

    /// The number of the tab `pane` shows.
    func shownID(in pane: PaneLayout.Pane) -> DocumentID? {
        guard let view = grid.view(for: pane) else { return nil }
        if let shown = view as? EditorView { return shown.document.id }
        if let console = flowConsoles.first(where: { $0.view === view }) { return console.id }
        return markdownPreviews.first { $0.view === view }?.id
    }

    private var lastInfo: DocumentInfo? {
        get { currentTab.info }
        set { currentTab.info = newValue }
    }

    /// The draft name of the document being shown (see `WindowTab`).
    public var draftName: String {
        get { currentTab.draftName }
        set { currentTab.draftName = newValue }
    }

    /// Whether the document being shown has never been saved and has
    /// text in it: what a session keeps as a draft.
    public var isUntitledWithText: Bool { currentTab.isUntitledWithText }

    /// The text to keep as the draft of the document being shown, and
    /// the revision it is at. Nil for a file and for an empty document.
    public func draft() -> (text: String, revision: UInt64)? {
        currentTab.draft()
    }

    /// The revision of the shown document's text, as last reported.
    public var textRevision: UInt64? { lastInfo?.revision }

    /// What to do about a document with unsaved changes that is about
    /// to close.
    public enum SaveAnswer: Sendable {
        case save
        case discard
        case cancel
    }

    /// Asks what to do about the document `info` describes, which has
    /// unsaved changes and is about to close. An alert, unless a test
    /// answers for it.
    public var askToSave: (DocumentInfo) -> SaveAnswer = { info in
        let alert = NSAlert()
        alert.messageText = "Save changes to \"\(info.name)\"?"
        alert.informativeText = "Your changes will be lost if you do not save them."
        alert.addButton(withTitle: "Save")
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Don't Save")
        switch alert.runModal() {
        case .alertFirstButtonReturn: return .save
        case .alertThirdButtonReturn: return .discard
        default: return .cancel
        }
    }

    /// Both manual reverts and external changes replace the undo history.
    var askToRevert: (DocumentInfo) -> Bool = { info in
        let alert = NSAlert()
        alert.alertStyle = .warning
        let changed = info.disk == "changed"
        alert.messageText = changed ? "“\(info.name)” changed on disk." : "Revert “\(info.name)” to the saved version?"
        alert.informativeText = "Reloading from disk will discard your unsaved edits and undo history. This can’t be undone."
        alert.addButton(withTitle: changed ? "Keep My Changes" : "Cancel")
        alert.addButton(withTitle: changed ? "Reload" : "Revert").hasDestructiveAction = true
        return alert.runModal() == .alertSecondButtonReturn
    }

    /// Whether this window was opened for something that is waiting for
    /// it to close (`drift --wait`, as git runs its editor), or is a
    /// Quick Edit window. Such a window is not part of the saved
    /// session.
    public var isTransient = false

    /// Whether this is a Quick Edit window: small, on one file, closed
    /// by Escape (see EditorWindowController+QuickEdit.swift).
    public internal(set) var isQuickEdit = false
    /// Called when a Quick Edit window has become a window of the IDE.
    public var onPromote: ((EditorWindowController) -> Void)?
    /// Answers with the window of the IDE whose folder holds the file
    /// at a path, if there is one: where Open in Full Window puts a
    /// Quick Edit window's file, so that a project keeps one window.
    public var windowOnFolder: ((_ path: String) -> EditorWindowController?)?

    /// What doing things to the folder's files from the tree needs
    /// from outside: the Trash, and the questions asked first (see
    /// EditorWindowController+TreeFiles.swift).
    public var treeFiles = TreeFileActions()

    /// The frosted glass behind everything, as in ghostgrid.
    public let glass = NSVisualEffectView()
    /// The tabs across the top, while there is more than one document.
    public let tabBar = TabBarView(theme: .standard)
    /// How tall the tab bar is: nothing while it is hidden.
    private var tabBarHeight: NSLayoutConstraint?
    /// The windows a tab dragged off this window's bar may be dropped
    /// on, front to back (see EditorWindowController+TabDrag.swift).
    public var tabDropTargets: () -> [EditorWindowController] = {
        NSApp.orderedWindows.compactMap { $0.windowController as? EditorWindowController }
    }
    /// Makes a window of the IDE on `document`, as the app makes any
    /// other, and answers with it: what a tab taken out to a window of
    /// its own goes to (see EditorWindowController+TabDrag.swift).
    public var newWindow: ((_ document: EditorDocument) -> EditorWindowController?)?
    /// Where the caret is, over the panes: the folders down to the file
    /// in front and the things in it the caret is inside (see
    /// EditorWindowController+Breadcrumbs.swift).
    public let breadcrumbBar = BreadcrumbBarView(theme: .standard)
    /// The outline the crumbs come from, and the rest the window keeps
    /// for them.
    var crumbState = BreadcrumbState()
    /// The folders this window is on, in the order of the tree's top
    /// rows: none, one, or several (see
    /// EditorWindowController+Folders.swift).
    public internal(set) var folders: [Workspace] = [] {
        // Find in Files looks through all of them (docs/workspaces.md).
        didSet {
            search.folders = folders
            // A console of a folder the window is no longer on goes.
            if !flowConsoles.isEmpty { closeFlowConsolesOfGoneFolders() }
        }
    }
    /// The folder in front: that of the file in front, or else the
    /// first. What works on one folder (git, flows) works on this one;
    /// the lists (Go to File, Find in Files, tasks) cover `folders`. Nil for a window on no folder.
    public var workspace: Workspace? {
        guard folders.count > 1 else { return folders.first }
        return tabs.isEmpty ? folders.first : currentTab.path.flatMap(folder(of:)) ?? folders.first
    }
    /// The root of the folder in front when the window last looked:
    /// when another file's folder comes in front, what follows the
    /// folder in front follows it.
    var frontRoot: String? {
        didSet {
            if oldValue != frontRoot {
                discardChat()
                gitViews.closeAll()
            }
        }
    }
    let chatDock = NSView()
    let chatHandle = SidebarHandleView()
    var chat: ChatSheet?
    var chatProvider = Settings.AIProvider.copilot
    var localPort = 1234
    public var onAISettings: () -> Void = {}
    var chatWidth: CGFloat = 380
    private var chatWidthNow: NSLayoutConstraint?
    /// The folder's tree, down the left side while the window is on a
    /// folder and the sidebar has not been put away.
    public let sidebar = NSScrollView()
    /// What the sidebar shows.
    public let fileTree = FileTreeView(theme: .standard)
    /// How wide the sidebar is, until its edge is dragged.
    public static let sidebarWidth: CGFloat = 240
    /// The side's edge, which drags to make whatever is down the side
    /// wider or narrower. There only while the side is.
    public let sidebarHandle = SidebarHandleView()
    /// The row of symbols at the foot of the side, one for each thing
    /// that can be down it. There only while the side is.
    public let sideSwitcher = SideSwitcherView()
    /// How wide each thing down the side is, at the usual size of the
    /// side, where it was dragged or the session had it; one not here
    /// is at its usual width (`usualWidth`).
    private var sideWidths: [SideMode: CGFloat] = [:]
    /// What was down the side when a drag of its edge started, and how
    /// wide it was then, as it is drawn.
    private var sideAtDrag: (mode: SideMode, width: CGFloat)?

    /// What is down the left side of a window on a folder.
    public enum SideMode: Sendable {
        /// The folder's tree.
        case files
        /// The search of the folder.
        case search
        /// What has changed in the repository the folder is in.
        case changes
        /// The ways from sources to sinks that were found in the folder.
        case flows
        /// A panel that a feature added.
        case feature
    }

    /// What is down the side, while the sidebar shows.
    public private(set) var sideMode = SideMode.files
    /// The search of the folder, with the panel that asks for it and
    /// lists what it finds (see EditorWindowController+Search.swift).
    public let search = FolderSearchController(theme: .standard)
    /// The search panel: in the tree's place while a search is wanted.
    public var searchPanel: SearchPanelView { search.panel }
    /// How wide the side is while it holds the search panel: a line
    /// of a result needs more room than a file's name.
    public static let searchWidth: CGFloat = 340

    // git in this window: what is done with these is in
    // EditorWindowController+Git.swift.

    /// What has changed in the repository, in the tree's place while
    /// that is wanted.
    public let changesPanel = ChangesPanelView(theme: .standard)
    private let changesViewport = NSScrollView()
    private let searchViewport = NSScrollView()
    private var changesMinimum: NSLayoutConstraint?
    /// How wide the side is while it holds the changes panel.
    public static let changesWidth: CGFloat = 300

    // Flow in this window: what is done with these is in
    // EditorWindowController+Flow.swift.

    /// What flow found in the folder, in the tree's place while that
    /// is wanted.
    public let flowPanel = FlowPanelView(theme: .standard)
    /// How wide the side is while it holds the flow panel.
    public static let flowWidth: CGFloat = 380
    // Features in this window: what is done with these is in
    // EditorWindowController+Features.swift.

    /// The control channel, which knows what features have added. The
    /// app gives it to each window, and takes it away when it stops
    /// listening.
    public weak var control: ControlServer? {
        didSet { featuresChanged() }
    }

    /// A feature's panel, in the tree's place while one is wanted.
    public let featurePanel = FeaturePanelView(theme: .standard)
    /// How wide the side is while it holds a feature's panel.
    public static let featureWidth: CGFloat = 300
    /// Which feature's panel the side holds, if it holds one.
    public internal(set) var featurePanelShown: String?
    /// What features' status items say, as the status line last showed
    /// them.
    var featureStatusesShown: [String] = []
    /// How many times this window has asked the engine to list a
    /// document's marks: for a test to see that it asks only when it
    /// has to.
    var featureMarksListed = 0

    /// The look through the folder that is under way, or the last
    /// that was.
    var flowLook: FlowLook?
    /// The folder the look was made in: in a window of several, what
    /// it found is that folder's, whichever is in front.
    weak var flowFolder: Workspace?
    /// What the last look that finished found. Nil until one has.
    public internal(set) var flowFound: Flow.Progress?
    /// `flow.auto_look`: whether a look is made again by itself when
    /// the folder changes.
    public var flowAutoLook = true
    /// `flow.group_by`: how the list of flows is grouped when the
    /// window opens, and again whenever the setting changes.
    public var flowGroupingSetting = FlowGrouping.kind {
        didSet { flowPanel.adopt(flowGroupingSetting) }
    }
    /// Asked to set a setting of config.toml: the Flow Console's own.
    public var onSetting: ((String, TOMLValue) -> Void)?
    /// How many looks this window has started.
    var flowLooks = 0
    /// The commit looks are compared with, by its name (`HEAD`, or a
    /// branch), while only the flows a change touches are listed. Nil
    /// while every flow is.
    var flowSince: String?
    /// The one function looks are asked about (What Reaches Here,
    /// Where Does This Go). Nil while they are about the rules' ends.
    var flowAsk: Flow.Ask?
    /// What was asked, and how the list was cut, before the ask that
    /// is being looked for: put back if that ask finds no function.
    var flowAskReplaced: (ask: Flow.Ask?, since: String?, onlyChanged: Bool)?
    /// What the open path was last marked from (`updateFlowMarks`).
    var flowMarksState: FlowMarksState?
    /// For each document of the window, what the engine keeps of the
    /// open path in it. None for a document it keeps nothing in.
    var flowMarked: [DocumentID: FlowMarked] = [:]
    /// Whether what the look that is over found has been shown and
    /// said: it is said once.
    var flowShown = false
    /// Asks now and then how the look is getting on.
    var flowTimer: Timer?
    /// When what was found is to be looked for again, the folder
    /// having changed; and what goes off when it is time.
    var flowRefresh = FlowRefresh()
    var flowRefreshTimer: Timer?
    /// Whether the look that is under way was started by the folder
    /// changing, not by being asked for: it says less.
    var flowLookIsItsOwn = false
    /// The check of the folder's architecture rules that is under way,
    /// or the last that was, and the folder it is of.
    var archCheck: ArchCheck?
    /// Whether a check is under way, and how far it has read.
    var archChecking = false
    var archProgress: ArchRules.Progress?
    weak var archFolder: Workspace?
    /// What the last check that finished found. Nil until one has.
    public internal(set) var archFound: ArchRules.Progress?
    /// Why Is This and Make This the Sanctioned Way...: the summaries
    /// and the census they wait for (EditorWindowController+Capabilities.swift).
    var capabilityAsking = CapabilityAsking()
    /// Called when a check has finished and what it found is taken
    /// in, and when what was found is let go of.
    public var onArchitectureChecked: (() -> Void)?
    /// Asks now and then how the check is getting on.
    var archTimer: Timer?
    /// When the rules are to be checked again, the text or the folder
    /// having changed; and what goes off when it is time.
    var archRefresh = FlowRefresh(quiet: 0.5, longest: 4)
    var archRefreshTimer: Timer?
    /// The revision of each document's text the rules were last asked
    /// to be checked for.
    var archSeenRevision: [DocumentID: UInt64] = [:]
    /// Whether the check under way was asked for, and is to list what
    /// it finds.
    var archListWhenDone = false
    /// Asks now and then how the files still being read are getting on.
    var loadTimer: Timer?
    /// The window the graph is drawn in, while it is up.
    var flowGraphPanel: NSPanel?
    /// The graph, while it is up.
    var flowCanvas: FlowCanvasView? {
        (flowGraphPanel?.contentView as? NSScrollView)?.documentView as? FlowCanvasView
    }
    /// How the repository the folder is in stands, as last heard. Nil
    /// for a folder that is in none, and until git has said.
    public internal(set) var gitStatus: Git.Status?
    /// The header across the top (EditorWindowController+Header.swift).
    public let header = HeaderBarView()
    var titleBarConstraints: [NSLayoutConstraint] = []
    var fullScreenHeaderConstraints: [NSLayoutConstraint] = []
    /// The gate's program; nil where the app carries none, as in tests
    /// until one gives it.
    public var gateHelper: Assertions.GateHelper? = Assertions.GateHelper.of(app: Bundle.main.bundleURL)
    /// How the gate last said the working tree stands, and of which
    /// repository; whether a check is out, and wanted again; and how
    /// many have been made.
    public internal(set) var gateChecked: WindowHeader.Gate = .unknown
    var gateFolder: String?
    var gateRunning = false
    var gateWanted = false
    let gateInbox = HeaderGateInbox()
    let gateWork = DispatchGroup()
    var gateTimer: Timer?
    public internal(set) var gateChecks = 0
    /// What git has been asked for this window and has not answered.
    var gitAsked: Set<Git.RequestID> = []
    /// Tells this window when a repository changes.
    var gitObserver: Git.ObserverID?
    /// Watches the repository's own files when they are not in the
    /// folder (`Git.repositoryFolders`), and which folders those are.
    var repositoryWatcher: DirectoryWatcher?
    var repositoryWatched: [String] = []
    /// The worktree the folder is in, as git last said, if it is in
    /// one other than the repository's own folder: kept when git can
    /// no longer say, so that the window knows when it is removed.
    var worktreeRoot: String?
    /// Whether git has been asked how the repository stands and has
    /// not said yet; and whether it is to be asked again when it has.
    var gitStatusGeneration = UUID()
    var isAskingGitStatus = false
    var wantsGitStatusAgain = false
    /// The revision each open document was at when git was last told
    /// its text had changed, so that it is told of changes to the text
    /// and not of every move of the caret.
    var gitSeenRevision: [DocumentID: UInt64] = [:]
    /// How many times git has been asked how the repository stands:
    /// what tells a window that asked when it had no reason to from
    /// one that did not.
    var gitStatusAskings = 0
    /// What the last git command that offers choices offered: the
    /// branches to switch to, say. Kept for a test to choose from.
    var gitChoices: [PaletteItem] = []
    /// Git pages in this window: a file's changes, the log, and
    /// blame (see EditorWindowController+GitViews.swift).
    let gitViews = GitWindowViews()
    /// The fetch, pull, or push this window last started.
    let gitRemote = GitRemoteRun()
    /// How each of a window of several folders stands with git (see
    /// EditorWindowController+GitFolders.swift).
    let gitOfFolders = GitOfFolders()
    /// What the last git command that asks for a name is showing: what
    /// would be made of what is typed. Kept for a test to type into.
    var gitNaming: PaletteModel?
    /// Whether it has been said that there is no git.
    var toldNoGit = false
    /// Whether this window asks git anything (`git.enabled`).
    public var usesGit = true {
        didSet { if usesGit != oldValue { gitWasTurned() } }
    }
    /// Puts a question to the person before something that cannot be
    /// undone, and says whether they agreed. A test answers for them.
    lazy var confirmGit: (Git.Question) -> Bool = { [weak self] question in
        EditorWindowController.askInAnAlert(question, over: self?.window)
    }
    /// Asks where a new folder is to go, offering `suggested` first,
    /// and gives back its path, or nil if none was chosen. A test
    /// answers for the person.
    lazy var chooseFolder: (_ suggested: String) -> String? = { suggested in
        EditorWindowController.askForFolder(suggested)
    }

    // Open Folder and Close Folder: what is done with these is in
    // EditorWindowController+Folder.swift.

    /// Asks which folder Open Folder puts this window on, and gives
    /// back its path, or nil if none was chosen. A test answers for
    /// the person.
    public var askForFolderToOpen: () -> String? = { EditorWindowController.askForFolderToOpen() }
    /// Asks whether the tasks running in this window are to be stopped
    /// so that its folder can close. A test answers for the person.
    public var askToStopTasks: () -> Bool = { EditorWindowController.askToStopTasks() }
    /// Asks which folder Add Folder to Window adds. A test answers for
    /// the person.
    public var askForFolderToAdd: () -> String? = { EditorWindowController.askForFolderToAdd() }
    /// Asks whether every folder of the window may close, before Open
    /// Folder puts a window with several onto one. A test answers.
    public var askToCloseFolders: () -> Bool = { EditorWindowController.askToCloseFolders() }
    /// Asks which of the window's folders, by the names their top rows
    /// have, Remove Folder from Window takes away: its place, or nil
    /// for none. A test answers.
    public var chooseFolderToRemove: ([String]) -> Int? = { EditorWindowController.chooseFolderToRemove(among: $0) }
    /// The app's editor windows: where Open Folder looks for one that
    /// is already on the folder chosen.
    public var windowsOfTheApp: () -> [EditorWindowController] = {
        NSApp.orderedWindows.compactMap { $0.windowController as? EditorWindowController }
    }
    /// Called when Open Folder has put this window on a folder: the
    /// app remembers it among those opened lately.
    public var onFolderOpened: ((EditorWindowController) -> Void)?

    /// How wide the sidebar is now: nothing while it is hidden.
    private var sidebarWidthNow: NSLayoutConstraint?
    /// Whether the sidebar is wanted. It shows only while there is a
    /// folder as well.
    private var wantsSidebar = true
    /// Tell the window when something under one of its folders
    /// changes: one for each folder, in the same order.
    var folderWatchers: [DirectoryWatcher?] = []
    /// What kind of project the folder is, once that is known.
    public private(set) var profile: ProjectProfile?
    private var profileTimer: Timer?
    /// The document whose file the tree last selected, so that the tree
    /// follows a change of tab and is otherwise left as it was put.
    var revealed: DocumentID?

    /// Puts this window on `workspace`: its tree down the side, and its
    /// name in the title bar.
    public func openFolder(_ workspace: Workspace) {
        folders = [workspace]
        frontRoot = workspace.root
        buildTree(open: [[]], closed: [])
        fileTree.onExpandedChange = { [weak self] in self?.onStateChange?() }
        listenToTree()
        folderWatchers = [watcher(of: workspace)]
        profile = nil
        loadProfile(tries: 100)
        search.workspace = workspace
        layOutSidebar()
        revealed = nil
        refresh()
        // And how the repository it is in stands, if it is in one.
        gitStatus = nil
        refreshGit()
        // What was open before the window had a folder may be a file
        // of it.
        attachToServers()
        // What the folder requires of its paths, as it is now.
        architectureMayHaveChanged(at: .distantPast)
    }

    /// Takes this window off its folder, as closing the window lets go
    /// of it: the watcher, the profile, the search, git, flow, and the
    /// servers' news go, and the tree and all that takes its place down
    /// the side with them. The tabs stay, and what is typed in them.
    /// The window is then as one that never had a folder. Asks nothing:
    /// see `closeFolder(_:)`.
    func letGoOfFolder() {
        guard workspace != nil else { return }
        let hadKeyboard = keyboardIsInSide
        folderWatchers = []
        profileTimer?.invalidate()
        profileTimer = nil
        profile = nil
        folders = []
        frontRoot = nil
        fileTree.rootRows = false
        fileTree.rootDetails = [:]
        worktreeRoot = nil
        search.workspace = nil
        search.panel.field.stringValue = ""
        search.panel.replaceField.stringValue = ""
        search.panel.filesField.stringValue = ""
        forgetGit()
        forgetFlows()
        forgetArchitecture()
        stopHearingServers()
        fileTree.onOpen = nil
        fileTree.tree = FileTree { _ in [] }
        fileTree.marks = TreeMarks()
        revealed = nil
        // A feature's panel needs no folder; anything else of the
        // folder's gives its place back to the tree, which is gone.
        if sideMode != .feature { sideMode = .files }
        layOutSidebar()
        if hadKeyboard { window?.makeFirstResponder(editor) }
        restoreHighlight()
        // A window on no folder shows each of its files to a server.
        attachToServers()
        updateSubtitle()
        refresh()
    }

    /// Opens the file at `path`, a path from the folder's root, in a
    /// tab of this window.
    public func openFile(_ path: String) {
        guard let workspace, let file = workspace.file(relative: path) else { return }
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: file.absolute, in: workspace.session))
        } catch {
            show(error, doing: "open \((path as NSString).lastPathComponent) in")
        }
    }

    /// Opens `document` as `open` does. If all the window had was an
    /// empty document that was never touched, that one goes: a file
    /// takes its place, as it does in most editors.
    @discardableResult
    public func openInPlaceOfBlank(_ document: EditorDocument) -> WindowTab {
        var blank: WindowTab?
        if tabs.count == 1, tabs[0].id != document.id, let info = try? tabs[0].document.info(),
           info.path == nil, !info.dirty, info.length == 0 {
            blank = tabs[0]
        }
        let tab = open(document)
        if let blank { close(blank) }
        return tab
    }

    /// Shows the sidebar if there is a folder and it is wanted, and
    /// gives the panes the room if not.
    func layOutSidebar() {
        // Give the editor room on small screens. Restore both preferred
        // widths when the window grows or the chat is collapsed.
        let available = window?.contentView?.bounds.width ?? 0
        let right = chatDock.isHidden ? 0 : min(chatWidth, max(330, available - 220))
        chatWidthNow?.constant = right
        let review = sideMode == .changes && gitViews.surface?.page == .changes && gitViews.preview != nil
        let center = available - right
        // Keep the list and its patch together as the window narrows.
        let room = review ? max(center - 320, min(200, center - 220))
            : gitViews.surface?.page != nil ? center - 320
            : center - 210
        let shows = hasSide && wantsSidebar && room >= 160
        sidebar.isHidden = !(shows && sideMode == .files)
        searchPanel.isHidden = !(shows && sideMode == .search)
        searchViewport.isHidden = searchPanel.isHidden
        changesPanel.isHidden = !(shows && sideMode == .changes)
        changesViewport.isHidden = changesPanel.isHidden
        changesMinimum?.constant = max(220, theme.scaled(220))
        flowPanel.isHidden = !(shows && sideMode == .flows)
        featurePanel.isHidden = !(shows && sideMode == .feature)
        // As much wider as the look draws what is in it bigger.
        sidebarWidthNow?.constant = shows ? min(room, theme.scaled(width(of: sideMode))) : 0
        sidebarHandle.isHidden = !shows
        sideSwitcher.isHidden = !shows
        updateSideSwitcher()
        // The open path is marked only while its panel is shown.
        updateFlowMarks()
    }

    /// How wide `mode` is down the side before its edge is dragged, at
    /// the usual size of the side.
    public static func usualWidth(_ mode: SideMode) -> CGFloat {
        switch mode {
        case .files: sidebarWidth
        case .search: searchWidth
        case .changes: changesWidth
        case .flows: flowWidth
        case .feature: featureWidth
        }
    }

    /// How wide `mode` is down the side, at the usual size of the side.
    private func width(of mode: SideMode) -> CGFloat {
        sideWidths[mode] ?? Self.usualWidth(mode)
    }

    /// Makes `mode` as wide as `width` down the side, at the usual size
    /// of the side, within the bounds a sidebar may have.
    private func setWidth(_ width: CGFloat, of mode: SideMode) {
        let bounds = Session.Window.sidebarWidths
        let kept = CGFloat(min(max(Double(width), bounds.lowerBound), bounds.upperBound))
        sideWidths[mode] = kept == Self.usualWidth(mode) ? nil : kept
        layOutSidebar()
    }

    /// Gives the row at the foot of the side what there is to show,
    /// and which of it is shown.
    func updateSideSwitcher() {
        let panels = (control?.features.panels ?? []).map { SideView.Panel(id: $0.id, title: $0.title) }
        let chosen: SideView.Kind = switch sideMode {
        case .files: .files
        case .search: .search
        case .changes: .changes
        case .flows: .flows
        case .feature: .feature(featurePanelShown ?? "")
        }
        sideSwitcher.show(SideViews.all(hasFolder: workspace != nil, panels: panels), chosen: chosen)
    }

    /// A symbol in the row at the foot of the side was pressed: what
    /// it stands for goes down the side, as its command would put it.
    private func pickSide(_ kind: SideView.Kind) {
        switch kind {
        case .files: showFiles(nil)
        case .search: showFindInFiles(nil)
        case .changes: showChanges(nil)
        case .flows: showFlows(nil)
        case .console: showFlowConsole(nil)
        case .problems: showProblems(nil)
        case let .feature(id): showFeaturePanel(id: id)
        }
    }

    /// Whether there is anything to put down the side: a folder's
    /// tree and what goes in its place, or a feature's panel, which
    /// needs no folder.
    private var hasSide: Bool {
        workspace != nil || sideMode == .feature
    }

    /// Gives the side back to the folder's tree if `mode` has it:
    /// what was there has gone. A side that was put away stays away.
    func leaveSide(_ mode: SideMode) {
        guard sideMode == mode else { return }
        sideMode = .files
        layOutSidebar()
        onStateChange?()
    }

    /// Puts `mode` down the side, and shows the side if it was hidden.
    func showSide(_ mode: SideMode) {
        sideMode = mode
        wantsSidebar = true
        layOutSidebar()
        onStateChange?()
    }

    /// Whether the keyboard is somewhere in the side: the tree, the
    /// search panel's list, or one of its fields.
    var keyboardIsInSide: Bool {
        guard let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: sidebar) || view.isDescendant(of: searchPanel)
            || view.isDescendant(of: changesPanel) || view.isDescendant(of: flowPanel)
            || view.isDescendant(of: featurePanel)
    }

    /// Hides the sidebar, or brings it back.
    @objc public func toggleSidebar(_: Any?) {
        let hadKeyboard = keyboardIsInSide
        wantsSidebar.toggle()
        layOutSidebar()
        if !wantsSidebar, hadKeyboard {
            window?.makeFirstResponder(editor)
        }
        // What the search panel was picking out goes and comes with it.
        restoreHighlight()
        onStateChange?()
    }

    /// Brings every view of the documents in `ids` up to date: their
    /// files were written by something other than a save here, and the
    /// engine has read them again.
    func documentsWereReloaded(_ ids: [DocumentID]) {
        let reloaded = Set(ids)
        for views in paneViews.values {
            for (id, view) in views where reloaded.contains(id) {
                view.documentChangedInAnotherView()
            }
        }
        for tab in tabs where reloaded.contains(tab.id) {
            tab.info = (try? tab.document.info()) ?? tab.info
            tab.askedAboutDiskChange = false
            control?.documentReloaded(tab.id, path: tab.path)
        }
        refresh()
    }

    /// The engine did something a program outside drift asked of it
    /// that may have changed what is shown: the views of what it may
    /// have changed take in what their documents hold now, without
    /// being moved, and the title, the tabs, and the status line are
    /// brought up to date. A window that shows none of it does
    /// nothing: a program that asks a hundred things a second of one
    /// document costs the other windows nothing.
    public func engineWasAskedFromOutside(_ changed: Control.Changed = .everything) {
        let only: DocumentID?
        switch changed {
        case .everything:
            only = nil
        case let .document(id):
            guard tabs.contains(where: { $0.id == id }) else { return }
            only = id
        case let .view(asked):
            // A view of one of this window's documents: a tab's own,
            // or a split's.
            let shown = paneViews.values.lazy.flatMap(\.values).first { $0.document.view == asked }?.document.id
            guard let id = shown ?? tabs.first(where: { $0.document.view == asked })?.id else { return }
            only = id
        }
        for views in paneViews.values {
            for (id, view) in views where only == nil || id == only { view.documentChangedInAnotherView() }
        }
        for tab in tabs where only == nil || tab.id == only { tab.info = (try? tab.document.info()) ?? tab.info }
        refresh()
    }

    /// Reads the folder again: something in it has changed.
    public func reloadFolder() {
        guard workspace != nil, !closesIfWorktreeIsGone() else { return }
        fileTree.tree.reload()
        // One gathering at a time: a build writes thousands of files,
        // and each change would start another. Each folder's own.
        for folder in folders where (try? folder.status())?.indexing != true {
            try? folder.refresh()
        }
        loadProfile(tries: 100)
        // What changed may be what git would say has changed.
        refreshGit()
        // And what flow found may no longer be what there is to find.
        flowsMayHaveChanged()
        architectureMayHaveChanged()
        // A console says what the folder's rules say now.
        updateFlowConsoles()
    }

    /// Asks what kind of project the folder is, and asks again shortly
    /// while its files are still being gathered.
    func loadProfile(tries: Int) {
        profileTimer?.invalidate()
        profileTimer = nil
        guard let workspace, let found = try? workspace.profile() else { return }
        profile = found
        updateSubtitle()
        if found.indexing, tries > 0 {
            profileTimer = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: false) { [weak self] _ in
                MainActor.assumeIsolated { self?.loadProfile(tries: tries - 1) }
            }
        }
    }

    /// Under the title: the folder, and what kind of project it is; or
    /// that this is a Quick Edit window.
    func updateSubtitle() {
        guard let workspace else {
            window?.subtitle = isQuickEdit ? "Quick Edit" : ""
            return
        }
        let summary = profile?.summary ?? ""
        window?.subtitle = summary.isEmpty ? workspace.name : "\(workspace.name) - \(summary)"
    }

    /// When a file of another of the window's folders comes in front,
    /// what works on the folder in front goes to that one: the search,
    /// the kind of project and its tasks, git, and the name under the
    /// title.
    func noteFolderInFront() {
        let root = workspace?.root
        guard root != frontRoot else { return }
        frontRoot = root
        guard let workspace else { return }
        search.workspace = workspace
        profile = nil
        loadProfile(tries: 100)
        updateSubtitle()
        gitFolderCameInFront()
        refreshGit()
        architectureMayHaveChanged(at: .distantPast)
    }

    /// Selects the shown document's file in the tree, when the document
    /// shown has changed.
    private func revealCurrent() {
        noteFolderInFront()
        let current = currentTab
        guard workspace != nil, revealed != current.id else { return }
        revealed = current.id
        if let path = current.path, let inTree = treePath(ofWhole: path) {
            fileTree.tree.reveal(inTree)
        }
    }
    private let status = WorkStatusField(labelWithString: "")
    private let activityButton = NSButton(title: "Activity", target: nil, action: nil)
    private let moreButton = NSButton(title: "More", target: nil, action: nil)
    private var recentWork = WorkHistory()

    func recordWork(_ text: String) {
        recentWork.record(text)
        activityButton.image = NSImage(systemSymbolName: recentWork.failed ? "exclamationmark.circle" : "waveform.path.ecg", accessibilityDescription: "Activity")
    }

    @objc public func showWork(_: Any?) {
        let menu = NSMenu()
        func info(_ title: String) {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            item.isEnabled = false
            menu.addItem(item)
        }
        var live = underWay
        if archChecking { live.append("Checking architecture rules") }
        if let progress = gitRemoteProgress { live.append(progress) }
        if let chat, !chatDock.isHidden { live.append(chat.status.stringValue) }
        for text in live where !text.isEmpty { info(text) }
        if !live.isEmpty { menu.addItem(.separator()) }
        if recentWork.entries.isEmpty { info("No recent messages") }
        for text in recentWork.entries {
            let item = DesktopMenuItem(String(text.prefix(96))) { DesktopMenuItem.copyText(text) }
            item.toolTip = text
            menu.addItem(item)
        }
        if !recentWork.entries.isEmpty {
            menu.addItem(DesktopMenuItem("Clear Activity") { [weak self] in
                self?.recentWork.clear()
                self?.recordWork("")
            })
        }
        menu.addItem(.separator())
        menu.addItem(DesktopMenuItem("Review Git Changes") { [weak self] in self?.showChanges(nil) })
        menu.addItem(DesktopMenuItem("Recheck Rules") { [weak self] in self?.checkArchitectureRules(nil) })
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: activityButton.bounds.maxY), in: activityButton)
    }


    // Find in a document: what is done with these is in
    // EditorWindowController+Find.swift.

    /// The find bar, under the panes while something is being looked
    /// for in a document.
    public let findBar = FindBarView(theme: .standard)
    /// How tall the find bar is: nothing while it is hidden.
    var findBarHeight: NSLayoutConstraint?
    /// What the find bar is looking for, and how that went.
    var find = DocumentFind()
    /// The document the last find was asked of: what the bar says is
    /// about that one.
    var foundIn: DocumentID?
    /// The document Find in Selection was turned on in, while it is on.
    var findKeptIn: DocumentID?
    /// Called when what is picked out in every document's text has
    /// changed, so that other windows can show it too.
    public var onHighlightChange: (() -> Void)?
    /// The pins, as chips at the left of the status line (see
    /// EditorWindowController+Pins.swift).
    public let pinBar = PinBarView(theme: .standard)
    /// Draws every pane again: what is picked out in the text changed.
    public func redrawEditors() {
        for views in paneViews.values {
            for view in views.values { view.needsDisplay = true }
        }
    }

    /// Which version of drift is running, at the left of the status
    /// line. Hidden while none is given.
    let versionField = NSTextField(labelWithString: "")

    /// What the version field says, such as "v0.1.15". Nil hides it,
    /// and the update button takes its place at the edge.
    public var versionLabel: String? {
        didSet {
            versionField.stringValue = versionLabel ?? ""
            versionField.isHidden = versionLabel == nil
            // The one that goes first, so that the two never hold at once.
            let (on, off) = versionLabel == nil ? (updateAfterEdge, updateAfterVersion) : (updateAfterVersion, updateAfterEdge)
            off?.isActive = false
            on?.isActive = true
        }
    }

    /// Where the update button starts: at the edge, or after the
    /// version when there is one.
    private var updateAfterEdge: NSLayoutConstraint?
    private var updateAfterVersion: NSLayoutConstraint?

    /// Offers an update, at the left of the status line, while there is
    /// one. Hidden otherwise.
    let updateButton = NSButton(title: "", target: nil, action: nil)
    /// How much of an update has come down, under the button's words.
    let updateBar = UpdateProgressBar()

    /// What the update button says. Nil, the usual case, hides it.
    public var updateLabel: String? {
        didSet {
            updateButton.title = updateLabel ?? ""
            updateButton.isHidden = updateLabel == nil
            styleUpdateButton()
        }
    }

    /// How much of an update has come down, in a thin bar under the
    /// button's words. Nil, the usual case, hides it.
    public var updateProgress: UpdateNotice.Progress? {
        didSet { updateBar.progress = updateProgress }
    }

    /// What the update button says when the pointer rests on it.
    public var updateHelp: String? {
        didSet { updateButton.toolTip = updateHelp }
    }

    /// The update button was pressed.
    public var onUpdate: (() -> Void)?

    /// Where the status text is, in the window's content.
    var statusFrame: NSRect { status.frame }
    /// What the status text is written in.
    var statusFont: NSFont? { status.font }

    /// What the status line says.
    var statusText: String { StatusLine.fitted(said: statusSaid, rest: statusRest, columns: 0) }
    /// The status line as it is shown: fitted to its room.
    var statusShown: String { status.stringValue }
    /// What the status line has to say: something just said, and what
    /// is always there.
    private var statusSaid: String?
    private var statusRest: [String] = []
    /// Tells this window when the status line's room changes.
    private var statusRoomObserver: NSObjectProtocol?
    /// The status line's room, with the length each is at the config's
    /// font size: what is around it and between what is in it, and how
    /// tall the pins are. The look makes each as much bigger as it
    /// makes the words.
    private var statusRoom: [(constraint: NSLayoutConstraint, length: CGFloat)] = []

    /// Gives the status line its words, button, pins, and room at the
    /// size the look draws them.
    private func layOutStatus() {
        status.font = theme.mono(11)
        versionField.font = theme.mono(11)
        for (constraint, length) in statusRoom {
            constraint.constant = theme.scaled(length)
        }
        styleUpdateButton()
        fitStatus()
    }

    /// Shows the status line in the room it has, cutting what was said
    /// at its end if there is not room for all of it.
    private func fitStatus() {
        let advance = ("0" as NSString).size(withAttributes: [.font: status.font ?? theme.mono(11)]).width
        // The pins give way to the text when both cannot fit, which is
        // also what happens for a moment when the text was fitted to
        // more room than it has now (its words grew, or the window
        // narrowed). What was said can be cut, so it gives that room
        // back: fitted to what is left with the pins whole, the text
        // leaves the pins their room.
        let pinsShort = max(0, pinBar.intrinsicContentSize.width - pinBar.frame.width)
        // A field keeps two points clear at each end of its text.
        let tools = activityButton.intrinsicContentSize.width + moreButton.intrinsicContentSize.width + 2 * theme.scaled(8)
        status.controlsWidth = tools
        let room = status.bounds.width - status.controlsWidth - pinsShort - 4
        let columns = advance > 0 ? max(1, Int((room / advance).rounded(.down))) : 0
        let fitted = StatusLine.fitted(said: statusSaid, rest: statusRest, columns: columns)
        if status.stringValue != fitted { status.stringValue = fitted }
    }

    // Keep each list independently scrollable until its controls would
    // crowd it out. Then let the entire form scroll as well.
    private static func installPanel(_ panel: NSView, in viewport: NSScrollView) -> NSLayoutConstraint {
        viewport.hasVerticalScroller = true
        viewport.scrollerStyle = .overlay
        viewport.autohidesScrollers = true
        viewport.drawsBackground = false
        viewport.isHidden = true
        viewport.documentView = panel
        panel.translatesAutoresizingMaskIntoConstraints = false
        let clip = viewport.contentView
        let preferred = panel.heightAnchor.constraint(equalTo: clip.heightAnchor)
        preferred.priority = .defaultHigh
        let minimum = panel.heightAnchor.constraint(greaterThanOrEqualToConstant: 0)
        NSLayoutConstraint.activate([
            panel.topAnchor.constraint(equalTo: clip.topAnchor),
            panel.leadingAnchor.constraint(equalTo: clip.leadingAnchor),
            panel.widthAnchor.constraint(equalTo: clip.widthAnchor),
            preferred, minimum,
        ])
        return minimum
    }

    public init(document: EditorDocument, theme: EditorTheme = .standard, contentSize: NSSize = NSSize(width: 1100, height: 720)) {
        TestWindows.keepOffScreen()
        editor = EditorView(document: document, theme: theme)
        grid = PaneGridView(first: editor)
        strip = [WindowTab(document: document)]
        grid.dividerColor = theme.divider
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: contentSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.titlebarAppearsTransparent = true
        window.tabbingMode = .disallowed
        window.isOpaque = false
        window.backgroundColor = .clear
        window.minSize = NSSize(width: 420, height: 240)
        window.isReleasedWhenClosed = false

        glass.material = .hudWindow
        glass.blendingMode = .behindWindow
        glass.state = .active
        window.contentView = glass

        status.font = theme.mono(11)
        status.textColor = Rice.subtext
        status.alignment = .right
        status.lineBreakMode = .byTruncatingHead

        versionField.font = theme.mono(11)
        versionField.textColor = Rice.subtext
        versionField.isHidden = true
        versionField.toolTip = "The version of drift that is running"
        versionField.setContentHuggingPriority(.required, for: .horizontal)
        versionField.lineBreakMode = .byTruncatingTail
        versionField.setContentCompressionResistancePriority(NSLayoutConstraint.Priority(350), for: .horizontal)

        updateButton.isBordered = false
        updateButton.isHidden = true
        updateButton.font = theme.mono(11, weight: .medium)
        updateButton.setContentHuggingPriority(.required, for: .horizontal)
        updateButton.cell?.lineBreakMode = .byTruncatingTail
        updateButton.setContentCompressionResistancePriority(NSLayoutConstraint.Priority(450), for: .horizontal)
        status.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        tabBar.theme = theme
        tabBar.isHidden = true
        breadcrumbBar.theme = theme
        breadcrumbBar.isHidden = true
        fileTree.theme = theme
        fileTree.autoresizingMask = [.width]
        sidebar.documentView = fileTree
        sidebar.drawsBackground = false
        sidebar.hasVerticalScroller = true
        sidebar.autohidesScrollers = true
        sidebar.scrollerStyle = .overlay
        sidebar.isHidden = true
        findBar.theme = theme
        findBar.isHidden = true
        let searchPanel = search.panel
        searchPanel.theme = theme
        searchPanel.isHidden = true
        changesPanel.theme = theme
        changesPanel.isHidden = true
        flowPanel.theme = theme
        flowPanel.isHidden = true
        featurePanel.theme = theme
        featurePanel.isHidden = true
        sideSwitcher.theme = theme
        sideSwitcher.isHidden = true
        pinBar.theme = theme
        changesMinimum = Self.installPanel(changesPanel, in: changesViewport)
        changesMinimum?.constant = max(220, theme.scaled(220))
        _ = Self.installPanel(searchPanel, in: searchViewport)
        for view in [sidebar, searchViewport, changesViewport, flowPanel, featurePanel, sideSwitcher, tabBar, breadcrumbBar, grid, findBar, status, versionField, updateButton, activityButton, moreButton, pinBar] {
            view.translatesAutoresizingMaskIntoConstraints = false
            glass.addSubview(view)
        }
        let sidebarWidthNow = sidebar.widthAnchor.constraint(equalToConstant: 0)
        self.sidebarWidthNow = sidebarWidthNow
        // The tree's edge, over what is either side of it.
        sidebarHandle.translatesAutoresizingMaskIntoConstraints = false
        sidebarHandle.isHidden = true
        glass.addSubview(sidebarHandle)
        NSLayoutConstraint.activate([
            sidebarHandle.centerXAnchor.constraint(equalTo: sidebar.trailingAnchor),
            sidebarHandle.topAnchor.constraint(equalTo: sidebar.topAnchor),
            sidebarHandle.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
            sidebarHandle.widthAnchor.constraint(equalToConstant: SidebarHandleView.width),
        ])
        let chatWidthNow = chatDock.widthAnchor.constraint(equalToConstant: 0)
        self.chatWidthNow = chatWidthNow
        for view in [chatDock, chatHandle] {
            view.isHidden = true
            view.translatesAutoresizingMaskIntoConstraints = false
            glass.addSubview(view)
        }
        NSLayoutConstraint.activate([
            chatWidthNow,
            chatDock.trailingAnchor.constraint(equalTo: glass.trailingAnchor),
            chatDock.topAnchor.constraint(equalTo: sidebar.topAnchor),
            chatDock.bottomAnchor.constraint(equalTo: findBar.bottomAnchor),
            chatHandle.widthAnchor.constraint(equalToConstant: SidebarHandleView.width),
            chatHandle.centerXAnchor.constraint(equalTo: chatDock.leadingAnchor),
            chatHandle.topAnchor.constraint(equalTo: chatDock.topAnchor),
            chatHandle.bottomAnchor.constraint(equalTo: chatDock.bottomAnchor),
        ])
        let tabBarHeight = tabBar.heightAnchor.constraint(equalToConstant: 0)
        self.tabBarHeight = tabBarHeight
        let findBarHeight = findBar.heightAnchor.constraint(equalToConstant: 0)
        self.findBarHeight = findBarHeight
        let updateAfterEdge = updateButton.leadingAnchor.constraint(equalTo: glass.leadingAnchor, constant: 12)
        moreButton.action = #selector(showContextMenu(_:))
        moreButton.isBordered = false
        moreButton.image = NSImage(systemSymbolName: "ellipsis.circle", accessibilityDescription: "More actions")
        moreButton.imagePosition = .imageOnly
        moreButton.controlSize = .small
        moreButton.setContentHuggingPriority(.required, for: .horizontal)
        moreButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        moreButton.setAccessibilityLabel("Show Context Menu")
        moreButton.toolTip = "More actions for the focused item (Shift-F10)"
        activityButton.action = #selector(showWork(_:))
        activityButton.isBordered = false
        activityButton.setContentHuggingPriority(.required, for: .horizontal)
        activityButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        activityButton.controlSize = .small
        activityButton.toolTip = "Running work and recent messages. Choose a message to copy it."
        let updateAfterVersion = updateButton.leadingAnchor.constraint(equalTo: versionField.trailingAnchor, constant: 12)
        self.updateAfterEdge = updateAfterEdge
        self.updateAfterVersion = updateAfterVersion
        // The status line's room, at the config's font size.
        let statusRoom: [(constraint: NSLayoutConstraint, length: CGFloat)] = [
            // What is above it ends a little above it.
            (sideSwitcher.bottomAnchor.constraint(equalTo: status.topAnchor, constant: -4), -4),
            (sideSwitcher.heightAnchor.constraint(equalToConstant: SideSwitcherView.height), SideSwitcherView.height),
            (findBar.bottomAnchor.constraint(equalTo: status.topAnchor, constant: -4), -4),
            (status.bottomAnchor.constraint(equalTo: glass.bottomAnchor, constant: -6), -6),
            // The version, then the update button, then the pins, then
            // the status text; the button takes no room while it is
            // hidden, nor do the pins while there are none. Without a
            // version the button starts at the edge.
            (versionField.leadingAnchor.constraint(equalTo: glass.leadingAnchor, constant: 12), 12),
            (updateAfterEdge, 12),
            (updateAfterVersion, 12),
            (activityButton.leadingAnchor.constraint(equalTo: status.leadingAnchor), 0),
            (moreButton.leadingAnchor.constraint(equalTo: activityButton.trailingAnchor, constant: 8), 8),
            (pinBar.leadingAnchor.constraint(equalTo: updateButton.trailingAnchor, constant: 12), 12),
            (pinBar.heightAnchor.constraint(equalToConstant: 16), 16),
            (status.leadingAnchor.constraint(equalTo: pinBar.trailingAnchor, constant: 12), 12),
            (status.trailingAnchor.constraint(equalTo: glass.trailingAnchor, constant: -12), -12),
        ]
        self.statusRoom = statusRoom
        NSLayoutConstraint.activate(statusRoom.map(\.constraint))
        // Version and update text can truncate, but Activity and More must remain clickable.
        moreButton.trailingAnchor.constraint(lessThanOrEqualTo: status.trailingAnchor).isActive = true
        // No version until one is given.
        updateAfterVersion.isActive = false
        NSLayoutConstraint.activate([
            // placeHeader() pins both the sidebar and the tab strip below the header.
            sidebar.leadingAnchor.constraint(equalTo: glass.leadingAnchor),
            sidebarWidthNow,
            // The row of symbols under whatever is down the side.
            sidebar.bottomAnchor.constraint(equalTo: sideSwitcher.topAnchor),
            sideSwitcher.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            sideSwitcher.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            // The search panel, when it is wanted, exactly where the
            // tree is.
            searchViewport.topAnchor.constraint(equalTo: sidebar.topAnchor),
            searchViewport.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            searchViewport.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            searchViewport.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
            // And the changes panel.
            changesViewport.topAnchor.constraint(equalTo: sidebar.topAnchor),
            changesViewport.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            changesViewport.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            changesViewport.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
            flowPanel.topAnchor.constraint(equalTo: sidebar.topAnchor),
            flowPanel.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            flowPanel.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            flowPanel.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
            featurePanel.topAnchor.constraint(equalTo: sidebar.topAnchor),
            featurePanel.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            featurePanel.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            featurePanel.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
            tabBar.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            tabBar.trailingAnchor.constraint(equalTo: chatDock.leadingAnchor),
            tabBarHeight,
            // Then the breadcrumbs, when there are any.
            grid.topAnchor.constraint(equalTo: breadcrumbBar.bottomAnchor),
            grid.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            grid.trailingAnchor.constraint(equalTo: chatDock.leadingAnchor),
            // Under the panes, the find bar when it is wanted.
            grid.bottomAnchor.constraint(equalTo: findBar.topAnchor),
            findBar.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            findBar.trailingAnchor.constraint(equalTo: chatDock.leadingAnchor),
            findBarHeight,
            updateButton.centerYAnchor.constraint(equalTo: status.centerYAnchor),
            versionField.firstBaselineAnchor.constraint(equalTo: status.firstBaselineAnchor),
            activityButton.centerYAnchor.constraint(equalTo: status.centerYAnchor),
            moreButton.centerYAnchor.constraint(equalTo: status.centerYAnchor),
            pinBar.centerYAnchor.constraint(equalTo: status.centerYAnchor),
        ])
        // Under the button, in the room below the status line: it
        // takes none from the line.
        updateBar.translatesAutoresizingMaskIntoConstraints = false
        glass.addSubview(updateBar)
        NSLayoutConstraint.activate([
            updateBar.leadingAnchor.constraint(equalTo: updateButton.leadingAnchor),
            updateBar.trailingAnchor.constraint(equalTo: updateButton.trailingAnchor),
            updateBar.topAnchor.constraint(equalTo: updateButton.bottomAnchor),
            updateBar.heightAnchor.constraint(equalToConstant: UpdateProgressBar.thickness),
        ])

        super.init(window: window)
        activityButton.target = self
        moreButton.target = self
        activityButton.imagePosition = .imageOnly
        activityButton.setAccessibilityLabel("Show Activity")
        recordWork("")
        TestWindows.keepOffScreen(window)
        window.delegate = self
        placeHeader()
        header.chatButton.target = self
        header.chatButton.action = #selector(showChat(_:))
        var startWidth: CGFloat = 0
        chatHandle.onBegin = { [weak self] in startWidth = self?.chatDock.frame.width ?? 0 }
        chatHandle.onDrag = { [weak self] distance in
            guard let self else { return }
            chatWidth = min(720, max(330, (startWidth - distance).rounded()))
            layOutSidebar()
        }
        window.center()
        window.initialFirstResponder = editor
        adopt(editor)
        tabs[0].holder = editor
        paneViews[0] = [document.id: editor]
        watchLoading()
        grid.onLayoutChange = { [weak self] in self?.onStateChange?() }
        sidebarHandle.onBegin = { [weak self] in
            guard let self else { return }
            // This window's look now, not the one it was made with.
            sideAtDrag = (sideMode, self.theme.scaled(width(of: sideMode)))
        }
        sidebarHandle.onDrag = { [weak self] distance in
            guard let self, let start = sideAtDrag else { return }
            // Kept as wide as it would be at the usual size, so that it
            // grows with the text as the usual width does.
            let scale = self.theme.scale > 0 ? self.theme.scale : 1
            setWidth(((start.width + distance) / scale).rounded(), of: start.mode)
            onStateChange?()
        }
        status.textColor = theme.statusText
        versionField.textColor = theme.statusText
        // A window opened while the text is bigger starts that big.
        layOutStatus()
        // Its room changes with the window and with the pins beside it.
        status.postsFrameChangedNotifications = true
        statusRoomObserver = NotificationCenter.default.addObserver(
            forName: NSView.frameDidChangeNotification, object: status, queue: nil
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.fitStatus() }
        }
        updateButton.target = self
        updateButton.action = #selector(updatePressed(_:))
        sideSwitcher.onPick = { [weak self] kind in self?.pickSide(kind) }
        tabBar.onSelect = { [weak self] index in
            guard let self, strip.indices.contains(index) else { return }
            select(strip[index])
        }
        tabBar.onClose = { [weak self] index in
            guard let self, strip.indices.contains(index) else { return }
            close(item: strip[index])
        }
        tabBar.onMove = { [weak self] index, gap in self?.moveTab(from: index, to: gap) }
        tabBar.onDropOutside = { [weak self] index, point in self?.dropTab(index, at: point) }
        tabBar.onMenu = { [weak self] index in self?.tabMenu(for: index) }
        wireFindBar()
        wireSearch()
        wirePins()
        wireChanges()
        wireFlows()
        wireFeatures()
        wireBreadcrumbs()
        refresh()
    }

    /// Brings the tab bars up to date with the tabs: what each is
    /// called, which have unsaved changes, and which one is shown. One
    /// pane has the window's bar, there while there is a tab to close
    /// (see `TabBarRule`); split, each pane has a bar of its own, with
    /// the tabs it holds, and the window's goes.
    private func reloadTabBar() {
        settlePaneTabs()
        let split = isSplit
        tabBar.items = barItems(strip, current: shownID(in: keyPane))
        let shows = !split && TabBarRule.shows(
            tabCount: strip.count, onlyTabHasFile: strip.first?.path != nil, isTransient: isTransient || isQuickEdit
        )
        if tabBar.isHidden == shows {
            tabBar.isHidden = !shows
            tabBarHeight?.constant = shows ? tabBar.barHeight : 0
        }
        grid.headerHeight = split ? tabBar.barHeight : 0
        for pane in grid.arrangement.panes {
            guard split else {
                grid.setHeader(nil, for: pane)
                continue
            }
            let bar = paneBars[pane] ?? makePaneBar(for: pane)
            paneBars[pane] = bar
            grid.setHeader(bar, for: pane)
            bar.items = barItems(items(in: pane), current: shownID(in: pane))
        }
        paneBars = split ? paneBars.filter { grid.arrangement.contains($0.key) } : [:]
    }

    /// What a bar shows of `tabs`, `current` being the one its pane
    /// shows. A file that is in none of the window's folders says which
    /// folder it is in, as one kept from a folder before is.
    private func barItems(_ tabs: [any PaneTab], current: DocumentID?) -> [TabBarView.Item] {
        let titles = TabTitles.unique(tabs.map { (name: $0.title, path: $0.path) }, isOutside: isOutsideFolders)
        return zip(tabs, titles).map { tab, title in
            TabBarView.Item(title: pinnedTabs.contains(tab.id) ? "◆ " + title : title, isDirty: tab.isDirty, isCurrent: tab.id == current, isPreview: tab.isPreview)
        }
    }

    @objc private func updatePressed(_: Any?) {
        onUpdate?()
    }

    /// The button's words in the accent color: the one thing in the
    /// status line that can be pressed.
    private func styleUpdateButton() {
        updateButton.attributedTitle = NSAttributedString(
            string: updateButton.title,
            attributes: [.foregroundColor: Rice.focus, .font: theme.mono(11, weight: .medium)]
        )
    }

    /// The look of the panes, the dividers, and the status line. Set it
    /// to restyle the window, for instance after the settings
    /// changed.
    public var theme: EditorTheme {
        get { editor.theme }
        set {
            // The views that are not showing just now, too.
            let previousScale = theme.scale
            for views in paneViews.values {
                for view in views.values { view.theme = newValue }
            }
            peek?.theme = newValue
            tabBar.theme = newValue
            for bar in paneBars.values { bar.theme = newValue }
            breadcrumbBar.theme = newValue
            fileTree.theme = newValue
            findBar.theme = newValue
            if !findBar.isHidden { findBarHeight?.constant = findBar.barHeight }
            refreshHeader()
            palette?.restyle(newValue)
            if newValue.scale != previousScale {
                tip.zoom(from: previousScale, to: newValue.scale)
                if isShowingCompletions { showCompletions() }
            }
            searchPanel.theme = newValue
            changesPanel.theme = newValue
            gitViews.surface?.theme = newValue
            gitViews.history?.browser.restyle(newValue)
            for session in gitViews.recent { session.browser.restyle(newValue) }
            gitViews.blameView?.theme = newValue
            gitViews.historyPane?.theme = newValue
            gitViews.changes?.theme = newValue
            flowPanel.theme = newValue
            featurePanel.theme = newValue
            sideSwitcher.theme = newValue
            flowCanvas?.theme = newValue
            pinBar.theme = newValue
            chat?.restyle(newValue)
            for preview in markdownPreviews {
                preview.view.theme = newValue
                preview.drawn = nil
            }
            for console in flowConsoles { console.view.theme = newValue }
            grid.dividerColor = newValue.divider
            status.textColor = newValue.statusText
            versionField.textColor = newValue.statusText
            // The side, the tab bar, the breadcrumbs, and the status
            // line are as big as the look makes them.
            layOutSidebar()
            if !tabBar.isHidden { tabBarHeight?.constant = tabBar.barHeight }
            if !paneBars.isEmpty { grid.headerHeight = tabBar.barHeight }
            layOutBreadcrumbs()
            layOutStatus()
            // Drawn again in the new look.
            updateMarkdownPreviews()
        }
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    // MARK: Panes

    /// Every pane's editor, in reading order: left before right, top
    /// before bottom. A pane that shows a Markdown preview has none.
    public var editors: [EditorView] {
        grid.arrangement.panes.compactMap { grid.view(for: $0) as? EditorView }
    }

    /// Whether the window is in more than one pane.
    public var isSplit: Bool { grid.arrangement.panes.count > 1 }

    /// How far one press of a resize key moves a divider, in points.
    /// Ghostty's default for resize_split.
    public static let resizeStep: CGFloat = 10

    private func adopt(_ pane: EditorView) {
        pane.highlightScope = highlightScope
        pane.onChange = { [weak self] view in self?.paneChanged(view) }
        pane.onFocus = { [weak self] view in self?.paneTookFocus(view) }
        // Escape in the text puts the find bar away, and closes a
        // Quick Edit window.
        pane.onEscape = { [weak self] _ in self?.escapePressed() ?? false }
        // A click with Command held, which has put the caret there,
        // goes to the definition of what was clicked.
        pane.onCommandClick = { [weak self] _ in self?.goToDefinition(nil) }
        // What is typed may ask a language server something; a list of
        // completions takes the keys that are its own; and a pointer
        // at rest asks what is under it.
        pane.onType = { [weak self] view, text in self?.typed(text, in: view) }
        pane.onAssistKey = { [weak self] view, key in self?.assistKey(key, in: view) ?? false }
        pane.onPointerRest = { [weak self] view, position in self?.pointerRested(at: position, in: view) }
        // A Markdown preview of the file follows where it is scrolled.
        pane.onScrollFollowed = { [weak self] view in self?.editorScrolled(view) }
        // A right click offers what drift does at the place clicked.
        pane.onMenu = { [weak self] view in self?.editorMenu(for: view) }
        pane.onKey = { [weak self] view, event in self?.taskKey(event, in: view) ?? false }
    }

    /// Only one pane among several fades when it loses the keyboard.
    func updateFading() {
        for pane in editors { pane.fadesWhenUnfocused = isSplit }
    }

    private func paneChanged(_ view: EditorView) {
        // What one pane types, the others show. Each asks the engine
        // where its own cursors were carried to.
        let revision = view.document.state?.revision
        peekFollows(view)
        for other in editors where other !== view && other.document.id == view.document.id
            && other.document.state?.revision != revision {
            other.documentChangedInAnotherView()
        }
        // What was said about where the caret was is said no longer.
        notice = nil
        if view === editor { assistAfterChange() }
        gitNotes(view.document)
        gitViewsNote(view.document)
        architectureNotes(view.document)
        refresh()
    }

    // MARK: Tabs

    private func tab(of view: EditorView) -> WindowTab? {
        tabs.first { $0.id == view.document.id }
    }

    /// Opens `document` as a tab after the current one and shows it in
    /// the pane with the keyboard. A document that is already a tab is
    /// shown, and nothing is added.
    @discardableResult
    public func open(_ document: EditorDocument) -> WindowTab {
        if let existing = tabs.first(where: { $0.id == document.id }) {
            select(existing)
            return existing
        }
        let tab = WindowTab(document: document)
        let current = strip.firstIndex { $0 === currentItem } ?? strip.count - 1
        strip.insert(tab, at: current + 1)
        select(tab)
        // After it is in front: what there is to say about its server
        // is said of the document being looked at.
        attachToServer(tab)
        trackForGit(tab.document)
        control?.documentOpened(tab.id, path: tab.path)
        followEdits()
        watchLoading()
        return tab
    }

    /// Shows `tab` in the pane with the keyboard. A Markdown preview,
    /// which is shown in one pane at a time, is shown in the pane that
    /// holds it, which takes the keyboard.
    public func select(_ tab: any PaneTab) {
        guard strip.contains(where: { $0 === tab }) else { return }
        let leavingGit = gitViews.surface?.page != nil
        hideGit()
        var pane = keyPane
        if tab is MarkdownPreviewTab || tab is FlowConsoleTab, let holder = paneTabs.panes(holding: tab.id).first { pane = holder }
        closeAssist()
        paneTabs.add(tab.id, to: pane)
        show(tab, in: pane)
        if leavingGit || pane != keyPane { giveKeyboard(to: pane) }
        notice = nil
        refresh()
        onStateChange?()
    }

    /// A new, empty document in a tab of its own, shown in the pane
    /// with the keyboard.
    @objc public func newTab(_: Any?) {
        do {
            open(try EditorDocument.untitled(in: editorDocument.session))
        } catch {
            show(error, doing: "make a tab in")
        }
    }

    /// Closes the tab the pane with the keyboard shows.
    @objc public func closeTab(_: Any?) {
        if gitViews.surface?.page != nil { leaveGit(); return }
        close(item: currentItem)
    }

    @objc public func selectNextTab(_: Any?) {
        step(by: 1)
    }

    @objc public func selectPreviousTab(_: Any?) {
        step(by: -1)
    }

    /// Steps round the tabs of the pane with the keyboard.
    private func step(by count: Int) {
        let here = isSplit ? items(in: keyPane) : strip
        let shown = currentItem
        guard here.count > 1, let current = here.firstIndex(where: { $0 === shown }) else { return }
        select(here[(current + count + here.count) % here.count])
    }

    /// Shows `tab` in `pane`: a document through the view that pane
    /// had on it before, or a new one; a Markdown preview through its
    /// own.
    func show(_ item: any PaneTab, in pane: PaneLayout.Pane) {
        guard grid.view(for: pane) != nil, shownID(in: pane) != item.id else { return }
        let hadKeyboard = pane == keyPane
        if let preview = item as? MarkdownPreviewTab {
            grid.replace(pane, with: preview.view)
            draw(preview)
            if hadKeyboard { giveKeyboard(to: pane) }
            updateFading()
            return
        }
        if let console = item as? FlowConsoleTab {
            grid.replace(pane, with: console.view)
            if hadKeyboard { giveKeyboard(to: pane) }
            updateFading()
            return
        }
        guard let tab = item as? WindowTab else { return }
        let view: EditorView
        if let kept = paneViews[pane]?[tab.id] {
            view = kept
            // What was typed there while this pane looked elsewhere.
            view.documentChangedInAnotherView()
        } else {
            guard let made = makeView(of: tab) else { return }
            view = made
            paneViews[pane, default: [:]][tab.id] = view
        }
        grid.replace(pane, with: view)
        if hadKeyboard {
            editor = view
            window?.makeFirstResponder(view)
        }
        updateFading()
        if let saved = tab.restoredPlace, view.document === tab.document {
            // Shown for the first time since it came back from a
            // session: where it was then. A scroll position only means
            // something in a pane that has its size.
            tab.restoredPlace = nil
            window?.layoutIfNeeded()
            place(view, caret: saved.caret, scroll: saved.scroll)
        }
    }

    /// A view for a pane to show `tab` through: the document's first
    /// view if no pane is using it, or else a new one.
    private func makeView(of tab: WindowTab) -> EditorView? {
        let document: EditorDocument
        if tab.holder == nil {
            document = tab.document
        } else {
            do {
                document = try tab.document.openView()
            } catch {
                show(error, doing: "show")
                return nil
            }
        }
        let view = EditorView(document: document, theme: theme)
        view.wrapsLines = wrapsLines
        // A task's output in the colors it was printed in.
        view.lineStyles = { [weak tab] number in tab?.outputStyles[number] }
        adopt(view)
        if document === tab.document { tab.holder = view }
        return view
    }

    /// Lets go of a view a pane had on a document: the engine's view
    /// goes with it, unless it is the document's first.
    private func discard(_ view: EditorView) {
        view.onChange = nil
        view.onFocus = nil
        if tab(of: view)?.document !== view.document {
            try? view.document.closeView()
        }
    }

    /// Closes `tab`, of either kind (see `close(_:)`).
    @discardableResult
    public func close(item tab: any PaneTab) -> Bool {
        if let preview = tab as? MarkdownPreviewTab {
            close(preview)
            return true
        }
        if let console = tab as? FlowConsoleTab {
            close(console)
            return true
        }
        guard let tab = tab as? WindowTab else { return false }
        return close(tab)
    }

    /// Closes `tab` as `pane`'s bar shows it: where another pane holds
    /// the same document, only this pane's view of it goes, and a pane
    /// left with nothing closes. The document stays open, so there is
    /// nothing to ask. The last view closes the document (see
    /// `close(item:)`).
    @discardableResult
    func close(item tab: any PaneTab, in pane: PaneLayout.Pane) -> Bool {
        settlePaneTabs()
        guard isSplit, tab is WindowTab, paneTabs.holds(pane, tab.id), paneTabs.panes(holding: tab.id).count > 1 else {
            return close(item: tab)
        }
        let mine = paneTabs.tabs(in: pane, order: strip.map(\.id))
        let shownThere = shownID(in: pane) == tab.id
        paneTabs.remove(tab.id, from: pane)
        if shownThere, mine.count == 1 {
            close(pane: pane)
            onStateChange?()
            return true
        }
        if shownThere, let next = PaneTabs.neighbor(of: tab.id, in: mine).flatMap(item) { show(next, in: pane) }
        if let view = paneViews[pane]?.removeValue(forKey: tab.id) { discard(view) }
        settleEditor()
        updateFading()
        refresh()
        onStateChange?()
        return true
    }

    /// Closes `preview`: the tab beside it shows wherever it was
    /// showing. Nothing to ask.
    public func close(_ preview: MarkdownPreviewTab) {
        guard strip.contains(where: { $0 === preview }) else { return }
        let heir = tabs.contains(where: { $0 === preview.source }) ? preview.source : tabs[0]
        letGo(of: preview, heir: heir)
        strip.removeAll { $0 === preview }
        preview.view.removeFromSuperview()
        settleEditor()
        refresh()
        onStateChange?()
    }

    /// Closes `tab`: asks first if its document has unsaved changes,
    /// then shows the tab beside it wherever it was showing. Its
    /// Markdown preview closes with it. Closing the only document's tab
    /// closes the window. False if it stays open.
    @discardableResult
    public func close(_ tab: WindowTab) -> Bool {
        guard tabs.contains(where: { $0 === tab }) else { return false }
        var asked = false
        if tabs.count == 1, !folders.isEmpty, !isTransient, !isQuickEdit, tab.path != nil {
            // A window on a folder is on the folder, not on its one
            // file: closing that leaves the window, on an empty
            // document, as the Trash does.
            guard mayClose(tab), let blank = try? EditorDocument.untitled(in: editorDocument.session) else { return false }
            asked = true
            open(blank)
        }
        guard tabs.count > 1 else {
            guard let window, windowShouldClose(window) else { return false }
            window.close()
            return true
        }
        guard asked || mayClose(tab) else { return false }
        if let preview = markdownPreview(of: tab) { close(preview) }
        guard let index = tabs.firstIndex(where: { $0 === tab }) else { return false }
        let heir = index + 1 < tabs.count ? tabs[index + 1] : tabs[index - 1]
        letGo(of: tab, heir: heir)
        for pane in Array(paneViews.keys) {
            if let view = paneViews[pane]?.removeValue(forKey: tab.id) {
                view.onChange = nil
                view.onFocus = nil
            }
        }
        stop(running.removeValue(forKey: tab.id))
        settlePlaces(in: tab)
        // A document with no file cannot be come back to once closed.
        jumps.forget { $0.path == nil && $0.document == tab.id }
        // Closing the document closes every view of it.
        try? tab.document.close()
        control?.documentClosed(tab.id, path: tab.path)
        strip.removeAll { $0 === tab }
        settleEditor()
        refresh()
        onStateChange?()
        return true
    }

    /// Keeps `editor` on a view this window has of one of its
    /// documents: the pane with the keyboard's, if it shows a document;
    /// the one it was on, if that is still the window's; or else the
    /// first a pane shows or keeps.
    func settleEditor() {
        if let shown = grid.view(for: keyPane) as? EditorView {
            editor = shown
            return
        }
        let open = Set(tabs.map(\.id))
        func kept(_ view: EditorView) -> Bool {
            open.contains(view.document.id) && paneViews.values.contains { $0[view.document.id] === view }
        }
        if kept(editor) { return }
        if let shown = editors.first {
            editor = shown
        } else if let any = paneViews.values.lazy.flatMap(\.values).first(where: kept) {
            editor = any
        } else if let tab = tabs.first, let made = makeView(of: tab) {
            paneViews[keyPane, default: [:]][tab.id] = made
            editor = made
        }
    }

    /// Gives the keyboard to `pane`: its editor, or the text of the
    /// Markdown preview it shows.
    func giveKeyboard(to pane: PaneLayout.Pane) {
        guard let view = grid.view(for: pane) else { return }
        keyPane = pane
        if let shown = view as? EditorView {
            let previous = editor
            editor = shown
            if previous !== shown { previous.needsDisplay = true }
            window?.makeFirstResponder(shown)
        } else if let preview = markdownPreviews.first(where: { $0.view === view }) {
            followSource(of: preview)
            window?.makeFirstResponder(preview.view.textView)
        } else if let console = flowConsoles.first(where: { $0.view === view }) {
            window?.makeFirstResponder(console.view.sidebar)
        }
    }

    /// Puts the tab at `index` in gap `gap` of the row (see `TabOrder`).
    public func moveTab(from index: Int, to gap: Int) {
        guard strip.indices.contains(index), TabOrder.moves(from: index, to: gap) else { return }
        strip = TabOrder.moving(strip, from: index, to: gap)
        refresh()
        onStateChange?()
    }

    /// Moves `tab` to `other`, into gap `gap` of its tabs, and shows it
    /// there, as `move(_:to:at:)` moves a document's; a Markdown
    /// preview goes with its file, and is shown, with the keyboard.
    public func move(item tab: any PaneTab, to other: EditorWindowController, at gap: Int) {
        if let preview = tab as? MarkdownPreviewTab {
            let source = preview.source
            move(source, to: other, at: gap)
            if let there = other.markdownPreview(of: source) { other.select(there) }
        } else if let console = tab as? FlowConsoleTab {
            // A console is of a folder: the other window opens its own,
            // if it is on that folder.
            guard let folder = other.folders.first(where: { $0.root == console.workspace.root }) else {
                NSSound.beep()
                return
            }
            close(console)
            other.openFlowConsole(in: folder, at: console.section)
        } else if let tab = tab as? WindowTab {
            move(tab, to: other, at: gap)
        }
    }

    /// Moves `tab` to `other`, into gap `gap` of its tabs, and shows it
    /// there: the same document, with its unsaved text, its cursors, and
    /// a task still running in it. Its Markdown preview goes with it,
    /// beside it there. A window left with no tab closes, as it does
    /// when its last tab is closed, asking nothing.
    public func move(_ tab: WindowTab, to other: EditorWindowController, at gap: Int) {
        guard other !== self, other.window != nil, tabs.contains(where: { $0 === tab }),
              !isTransient, !other.isTransient, !isQuickEdit, !other.isQuickEdit
        else { return }
        // Made again beside it there.
        let previewed = markdownPreview(of: tab).map { preview in
            close(preview)
            return true
        } ?? false
        let lastTab = tabs.count == 1
        if lastTab {
            // Something to show while it goes, closed with the window.
            guard let blank = try? EditorDocument.untitled(in: editorDocument.session) else { return }
            open(blank)
        }
        let scroll = tab.holder?.scrollOffset
        let task = running.removeValue(forKey: tab.id)
        let index = tabs.firstIndex { $0 === tab } ?? 0
        let heir = index + 1 < tabs.count ? tabs[index + 1] : tabs[index - 1]
        letGo(of: tab, heir: heir)
        for pane in Array(paneViews.keys) {
            if let view = paneViews[pane]?.removeValue(forKey: tab.id) { discard(view) }
        }
        tab.holder = nil
        settlePlaces(in: tab)
        // A document with no file cannot be gone back to from here.
        jumps.forget { $0.path == nil && $0.document == tab.id }
        strip.removeAll { $0 === tab }
        settleEditor()
        refresh()
        onStateChange?()

        other.take(tab, at: gap, scrolledTo: scroll, task: task)
        if previewed { other.openMarkdownPreview(of: tab) }
        if lastTab { window?.close() }
    }

    /// Takes in `tab`, moved from another window, at gap `gap`, and
    /// shows it.
    private func take(_ tab: WindowTab, at gap: Int, scrolledTo scroll: CGPoint?, task: Running?) {
        strip.insert(tab, at: min(max(gap, 0), strip.count))
        // Moving it was choosing it: it stays.
        tab.isPreview = false
        if let task {
            task.owner = self
            running[tab.id] = task
        }
        select(tab)
        if let scroll, editor.document.id == tab.id { editor.scrollOffset = scroll }
        attachToServer(tab)
        trackForGit(tab.document)
        refresh()
    }

    /// Whether `tab` may close: yes if it has nothing unsaved, and
    /// otherwise what the person says.
    private func mayClose(_ tab: WindowTab) -> Bool {
        // What drift wrote is not something to save.
        guard !tab.isScratch, let info = try? tab.document.info(), info.dirty else { return true }
        switch askToSave(info) {
        case .save: return save(tab)
        case .discard: return true
        case .cancel: return false
        }
    }

    private func paneTookFocus(_ view: EditorView) {
        if gitViews.surface?.page != nil { hideGit(keepingBlame: true) }
        let pane = grid.pane(of: view)
        guard view !== editor || (pane != nil && pane != keyPane) else { return }
        if let pane { keyPane = pane }
        let previous = editor
        editor = view
        previous.needsDisplay = true
        refresh()
    }

    /// Splits the pane with the keyboard and gives the new pane the
    /// keyboard. The new pane shows the same document from where you
    /// were, with cursors of its own; split from a Markdown preview, the
    /// preview's file.
    @discardableResult
    public func split(toward direction: PaneLayout.Direction) -> EditorView? {
        let pane = keyPane
        if let preview = focusedPreview { followSource(of: preview) }
        let document: EditorDocument
        do {
            document = try editor.document.openView()
        } catch {
            show(error, doing: "split")
            return nil
        }
        let new = EditorView(document: document, theme: theme)
        new.wrapsLines = wrapsLines
        if focusedPreview == nil { new.scrollOffset = editor.scrollOffset }
        guard let added = grid.split(pane, toward: direction, adding: new) else {
            // The window is as split as it gets.
            try? document.closeView()
            NSSound.beep()
            return nil
        }
        paneViews[added] = [document.id: new]
        paneTabs.add(document.id, to: added)
        adopt(new)
        updateFading()
        window?.makeFirstResponder(new)
        onStateChange?()
        return new
    }

    @objc public func splitRight(_: Any?) {
        split(toward: .right)
    }

    @objc public func splitDown(_: Any?) {
        split(toward: .down)
    }

    /// Closes the pane with the keyboard; its documents stay open as
    /// tabs. With only one pane, closes the tab it shows, and the last
    /// tab goes with the window.
    @objc public func closePane(_: Any?) {
        guard isSplit else {
            close(item: currentItem)
            return
        }
        close(pane: keyPane)
    }

    /// Closes `pane`, one of several; its documents stay open as tabs.
    /// If it had the keyboard, the pane that takes its room has it.
    private func close(pane: PaneLayout.Pane) {
        let hadKeyboard = pane == keyPane
        guard let heir = grid.close(pane) else { return }
        for view in (paneViews.removeValue(forKey: pane) ?? [:]).values {
            discard(view)
        }
        paneTabs.close(pane, into: heir)
        paneBars[pane] = nil
        if hadKeyboard {
            giveKeyboard(to: heir)
        }
        settleEditor()
        updateFading()
        refresh()
    }

    // MARK: Split screen

    /// The documents' tabs `pane` holds, in the window's order.
    func tabs(in pane: PaneLayout.Pane) -> [WindowTab] {
        items(in: pane).compactMap { $0 as? WindowTab }
    }

    /// The tabs of either kind `pane` holds, in the window's order.
    func items(in pane: PaneLayout.Pane) -> [any PaneTab] {
        let held = Set(paneTabs.tabs(in: pane, order: strip.map(\.id)))
        return strip.filter { held.contains($0.id) }
    }

    /// The pane that is the window's own: the first. The others are its
    /// split screen.
    var firstPane: PaneLayout.Pane {
        grid.arrangement.panes[0]
    }

    /// Makes every tab held by a pane, and each pane hold what it shows;
    /// a tab no pane holds goes to the first.
    func settlePaneTabs() {
        let panes = grid.arrangement.panes
        for pane in panes {
            if let shown = shownID(in: pane) { paneTabs.add(shown, to: pane) }
        }
        paneTabs.settle(order: strip.map(\.id), panes: panes, into: panes[0])
    }

    /// `tab` goes from every pane: one that shows it shows the tab
    /// beside it among its own instead, and one left with none closes,
    /// while there is another; the last shows `heir`.
    func letGo(of tab: any PaneTab, heir: WindowTab) {
        for pane in grid.arrangement.panes {
            guard grid.arrangement.contains(pane) else { continue }
            let mine = paneTabs.tabs(in: pane, order: strip.map(\.id))
            paneTabs.remove(tab.id, from: pane)
            guard shownID(in: pane) == tab.id else { continue }
            if let next = PaneTabs.neighbor(of: tab.id, in: mine).flatMap(item) {
                show(next, in: pane)
            } else if isSplit {
                close(pane: pane)
            } else {
                paneTabs.add(heir.id, to: pane)
                show(heir, in: pane)
            }
        }
        paneTabs.remove(tab.id)
    }

    /// Moves `tab` out of `source` into `target`, or into a new pane on
    /// the right of `source` if `target` is nil, with the view it was
    /// shown through there: where its caret and scroll were come with
    /// it. `source` shows the tab beside it among its own, and closes if
    /// it held nothing else. The tab is shown in its new pane, with the
    /// keyboard. Nil, with a beep, if it cannot go: `source` does not
    /// hold it, or would be left with nothing and no pane to give way to.
    /// A Markdown preview moves the same way, through its own view.
    @discardableResult
    public func move(_ tab: any PaneTab, from source: PaneLayout.Pane, to target: PaneLayout.Pane?) -> NSView? {
        settlePaneTabs()
        guard strip.contains(where: { $0 === tab }), paneTabs.holds(source, tab.id), target != source,
              target.map(grid.arrangement.contains) ?? true,
              target != nil || (paneTabs.count(in: source) > 1 && grid.arrangement.panes.count < PaneLayout.maximumPanes)
        else {
            NSSound.beep()
            return nil
        }
        let mine = paneTabs.tabs(in: source, order: strip.map(\.id))
        let shownThere = shownID(in: source) == tab.id
        let moving = paneViews[source]?.removeValue(forKey: tab.id)
        paneTabs.remove(tab.id, from: source)
        // Held where it goes before anything settles the panes' tabs.
        if let target { paneTabs.add(tab.id, to: target) }
        if shownThere {
            if let next = PaneTabs.neighbor(of: tab.id, in: mine).flatMap(item) {
                show(next, in: source)
            } else {
                close(pane: source)
            }
        }
        let view: NSView
        if let preview = tab as? MarkdownPreviewTab {
            if let target {
                show(preview, in: target)
            } else {
                guard let added = grid.split(source, toward: .right, adding: preview.view) else { return nil }
                paneTabs.add(preview.id, to: added)
                draw(preview)
            }
            view = preview.view
        } else if let console = tab as? FlowConsoleTab {
            if let target {
                show(console, in: target)
            } else {
                guard let added = grid.split(source, toward: .right, adding: console.view) else { return nil }
                paneTabs.add(console.id, to: added)
            }
            view = console.view
        } else if let tab = tab as? WindowTab {
            if let target {
                if let moving {
                    if let kept = paneViews[target]?[tab.id], kept !== moving, kept !== grid.view(for: target) { discard(kept) }
                    paneViews[target, default: [:]][tab.id] = moving
                    if let showing = grid.view(for: target) as? EditorView, showing.document.id == tab.id, showing !== moving {
                        grid.replace(target, with: moving)
                        if showing === editor { editor = moving }
                        discard(showing)
                    }
                }
                show(tab, in: target)
                guard let shown = grid.view(for: target) as? EditorView else { return nil }
                view = shown
            } else {
                guard let made = moving ?? makeView(of: tab),
                      let added = grid.split(source, toward: .right, adding: made)
                else { return nil }
                paneViews[added] = [tab.id: made]
                paneTabs.add(tab.id, to: added)
                view = made
            }
            // Choosing it was choosing it: it stays.
            tab.isPreview = false
        } else {
            return nil
        }
        if let pane = grid.pane(of: view) { giveKeyboard(to: pane) }
        settleEditor()
        updateFading()
        refresh()
        onStateChange?()
        return view
    }

    /// Add to Split Screen: `tab`, and what it shows, out of `source`
    /// (the first pane, if not said) into the split screen: the pane on
    /// its right, or a new one made there.
    @discardableResult
    public func addToSplitScreen(_ tab: any PaneTab, from source: PaneLayout.Pane? = nil) -> NSView? {
        let source = source ?? firstPane
        let others = grid.arrangement.panes.filter { $0 != source }
        let target = grid.arrangement.neighbor(of: source, toward: .right) ?? others.first
        return move(tab, from: source, to: target)
    }

    /// Exit Split Screen: `tab`, and what it shows, out of `source` (the
    /// pane that shows it, if not said) back into the first pane. A pane
    /// left with no tab closes.
    @discardableResult
    public func exitSplitScreen(_ tab: any PaneTab, from source: PaneLayout.Pane? = nil) -> NSView? {
        settlePaneTabs()
        let first = firstPane
        guard let source = source ?? paneTabs.panes(holding: tab.id).first(where: { $0 != first }) else { return nil }
        return move(tab, from: source, to: first)
    }

    /// Moves the keyboard to the pane across the focused pane's edge in
    /// `direction`. False if there is none.
    @discardableResult
    public func focus(toward direction: PaneLayout.Direction) -> Bool {
        guard let neighbor = grid.arrangement.neighbor(of: keyPane, toward: direction) else { return false }
        grid.unzoom()
        giveKeyboard(to: neighbor)
        refresh()
        return true
    }

    @objc public func focusPaneLeft(_: Any?) {
        focus(toward: .left)
    }

    @objc public func focusPaneRight(_: Any?) {
        focus(toward: .right)
    }

    @objc public func focusPaneUp(_: Any?) {
        focus(toward: .up)
    }

    @objc public func focusPaneDown(_: Any?) {
        focus(toward: .down)
    }

    private func resize(toward direction: PaneLayout.Direction) {
        grid.resize(keyPane, toward: direction, by: Self.resizeStep)
    }

    @objc public func resizePaneLeft(_: Any?) {
        resize(toward: .left)
    }

    @objc public func resizePaneRight(_: Any?) {
        resize(toward: .right)
    }

    @objc public func resizePaneUp(_: Any?) {
        resize(toward: .up)
    }

    @objc public func resizePaneDown(_: Any?) {
        resize(toward: .down)
    }

    /// Whether this window's panes wrap lines too long for them. One
    /// switch for the window.
    public var wrapsLines = false {
        didSet {
            guard wrapsLines != oldValue else { return }
            for views in paneViews.values {
                for view in views.values { view.wrapsLines = wrapsLines }
            }
            onStateChange?()
        }
    }

    @objc public func toggleSoftWrap(_: Any?) {
        wrapsLines.toggle()
    }

    @objc public func equalizePanes(_: Any?) {
        grid.equalize()
    }

    /// Gives the pane with the keyboard the whole window, or gives it
    /// back.
    @objc public func zoomPane(_: Any?) {
        grid.toggleZoom(keyPane)
    }

    /// Commands that need another pane are off while there is only one.
    public func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if let enabled = validateDesktopAction(item) { return enabled }
        if let gitView = validateGitView(item) { return gitView }
        if let tree = validateTreeFiles(item) { return tree }
        switch item.action {
        case #selector(focusPaneLeft(_:)), #selector(focusPaneRight(_:)), #selector(focusPaneUp(_:)),
             #selector(focusPaneDown(_:)), #selector(resizePaneLeft(_:)), #selector(resizePaneRight(_:)),
             #selector(resizePaneUp(_:)), #selector(resizePaneDown(_:)), #selector(equalizePanes(_:)),
             #selector(zoomPane(_:)):
            return isSplit
        case #selector(revertDocumentToSaved(_:)):
            return currentTab.path != nil && !currentTab.isScratch
        case #selector(selectNextTab(_:)), #selector(selectPreviousTab(_:)):
            return strip.count > 1
        case #selector(moveTabToNewWindow(_:)):
            // The only tab has a window of its own already.
            return tabs.count > 1 && !isTransient && !isQuickEdit
        case #selector(stopTask(_:)):
            return running[currentTab.id] != nil
        case #selector(closeFolder(_:)):
            return workspace != nil
        case #selector(openFolderInWindow(_:)), #selector(addFolderToWindow(_:)):
            // A Quick Edit window is on one file; Open in Full Window
            // makes it one that can be on a folder.
            return !isQuickEdit
        case #selector(removeFolderFromWindow(_:)):
            return !folders.isEmpty
        case #selector(undoReplaceInFiles(_:)):
            return search.canUndoReplace
        case #selector(toggleSidebar(_:)):
            // There is a side to show only on a folder, or while a
            // feature's panel is what it holds.
            item.state = hasSide && wantsSidebar ? .on : .off
            return hasSide
        case #selector(showFeaturePanel(_:)):
            // A panel there is: its feature may have gone since the
            // menu was made.
            guard let id = item.representedObject as? String else { return false }
            return control?.features.panel(id) != nil
        case #selector(showFindInFiles(_:)), #selector(showFiles(_:)), #selector(findReferences(_:)),
             #selector(showGoToSymbolInFolder(_:)), #selector(showChanges(_:)):
            // And only a folder to search, or to know the names of, or
            // to have changes in.
            return workspace != nil
        case #selector(stopRemote(_:)):
            // Only while something goes to a remote or comes from one.
            return gitRemoteRequest != nil
        case #selector(stageSelection(_:)), #selector(unstageSelection(_:)), #selector(stageAll(_:)),
             #selector(unstageAll(_:)), #selector(discardSelection(_:)), #selector(stageChange(_:)),
             #selector(discardChange(_:)):
            // Only a repository has anything to stage or commit.
            return gitStatus != nil || (folders.count > 1 && gitPlace(fromPanel: keyboardIsInChanges) != nil)
        case #selector(commitChanges(_:)), #selector(amendCommit(_:)):
            // In the repository chosen in the changes panel.
            return gitPlace(fromPanel: true) != nil
        case #selector(switchBranch(_:)), #selector(newBranch(_:)), #selector(deleteBranch(_:)), #selector(renameBranch(_:)),
             #selector(stashChanges(_:)), #selector(stashEverything(_:)), #selector(popStash(_:)),
             #selector(applyStash(_:)), #selector(dropStash(_:)), #selector(fetch(_:)), #selector(pull(_:)),
             #selector(push(_:)), #selector(pushOverwriting(_:)), #selector(showLog(_:)),
             #selector(showFileHistory(_:)), #selector(blameLine(_:)), #selector(showReflog(_:)),
             #selector(showWorktrees(_:)), #selector(newWorktree(_:)), #selector(removeWorktree(_:)),
             #selector(lockWorktree(_:)), #selector(unlockWorktree(_:)), #selector(pruneWorktrees(_:)),
             #selector(showTags(_:)), #selector(newTag(_:)), #selector(deleteTag(_:)), #selector(checkOutTag(_:)),
             #selector(pushTag(_:)), #selector(showSubmodules(_:)), #selector(updateSubmodules(_:)),
             #selector(stashSelectedFiles(_:)):
            // Or branches, or anything put away, or a past, or
            // worktrees.
            return gitStatus != nil
        case #selector(takeOurSide(_:)), #selector(takeTheirSide(_:)):
            // There are sides to take only while files are in conflict.
            return gitStatus?.entries.contains(where: \.conflicted) == true
        case #selector(goToNextChange(_:)), #selector(goToPreviousChange(_:)):
            return hasChangedLines
        case #selector(checkArchitectureRules(_:)), #selector(markAsArchitectureCheck(_:)), #selector(makeSanctionedWay(_:)),
             #selector(showGateStatus(_:)), #selector(showCapabilities(_:)), #selector(pointCapability(_:)),
             #selector(whyIsThisCapability(_:)):
            return workspace != nil
        case #selector(findFlows(_:)), #selector(showFlows(_:)), #selector(showFlowCatalog(_:)), #selector(showFlowConsole(_:)),
             #selector(markAsFlowSource(_:)), #selector(markAsFlowSink(_:)), #selector(removeFlowMark(_:)),
             #selector(markDefinitionAsFlowSource(_:)), #selector(markDefinitionAsFlowSink(_:)):
            // Flows are looked for in a folder, by its rules.
            return workspace != nil
        case #selector(stopLookingForFlows(_:)):
            return flowTimer != nil
        case #selector(nextFlowStep(_:)), #selector(previousFlowStep(_:)):
            // There is a path to walk only once one has been found.
            return !flowPanel.list.flows.paths.isEmpty
        case #selector(exportFlowsAsReport(_:)), #selector(exportFlowsAsSARIF(_:)):
            // What was found can be written out, even if it is nothing.
            return flowFound != nil
        case #selector(showFlowGraph(_:)):
            return flowFound?.paths.isEmpty == false
        case #selector(showFlowsTouchedByChange(_:)), #selector(showFlowsChangedSinceBranch(_:)):
            // A change is what git says one is.
            return workspace != nil && usesGit
        case #selector(showAllFlows(_:)):
            return flowSince != nil || flowAsk != nil
        case #selector(showWhatReachesHere(_:)), #selector(showWhereThisGoes(_:)):
            // A function of a file of the folder is asked about.
            return workspace != nil && flowAskFile != nil
        case #selector(reviewFlowAsFine(_:)), #selector(reviewFlowAsNeedingFix(_:)):
            // Something is said of the path the list is on.
            return currentFlowPath?.fingerprint != nil
        case #selector(clearFlowReview(_:)):
            return currentFlowPath?.review != nil
        case #selector(goToNextProblem(_:)), #selector(goToPreviousProblem(_:)):
            return hasProblemsHere
        case #selector(showCallers(_:)), #selector(showCallees(_:)), #selector(goToImplementation(_:)),
             #selector(goToTypeDefinition(_:)):
            // Only a language server knows these.
            return servers.isServing(editorDocument)
        case #selector(renameSymbol(_:)):
            return canAskServer(.rename)
        case #selector(quickFix(_:)):
            return canAskServer(.codeActions)
        case #selector(formatDocument(_:)):
            return canAskServer(.format)
        case #selector(restartLanguageServers(_:)):
            return servers.canRestart
        case #selector(askForCompletions(_:)):
            return canAskServer(.completion)
        case #selector(goBack(_:)):
            return jumps.canGoBack
        case #selector(goForward(_:)):
            return jumps.canGoForward
        case #selector(clearPins(_:)):
            return !pinBar.pins.isEmpty
        case #selector(openInFullWindow(_:)):
            return isQuickEdit
        case #selector(toggleMarkdownPreview(_:)):
            // Checked while the file has a preview, or a preview has the
            // keyboard; off for a file that is not Markdown.
            let open = focusedPreview != nil || markdownPreview(of: currentTab) != nil
            item.state = open ? .on : .off
            return open || MarkdownPreview.previews(language: (try? editorDocument.info())?.language)
        case #selector(toggleSoftWrap(_:)):
            // Checked while the window wraps.
            item.state = wrapsLines ? .on : .off
            return true
        case #selector(findInSelection(_:)):
            item.state = find.inSelection ? .on : .off
            return true
        default:
            return true
        }
    }

    // MARK: What the window shows about the document

    /// Updates the title, the edited dot, and the status line.
    public func refresh() {
        if !pinnedTabs.isEmpty { pinnedTabs.formIntersection(strip.map(\.id)) }
        guard let window, let info = try? editorDocument.info() else { return }
        lastInfo = info
        control?.caretMoved(in: editorDocument.id, path: info.path, line: info.caret.line, column: info.caret.column)
        // Whichever file a pane shows now has its own steps marked.
        updateFlowMarks()
        updateFeatureMarks(knowing: info)
        // A file that was only being looked at, once typed in, is open
        // to stay.
        if info.dirty { currentTab.isPreview = false }
        onStateChange?()
        window.title = currentItem.title
        window.representedURL = info.path.map { URL(fileURLWithPath: $0) }
        window.isDocumentEdited = currentTab.isDirty
        refreshHeader()
        let wrong = Self.problemsText(servers.problemCount(in: editorDocument))
        // How far what goes to a remote has got is said after it.
        var running = underWay
        if let progress = gitRemoteProgress, !running.isEmpty { running[running.count - 1] += " " + progress }
        let said = (running + [notice, wrong].compactMap(\.self)).joined(separator: StatusLine.between)
        statusSaid = said.isEmpty ? nil : said
        // The branch is that of the file in front's repository.
        noteFolderInFront()
        statusRest = [Self.statusLine(info), gitStatus?.summary].compactMap(\.self) + featureStatuses
        fitStatus()
        reloadTabBar()
        updateBreadcrumbs(info)
        revealCurrent()
        findFollowsDocument()
        updateFindLabel()
        updateMarkdownPreviews()
        onTabsChange?()
    }

    /// "Ln 12, Col 4   2 cursors   Spaces: 4   UTF-8   LF"
    static func statusLine(_ info: DocumentInfo) -> String {
        var parts = ["Ln \(info.caret.line + 1), Col \(info.caret.column + 1)"]
        if info.cursors > 1 { parts.append("\(info.cursors) cursors") }
        if info.selection.end > info.selection.start, info.cursors == 1 {
            parts.append("\(info.selection.end - info.selection.start) selected")
        }
        parts.append(info.indentTabs ? "Tabs" : "Spaces: \(info.indentWidth)")
        let encodings = ["utf8": "UTF-8", "utf8_bom": "UTF-8 BOM", "utf16_le": "UTF-16 LE", "utf16_be": "UTF-16 BE", "latin1": "Latin-1"]
        parts.append(encodings[info.encoding] ?? info.encoding)
        parts.append(["lf": "LF", "crlf": "CRLF", "mixed": "Mixed"][info.lineEnding] ?? info.lineEnding)
        if let language = info.languageTitle { parts.append(language) }
        if info.binary { parts.append("binary") }
        if info.disk == "missing" { parts.append("deleted on disk") }
        return parts.joined(separator: "   ")
    }

    // MARK: The palette

    /// The places jumps were made from: where Back goes (see
    /// EditorWindowController+Navigate.swift).
    /// What Peek Definition is showing, while it is: the view, what it
    /// shows, the pane it is in, and the line it is under, kept on its
    /// text by a mark (see EditorWindowController+Peek.swift).
    var peek: PeekView?
    var peekTarget: PeekTarget?
    weak var peekHost: EditorView?
    var peekMark: UInt64?
    var peekLine = TextPosition(line: 0, column: 0)
    /// Asks whether the folder's names have been gathered, while a
    /// definition is waited for (see `afterFolderIsRead`).
    var readingWait: (timer: Timer, from: JumpPlace, again: @MainActor () -> Void)?

    var jumps = JumpList()
    /// The marks this window has set for the places in `jumps`, by
    /// document (see `followEdits`).
    var jumpMarks: [DocumentID: Set<UInt64>] = [:]

    /// What a language server has been asked for this window and not
    /// yet answered: where a name is, or who calls it (see
    /// EditorWindowController+ServerNavigate.swift).
    var pendingNavigation: LanguageServers.RequestID?
    /// What to do if the server asked has nothing to say.
    var navigationFallback: (() -> Void)?
    /// Counts the askings, so that an answer knows whether it is still
    /// the one wanted.
    var navigationToken = 0
    var navigationTimer: Timer?
    /// What is being shown, or asked for, by the caret: a hover, a
    /// signature, completions (see EditorWindowController+Assist.swift).
    var assist = AssistState()
    /// The panel by the caret that says something.
    let tip = TipController()
    /// The panel under the caret that lists what could be typed.
    let completionPanel = CompletionController()
    /// The panel beside that list that says what the selected one is.
    let completionDoc = TipController()

    /// A change a language server has been asked for and has not yet
    /// answered: a rename, a fix, a reformat (see
    /// EditorWindowController+ServerEdit.swift).
    var pendingEdit: LanguageServers.RequestID?
    /// The name Rename Symbol was last asked about.
    var renameStart: String?
    /// The fixes last put up as a list to choose from.
    var lastActions: [LanguageServers.CodeAction]?
    /// Asks before a change by a language server that writes files
    /// that are not open. An alert, unless a test answers for it.
    public var confirmEdit: (EditQuestion) -> Bool = { question in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = question.message
        alert.informativeText = question.detail
        alert.addButton(withTitle: "Change")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// The places last put up as a list to choose from.
    var lastPlaces: [LanguageServers.Location]?
    /// The calls last put up as a list to choose from.
    var lastCalls: [LanguageServers.Call]?

    /// Whether this window shows its files to language servers. The
    /// app turns it off where the settings say to, and until it knows
    /// where a person's servers are to be found.
    public var usesLanguageServers = true

    /// How this window is told what the language servers say, while it
    /// is (see EditorWindowController+Servers.swift).
    var serverObserver: LanguageServers.ObserverID?
    /// The languages whose server was found to be missing and said so:
    /// it is said once.
    var toldMissing: Set<String> = []
    /// Has the app get a server that is missing, if it can and may
    /// (`ServerSupply`): true if it is getting it.
    public var getServer: ((LanguageServers.Missing) -> Bool)?

    /// Something to say at the start of the status line until the
    /// caret next moves: that a name has no definition, say.
    private(set) var notice: String?

    /// What is under way that takes a while, a fetch say, as the
    /// status line says it, before what was said, until it ends:
    /// "Fetching...". Moving the caret does not take it away.
    var underWay: [String] = []

    /// Says `notice` in the status line until the caret next moves.
    public func say(_ notice: String) {
        recordWork(notice)
        self.notice = notice
        refresh()
    }

    /// Takes back what was last said, if it is still being said.
    func sayNothing() {
        guard notice != nil else { return }
        notice = nil
        refresh()
    }

    var palette: PaletteController?

    /// Whether a list is up over the window, waiting for a choice.
    var isShowingPalette: Bool { palette != nil }

    /// Puts away whatever list is up, choosing nothing.
    func dismissPalette() {
        palette?.close()
    }

    /// Opens the command palette: everything in the menus, by typing.
    @objc public func showCommandPalette(_: Any?) {
        showPalette(query: "")
    }

    /// Opens the palette ready for a line number.
    @objc public func showGoToLine(_: Any?) {
        showPalette(query: ":")
    }

    private func showPalette(query: String) {
        guard let window, palette == nil, let menu = NSApp.mainMenu else { return }
        let skipped = [#selector(showCommandPalette(_:)), #selector(showGoToLine(_:))]
        var stageFirst: (() -> Void)?
        if gitPlace(fromPanel: true) != nil, changesPanel.staged == 0 {
            stageFirst = { [weak self] in
                self?.showSide(.changes)
                self?.say("Nothing staged. Choose a file and press Space to stage it.")
            }
        }
        let model = PaletteModel(items: PaletteItem.items(
            from: menu, skipping: skipped, includeHints: true,
            file: currentTab.path.map { URL(fileURLWithPath: $0).lastPathComponent }, openChangesIfEmpty: stageFirst
        ))
        model.onGoToLine = { [weak self] line in self?.jump(toLine: line) }
        let controller = PaletteController(model: model, theme: theme)
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window, query: query)
    }

    /// The folder's files that `query` fits, best first, as rows of a
    /// list: each a file's name, with the folder it is in beside it.
    /// Of several folders, ranked together, each with its folder's name
    /// first.
    func fileResults(_ query: String) -> [PaletteModel.Result] {
        guard let workspace else { return [] }
        let across = listsAcrossFolders
        let asked = across ? try? Workspace.find(query, across: folders, limit: 50) : try? workspace.find(query, limit: 50)
        guard let found = asked else { return [] }
        return found.matches.map { match in
            let name = (match.path as NSString).lastPathComponent
            let folder = (match.path as NSString).deletingLastPathComponent
            // The engine counts a path's letters in UTF-16 units from
            // its start; a row marks characters of the name.
            let before = match.path.utf16.count - name.utf16.count
            var places: [Int: Int] = [:]
            var units = 0
            for (index, character) in name.enumerated() {
                places[units] = index
                units += character.utf16.count
            }
            let marked = match.positions.compactMap { places[$0 - before] }
            if across, let owner = windowFolder(id: match.workspace) {
                let detail = folder.isEmpty ? folderLabel(owner) : "\(folderLabel(owner))  \(folder)"
                let item = PaletteItem(title: name, detail: detail) { [weak self, weak owner] in
                    guard let owner else { return }
                    self?.jump(toWhole: owner.path(of: match.path))
                }
                return PaletteModel.Result(item: item, positions: marked)
            }
            let item = PaletteItem(title: name, detail: folder) { [weak self] in self?.jump(toFile: match.path) }
            return PaletteModel.Result(item: item, positions: marked)
        }
    }

    /// What Go to File shows: a list that asks the folder for its files
    /// as you type.
    func fileFinder() -> PaletteModel {
        guard workspace != nil else {
            return PaletteModel(items: [], emptyMessage: "Open a folder to find files in it")
        }
        let model = PaletteModel { [weak self] query in self?.fileResults(query) ?? [] }
        // While the folders' files are being gathered, the list fills.
        model.stillFilling = { [weak self] in self?.anyFolderGathering() ?? false }
        model.onGoToLine = { [weak self] line in self?.jump(toLine: line) }
        return model
    }

    /// Opens a list of the folder's files; choosing one opens it.
    @objc public func showGoToFile(_: Any?) {
        guard let window, palette == nil else { return }
        let controller = PaletteController(model: fileFinder(), theme: theme, placeholder: "Go to a file")
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window)
    }

    // MARK: Tasks and recents

    /// The shell tasks run through. Nil, the usual case, is the user's
    /// own, in their login shell's environment (`taskEnvironment`).
    public var taskShell: String?
    /// The login shell's environment, if it is known yet (see
    /// `ShellEnvironment`): a task runs in it, through a shell that is
    /// not a login shell. Until it is known a task runs through a login
    /// shell of its own. Not asked while `taskShell` is set.
    public var taskEnvironment: () -> [String: String]? = {
        ShellEnvironment.Kept.shared.prepare()
        return ShellEnvironment.Kept.shared.variables
    }

    /// A task that is running: the run, and whether it was told to stop.
    final class Running {
        let run: TaskRun
        var stopped = false
        /// What the task has printed so far, read as a terminal would.
        var reader = TerminalText()
        /// The line being typed to the task, not yet sent: at the end
        /// of the tab's text, after what the task has printed.
        var typed = ""
        /// The window the task's tab is in, which it writes to; another
        /// one if the tab is moved.
        weak var owner: EditorWindowController?

        init(_ run: TaskRun) {
            self.run = run
        }
    }

    /// The tasks that are running, by the document their output is in.
    var running: [DocumentID: Running] = [:]

    /// Whether a task started from this window is still running.
    public var isRunningTask: Bool { !running.isEmpty }

    /// What Run Task lists: every task of the folder's projects, the
    /// command to run with its name and where it runs.
    func taskItems() -> [PaletteItem] {
        if listsAcrossFolders { return taskItemsAcrossFolders() }
        return (profile?.runnableTasks ?? []).map { task in
            PaletteItem(title: task.command, detail: task.detail) { [weak self] in self?.run(task) }
        }
    }

    /// Runs `task` in its project's folder, with what it prints in a tab
    /// named for the command. A task run again starts over in the tab
    /// it has.
    /// In a window of several folders, `folder` is the one it is of,
    /// and its tab is named for the folder as well.
    public func run(_ task: ProjectProfile.RunnableTask, in folder: Workspace? = nil) {
        guard let workspace = folder ?? workspace else { return }
        let label = listsAcrossFolders ? "\(task.command) - \(folderLabel(workspace))" : task.command
        let tab: WindowTab
        if let had = tabs.first(where: { $0.isScratch && $0.label == label }) {
            tab = had
            stop(running.removeValue(forKey: tab.id))
            select(tab)
            if let length = try? tab.document.info().length {
                _ = try? tab.document.replace(TextRange(start: 0, end: length), with: "")
            }
            tab.outputStyles = [:]
        } else {
            guard let document = try? EditorDocument.untitled(in: workspace.session) else { return }
            tab = open(document)
            tab.label = label
            tab.isScratch = true
        }
        let heading = "$ \(task.command)\n"
        write(heading, to: tab)
        let run = TaskRun(
            command: task.command, folder: workspace.path(of: task.folder), shell: taskShell,
            environment: taskShell == nil ? taskEnvironment() : nil
        )
        let entry = Running(run)
        entry.owner = self
        entry.reader.skip(heading)
        running[tab.id] = entry
        do {
            // Whichever window the tab is in by then.
            try run.start(
                onOutput: { [weak entry, weak tab] text in
                    guard let entry, let tab, let owner = entry.owner, owner.running[tab.id] === entry else { return }
                    owner.writeOutput(entry.reader.take(text), to: tab)
                },
                onExit: { [weak entry, weak tab] status in
                    guard let entry, let tab, let owner = entry.owner, owner.running[tab.id] === entry else { return }
                    owner.writeOutput(entry.reader.finish(), to: tab)
                    owner.running[tab.id] = nil
                    let ending = entry.stopped ? "stopped" : (status == 0 ? "finished" : "exit \(status)")
                    owner.write("\n[\(ending)]\n", to: tab)
                }
            )
        } catch {
            running[tab.id] = nil
            write("drift could not run this: \(error)\n", to: tab)
        }
        refresh()
    }

    func stop(_ entry: Running?) {
        entry?.stopped = true
        entry?.run.stop()
    }

    /// Adds what a task printed to the end of `tab`'s document, in its
    /// styles.
    private func writeOutput(_ output: (text: String, runs: [TerminalText.Run]), to tab: WindowTab) {
        for run in output.runs {
            tab.outputStyles[UInt64(run.line), default: []].append(run)
        }
        guard !output.text.isEmpty else { return }
        // Above the line being typed, if one is.
        write(output.text, to: tab, before: running[tab.id]?.typed ?? "")
    }

    /// Adds `text` to the end of `tab`'s document, or just before
    /// `end` there, and keeps the panes that show it at its end.
    func write(_ text: String, to tab: WindowTab, before end: String = "") {
        guard let length = try? tab.document.info().length else { return }
        let at = length - min(length, UInt64(end.utf16.count))
        _ = try? tab.document.replace(TextRange(start: at, end: at), with: text)
        for pane in editors where pane.document.id == tab.id {
            _ = try? pane.document.move(.documentEnd)
            pane.documentDidChangeElsewhere()
        }
        tab.info = try? tab.document.info()
        reloadTabBar()
    }

    /// Ends the task whose output is showing.
    @objc public func stopTask(_: Any?) {
        stop(running[currentTab.id])
    }

    /// Ends every task running in this window. Each says it was
    /// stopped in its tab as it ends.
    func stopEveryTask() {
        for entry in running.values { stop(entry) }
    }

    /// Opens a list of the project's tasks; choosing one runs it.
    @objc public func showRunTask(_: Any?) {
        // Asked for while the list is up, the login shell's environment
        // is likely known by the time a task is chosen.
        if taskShell == nil { _ = taskEnvironment() }
        showList(
            taskItems(), placeholder: "Run a task",
            emptyMessage: workspace == nil ? "Open a folder to run its tasks" : "This folder has no tasks drift knows of"
        )
    }

    /// Opens a list of the folders and files opened lately.
    @objc public func showOpenRecent(_: Any?) {
        showList(recentItems(), placeholder: "Open a recent folder or file", emptyMessage: "Nothing has been opened yet")
    }

    /// What has been opened lately, as the app knows it.
    public var recents: () -> RecentItems = { RecentItems() }
    /// Asks the app to open a folder or a file, wherever it belongs.
    public var onOpenPath: ((String) -> Void)?

    /// What Open Recent lists.
    func recentItems() -> [PaletteItem] {
        recents().rows().map { row in
            PaletteItem(title: row.title, detail: row.detail) { [weak self] in self?.onOpenPath?(row.path) }
        }
    }

    /// What Go to Symbol lists: everything the document defines.
    /// Choosing one puts the caret on its name.
    func symbolItems() -> [PaletteItem] {
        let symbols = (try? editorDocument.outline()) ?? []
        return Outline.rows(symbols).map { row in
            PaletteItem(title: row.title, detail: row.detail) { [weak self] in self?.jump(to: row.position) }
        }
    }

    /// What Set Language lists: going by the file, then every language
    /// there is a pack for.
    func languageItems() -> [PaletteItem] {
        let current = (try? editorDocument.info())?.language
        let languages = ((try? editorDocument.session.languages()) ?? [])
            .sorted { $0.title.localizedCaseInsensitiveCompare($1.title) == .orderedAscending }
        let automatic = PaletteItem(title: "Automatic", detail: "by the file's name and first lines") { [weak self] in
            self?.setLanguage(nil)
        }
        return [automatic] + languages.map { language in
            PaletteItem(title: language.title, detail: language.name == current ? "current" : "") { [weak self] in
                self?.setLanguage(language.name)
            }
        }
    }

    /// Puts the document in the language pack called `name`, or, with
    /// nil, in whatever its file's name and first lines say, and shows
    /// it that way in every pane.
    public func setLanguage(_ name: String?) {
        do {
            try editorDocument.setLanguage(name)
        } catch {
            show(error, doing: "change the language of")
            return
        }
        serveInNewLanguage()
        for pane in editors where pane.document.id == editorDocument.id {
            pane.documentChangedInAnotherView()
        }
        refresh()
    }

    /// Opens a list of everything the document defines; choosing one
    /// goes to it.
    @objc public func showGoToSymbol(_: Any?) {
        showList(symbolItems(), placeholder: "Go to a symbol", emptyMessage: "Nothing in this file has a name drift knows")
    }

    /// Opens a list of languages to put the document in.
    @objc public func showSetLanguage(_: Any?) {
        showList(languageItems(), placeholder: "Set the language", emptyMessage: nil)
    }

    func showList(_ items: [PaletteItem], placeholder: String, emptyMessage: String?) {
        guard let window, palette == nil else { return }
        let model = PaletteModel(items: items, emptyMessage: emptyMessage)
        model.onGoToLine = { [weak self] line in self?.jump(toLine: line) }
        let controller = PaletteController(model: model, theme: theme, placeholder: placeholder)
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window)
    }

    /// Puts the caret at `position` and brings it into view, in the pane
    /// with the keyboard.
    public func goTo(_ position: TextPosition) {
        _ = try? editorDocument.setCursor(position)
        editor.documentDidChangeElsewhere()
    }

    /// Puts the caret at the start of `line` (counted from 0) and brings
    /// it into view, in the pane with the keyboard.
    public func goTo(line: UInt64) {
        _ = try? editorDocument.setCursor(TextPosition(line: line, column: 0))
        editor.documentDidChangeElsewhere()
    }

    // MARK: Sessions

    private static func point(_ offset: CGPoint) -> Session.Point {
        Session.Point(x: offset.x, y: offset.y)
    }

    /// The tabs a saved session can bring back, in their order, each
    /// as the session names it: a file by its path, a document that was
    /// never saved by the name of its draft. One with no file and no
    /// text is not among them: there is nothing to bring back of it.
    private func savableTabs() -> [(tab: WindowTab, saved: Session.Tab)] {
        tabs.compactMap { tab in
            // A task's output is not part of a session.
            if tab.isScratch { return nil }
            // Asked fresh: a tab that is not showing may have been
            // saved or typed in through another pane since it was.
            tab.info = (try? tab.document.info()) ?? tab.info
            if let path = tab.path { return (tab, Session.Tab(path: path)) }
            return tab.isUntitledWithText ? (tab, Session.Tab(draft: tab.draftName)) : nil
        }
    }

    /// The text of every tab that was never saved, to keep as its
    /// draft: the draft's name, the text, and the revision it is at.
    public func drafts() -> [(name: String, text: String, revision: UInt64)] {
        savableTabs().compactMap { entry in
            guard entry.saved.draft != nil, let draft = entry.tab.draft() else { return nil }
            return (entry.tab.draftName, draft.text, draft.revision)
        }
    }

    /// This window as a saved session records it: its documents, each
    /// by its file's path or, if it was never saved, by the name of its
    /// draft; which of them each pane shows; and where the window is.
    /// With them, what each pane has folded, where the window is in
    /// each tab no pane shows, which panel is down the side, and the
    /// jump list.
    /// Nil for a transient window, and for one with nothing but an
    /// untitled document with nothing in it.
    public func sessionWindow() -> Session.Window? {
        guard !isTransient, let window else { return nil }
        let savable = savableTabs()
        let frame = window.frame
        let place = Session.Frame(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height)
        // The document showing stands for the window; if there is
        // nothing to bring back of that one, the first tab that has.
        guard let own = savable.first(where: { $0.tab === currentTab }) ?? savable.first else {
            // Nothing open that can come back: a window on a folder
            // still is one.
            return folders.first.map { workspace in
                var saved = Session.Window(folder: workspace.root, frame: place, wrap: wrapsLines)
                recordSide(in: &saved)
                return saved
            }
        }
        let showsOwn = own.tab === currentTab
        let several = savable.count > 1
        let (layout, panes) = sessionPanes()
        var split: Session.Split?
        if panes.count > 1 {
            let focus = panes.firstIndex { $0.pane == keyPane } ?? panes.firstIndex { $0.view === editor } ?? 0
            split = Session.Split(
                layout: layout,
                panes: panes.map { place, pane in
                    Session.Pane(
                        caret: pane.caret, scroll: Self.point(pane.scrollOffset),
                        tab: several ? savable.firstIndex { $0.tab.id == pane.document.id } : nil,
                        folds: Self.folds(of: pane.document),
                        tabs: several ? heldTabs(of: place, among: savable.map(\.tab)) : nil
                    )
                },
                focus: focus
            )
        }
        // The window's own document where the pane with the keyboard
        // has it; or, when that pane shows another, where it was.
        let ownPlace = showsOwn ? nil : self.place(of: own.tab)
        let caret = showsOwn ? editor.caret : ownPlace?.caret ?? TextPosition(line: 0, column: 0)
        let scroll = showsOwn ? Self.point(editor.scrollOffset) : ownPlace?.scroll ?? Session.Point(x: 0, y: 0)
        var saved = if let path = own.saved.path {
            Session.Window(path: path, frame: place, caret: caret, scroll: scroll, split: split, wrap: wrapsLines)
        } else {
            Session.Window(
                draft: own.tab.draftName, frame: place, caret: caret, scroll: scroll, split: split, wrap: wrapsLines
            )
        }
        if several { saved.tabs = savable.map(\.saved) }
        saved.folder = folders.first?.root
        saved.folds = showsOwn ? Self.folds(of: editor.document) : ownPlace?.folds
        if several { saved.places = places(of: savable.map(\.tab), own: own.tab) }
        if workspace != nil {
            saved.side = switch sideMode {
            case .search: .search
            case .changes: .changes
            case .files, .flows, .feature: nil
            }
        }
        followEdits()
        let kept = Session.Jumps(jumps)
        saved.jumps = kept.places.isEmpty ? nil : kept
        recordSide(in: &saved)
        return saved
    }

    /// The panes a session records, in reading order, each with the
    /// editor whose caret and scroll it records, and the layout they
    /// are in. A session keeps no Markdown preview: a pane that shows
    /// one is recorded on the document it kept a view of, if it has
    /// one, and is left out of the layout if not.
    private func sessionPanes() -> (layout: PaneLayout, panes: [(pane: PaneLayout.Pane, view: EditorView)]) {
        var layout = grid.arrangement
        var panes: [(pane: PaneLayout.Pane, view: EditorView)] = []
        for pane in grid.arrangement.panes {
            if let view = grid.view(for: pane) as? EditorView {
                panes.append((pane, view))
            } else if let view = tabs(in: pane).lazy.compactMap({ self.paneViews[pane]?[$0.id] }).first {
                panes.append((pane, view))
            } else {
                layout.close(pane)
            }
        }
        return (layout, panes)
    }

    /// The lines `document`'s view has something folded under; nil for
    /// none, as a session keeps them.
    private static func folds(of document: EditorDocument) -> [UInt64]? {
        let lines = (try? document.foldedLines()) ?? []
        return lines.isEmpty ? nil : lines
    }

    /// Where the window is in `tab`, which no pane may be showing: as
    /// the pane with the keyboard last had it, or else whichever pane
    /// did, or where a saved session put it if it has not been shown
    /// since. Nil for a tab that has never been shown.
    private func place(of tab: WindowTab) -> Session.Place? {
        if let saved = tab.restoredPlace {
            return Session.Place(tab: 0, caret: saved.caret, scroll: saved.scroll, folds: Self.folds(of: tab.document))
        }
        let kept = paneViews[keyPane]?[tab.id]
            ?? tab.holder
            ?? paneViews.values.lazy.compactMap { $0[tab.id] }.first
        guard let view = kept, let state = try? view.document.refresh() else { return nil }
        return Session.Place(
            tab: 0, caret: state.caret, scroll: Self.point(view.scrollOffset), folds: Self.folds(of: view.document)
        )
    }

    /// Where the window is in each of `tabs` that no pane shows, other
    /// than `own`, which the window's own caret and scroll are for.
    private func places(of tabs: [WindowTab], own: WindowTab) -> [Session.Place] {
        let shown = Set(editors.map(\.document.id))
        return tabs.enumerated().compactMap { index, tab in
            guard tab !== own, !shown.contains(tab.id), var place = place(of: tab) else { return nil }
            place.tab = index
            return place
        }
    }

    /// Records in `saved` how wide each panel down the side was dragged
    /// to, and which folders are open in the tree and how wide it was
    /// dragged to, for a window on a folder.
    private func recordSide(in saved: inout Session.Window) {
        let panels = Session.PanelWidths(
            search: sideWidths[.search].map(Double.init), changes: sideWidths[.changes].map(Double.init),
            flows: sideWidths[.flows].map(Double.init), feature: sideWidths[.feature].map(Double.init)
        )
        saved.panelWidths = panels.isEmpty ? nil : panels
        saved.assistantWidth = chatWidth == 380 ? nil : Double(chatWidth)
        guard workspace != nil else { return }
        let open = treeOpenNow().open
        saved.treeOpen = open[0].isEmpty ? nil : open[0]
        if folders.count > 1 {
            saved.folders = zip(folders, open).map { Session.Folder(path: $0.root, treeOpen: $1) }
        }
        saved.sidebarWidth = sideWidths[.files].map(Double.init)
        saved.search = search.saved
    }

    /// Puts the window, its tabs, its panes, and each pane's caret and
    /// scroll position back where a saved session had them, as far as
    /// that still makes sense. The window is on the document the saved
    /// one names as its own; `open` opens each of its other tabs, and
    /// answers nil for one that cannot be opened, which is left out.
    public func restore(_ saved: Session.Window, opening open: (Session.Tab) -> EditorDocument? = { _ in nil }) {
        // A large file that comes back is still being read.
        defer { watchLoading() }
        let frame = NSRect(x: saved.frame.x, y: saved.frame.y, width: saved.frame.width, height: saved.frame.height)
        // Only onto a screen that is still there.
        if saved.frame.isUsable, NSScreen.screens.contains(where: { $0.visibleFrame.intersects(frame) }) {
            window?.setFrame(frame, display: false)
        }
        // Before the panes are placed: where a pane is scrolled to is
        // read by how its lines are shown.
        wrapsLines = saved.wrap

        // The tabs, in the order they were in. Which saved tab each is.
        var restored: [Int: WindowTab] = [:]
        if !saved.tabs.isEmpty {
            let own = currentTab
            let ownPlace = saved.tabs.firstIndex { $0.path == saved.path && $0.draft == saved.draft }
            var ordered: [WindowTab] = []
            for (index, entry) in saved.tabs.enumerated() {
                if index == ownPlace {
                    restored[index] = own
                    ordered.append(own)
                    continue
                }
                guard let document = open(entry),
                      !ordered.contains(where: { $0.id == document.id }), document.id != own.id
                else { continue }
                let tab = WindowTab(document: document)
                if let draft = entry.draft { tab.draftName = draft }
                restored[index] = tab
                ordered.append(tab)
            }
            if !ordered.contains(where: { $0 === own }) { ordered.insert(own, at: 0) }
            strip = ordered
            // Each tab no pane showed, where it was: its folds now, and
            // its caret and scroll when a pane first shows it.
            for spot in saved.places {
                guard let tab = restored[spot.tab], tab !== own else { continue }
                try? tab.document.refold(spot.folds ?? [])
                tab.restoredPlace = (spot.caret, spot.scroll)
            }
        }
        restoreSide(saved.side)
        restoreSearch(saved.search)
        if let kept = saved.jumps {
            jumps = kept.list
            followEdits()
        }

        // The tree as it was: its folders open, and as wide.
        if workspace != nil {
            if let several = saved.folders, several.count > 1 {
                restoreFolders(several)
            } else if let open = saved.treeOpen {
                fileTree.tree.expand(open)
            }
            if let width = saved.sidebarWidth, width.isFinite { setWidth(CGFloat(width), of: .files) }
        }
        // A feature's panel needs no folder, so these come back with or
        // without one.
        chatWidth = CGFloat(saved.assistantWidth ?? 380)
        if let widths = saved.panelWidths {
            for (mode, width) in [(SideMode.search, widths.search), (.changes, widths.changes),
                                  (.flows, widths.flows), (.feature, widths.feature)] {
                if let width, width.isFinite { setWidth(CGFloat(width), of: mode) }
            }
        }

        if let split = saved.split, restore(split, tabs: restored) { return }
        place(editor, caret: saved.caret, scroll: saved.scroll, folds: saved.folds)
        refresh()
    }

    /// Puts back the panel a saved session had down the side of a
    /// window on a folder. A side that was put away stays away.
    private func restoreSide(_ side: Session.Side?) {
        guard workspace != nil, let side else { return }
        sideMode = switch side {
        case .search: .search
        case .changes: .changes
        }
        layOutSidebar()
    }

    /// Which of `savable` the bar over `pane` holds, by their numbers
    /// there.
    private func heldTabs(of pane: PaneLayout.Pane, among savable: [WindowTab]) -> [Int]? {
        savable.indices.filter { paneTabs.holds(pane, savable[$0].id) }
    }

    private func place(_ pane: EditorView, caret: TextPosition, scroll: Session.Point, folds: [UInt64]? = nil) {
        // Folds first: they say which rows the scroll position counts.
        if let folds { try? pane.document.refold(folds) }
        _ = try? pane.document.setCursor(caret)
        pane.documentDidChangeElsewhere()
        pane.scrollOffset = CGPoint(x: scroll.x, y: scroll.y)
    }

    /// Splits a window that is still one pane the way `split` says,
    /// with each pane on the tab it showed: `tabs` has the tab for each
    /// number a saved pane can name. False, with the window left as one
    /// pane, if that cannot be done.
    private func restore(_ split: Session.Split, tabs restored: [Int: WindowTab] = [:]) -> Bool {
        guard split.isUsable, editors.count == 1 else { return false }
        // This window's pane, and a new view of the document for each of
        // the others.
        var panes = [editor]
        while panes.count < split.panes.count, let document = try? editor.document.openView() {
            let pane = EditorView(document: document, theme: theme)
            pane.wrapsLines = wrapsLines
            panes.append(pane)
        }
        guard panes.count == split.panes.count, grid.restore(split.layout, views: panes) else {
            for pane in panes.dropFirst() { try? pane.document.closeView() }
            return false
        }
        for pane in panes.dropFirst() { adopt(pane) }
        paneViews = [:]
        // The panes are numbered as the saved layout numbers them.
        paneTabs = PaneTabs(pane: grid.arrangement.panes[0], tabs: [])
        for pane in panes {
            if let place = grid.pane(of: pane) { paneViews[place] = [pane.document.id: pane] }
        }
        updateFading()
        // Each pane on its own tab. A pane whose tab did not come back
        // stays on the window's own document.
        for (pane, saved) in zip(panes, split.panes) {
            guard let place = grid.pane(of: pane) else { continue }
            // The tabs its own bar held.
            for tab in (saved.tabs ?? []).compactMap({ restored[$0] }) {
                paneTabs.add(tab.id, to: place)
            }
            guard let tab = saved.tab.flatMap({ restored[$0] }) else { continue }
            show(tab, in: place)
        }
        // Sizes first: a scroll position only means something in a pane
        // that has its size.
        window?.layoutIfNeeded()
        let shown = editors
        for (pane, saved) in zip(shown, split.panes) {
            place(pane, caret: saved.caret, scroll: saved.scroll, folds: saved.folds)
        }
        if shown.indices.contains(split.focus) { editor = shown[split.focus] }
        keyPane = grid.pane(of: editor) ?? firstPane
        window?.makeFirstResponder(editor)
        refresh()
        return true
    }

    public func windowDidMove(_: Notification) {
        onStateChange?()
    }

    public func windowDidResize(_: Notification) {
        layOutSidebar()
        palette?.refit()
        onStateChange?()
    }

    // MARK: Saving

    /// Saves the shown document to its file, asking where if it has
    /// none. Returns whether it was saved.
    @discardableResult
    public func save() -> Bool {
        save(currentTab)
    }

    /// Saves `tab`'s document to its file, asking where if it has none.
    @discardableResult
    func save(_ tab: WindowTab) -> Bool {
        do {
            let info = try tab.document.info()
            return info.path == nil ? saveAs(tab) : write(tab, to: nil)
        } catch {
            reportSaveFailure(error, tab: tab, destination: nil)
            return false
        }
    }

    /// Asks for a file and saves the shown document there. Returns
    /// whether it was saved.
    @discardableResult
    public func saveAs() -> Bool {
        saveAs(currentTab)
    }

    private func saveAs(_ tab: WindowTab) -> Bool {
        let panel = NSSavePanel()
        panel.canCreateDirectories = true
        if let info = try? tab.document.info() {
            panel.nameFieldStringValue = info.name
            if let path = info.path {
                panel.directoryURL = URL(fileURLWithPath: path).deletingLastPathComponent()
            }
        }
        guard panel.runModal() == .OK, let url = panel.url else { return false }
        return write(tab, to: url.path)
    }

    /// Writes the shown document to `path`, or to its own file when
    /// nil, and says so if it cannot.
    @discardableResult
    public func write(to path: String?) -> Bool {
        write(currentTab, to: path)
    }

    private func write(_ tab: WindowTab, to path: String?) -> Bool {
        do {
            try tab.document.save(to: path)
            tab.askedAboutDiskChange = false
            tab.info = try? tab.document.info()
            control?.documentSaved(tab.id, path: tab.path)
            flowsMayHaveChanged()
            architectureMayHaveChanged()
            refresh()
            // What a search listed in this file may not be there now.
            search.checkStale()
            return true
        } catch {
            reportSaveFailure(error, tab: tab, destination: path)
            return false
        }
    }

    // Closing a background tab can save a different file than the window title.
    private func reportSaveFailure(_ error: EngineError, tab: WindowTab, destination: String?) {
        let path = destination ?? tab.path
        let name = path.map { ($0 as NSString).lastPathComponent } ?? tab.title
        var detail = error.description
        if case .command("disk_changed", _) = error {
            detail = "The file changed on disk. Your edits are still open. Choose Save As to keep a separate copy, or Revert to Saved to discard your edits."
        }
        if let path { detail += "\n\n\(path)" }
        tell("Couldn’t save “\(name)”.", detail)
    }

    @objc public func saveDocument(_: Any?) {
        save()
    }

    @objc public func saveDocumentAs(_: Any?) {
        saveAs()
    }

    /// Only discard the version the user saw when the alert opened.
    @objc public func revertDocumentToSaved(_: Any?) {
        do {
            let before = try editorDocument.info()
            guard before.path != nil, !currentTab.isScratch else {
                say("This tab has no saved file to revert to.")
                return
            }
            if before.dirty {
                if before.disk == "changed" { currentTab.askedAboutDiskChange = true }
                guard askToRevert(before) else { return }
                let now = try editorDocument.info()
                guard before.id == now.id, before.path == now.path, before.revision == now.revision else {
                    say("The document changed. Nothing was reverted.")
                    return
                }
            }
            try editorDocument.reload()
            currentTab.askedAboutDiskChange = false
            control?.documentReloaded(editorDocument.id, path: currentTab.path)
            for pane in editors where pane !== editor && pane.document.id == editorDocument.id {
                pane.documentChangedInAnotherView()
            }
            editor.documentDidChangeElsewhere()
            refresh()
        } catch {
            show(error, doing: "reload")
        }
    }

    /// Says that something could not be done, and why. An alert,
    /// unless a test listens instead: an alert nobody can answer stops
    /// a test for good.
    public var tell: (_ message: String, _ detail: String) -> Void = { message, detail in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = message
        alert.informativeText = detail
        alert.runModal()
    }

    func show(_ error: any Error, doing what: String) {
        let message = "drift could not \(what) \"\(window?.title ?? "this document")\"."
        if case let EngineError.command(_, detail) = error {
            tell(message, detail)
        } else {
            tell(message, "\(error)")
        }
    }

    // MARK: Closing

    /// Asks about each document with unsaved changes, in the order of
    /// the tabs. Any Cancel keeps the window open.
    public func windowShouldClose(_: NSWindow) -> Bool {
        mayCloseEveryTab(keepingDrafts: false)
    }

    /// Whether every tab may close. With `keepingDrafts`, a document
    /// that was never saved is not asked about: its text is being kept
    /// as a draft, and comes back with the session.
    public func mayCloseEveryTab(keepingDrafts: Bool) -> Bool {
        for tab in tabs {
            tab.info = (try? tab.document.info()) ?? tab.info
            if keepingDrafts, tab.isUntitledWithText { continue }
            guard mayClose(tab) else { return false }
        }
        return true
    }

    public func windowWillClose(_: Notification) {
        discardChat()
        for entry in running.values { stop(entry) }
        running = [:]
        stopHearingServers()
        stopHearingGit()
        stopFlows()
        readingWait?.timer.invalidate()
        readingWait = nil
        stopWatchingLoading()
        if let statusRoomObserver { NotificationCenter.default.removeObserver(statusRoomObserver) }
        statusRoomObserver = nil
        navigationTimer?.invalidate()
        closeAssist()
        // What this window was picking out is no longer wanted.
        search.stop()
        try? editorDocument.session.clearHighlight(slot: 0, scope: highlightScope)
        // Closing a document closes every pane's view of it.
        for tab in tabs {
            try? tab.document.close()
            control?.documentClosed(tab.id, path: tab.path)
        }
        onClose?(self)
        onClose = nil
    }

    // MARK: Changes made by something else

    public func windowDidBecomeKey(_: Notification) {
        if closesIfWorktreeIsGone() { return }
        // What was done to the repository while the window was away:
        // in a terminal, as like as not.
        refreshGit()
        search.checkStale()
        guard let info = try? editorDocument.info(), info.disk == "changed" else { return }
        guard !info.dirty || !currentTab.askedAboutDiskChange else { return }
        revertDocumentToSaved(nil)
    }
}
