import AppKit
import DriftCore

extension EditorWindowController {
    public func configureChat(_ settings: Settings) {
        chatProvider = settings.aiProvider
        localPort = settings.localPort
        chat?.configure(chatProvider, port: localPort)
    }

    @objc public func showProjectRules(_ sender: Any?) {
        if chatDock.isHidden { showChat(sender) }
        chat?.openRules()
    }

    @objc public func showChat(_ sender: Any?) {
        if !chatDock.isHidden {
            collapseChat()
            return
        }
        guard let root = workspace?.root else {
            say("Open a Git repository before asking a question.")
            return
        }
        if chat?.root != root {
            discardChat()
            let pane = ChatSheet(root: root, file: "", destination: chatProvider, port: localPort)
            pane.writing.grid = grid
            pane.openResult = { [weak self] paths, title in
                guard let self, let owner = self.workspace, owner.root == root else { return }
                self.fileTree.tree.reload()
                self.reloadFilesChangedOnDisk(only: Set(paths))
                guard let target = paths.first(where: { FileManager.default.fileExists(atPath: $0) }) else { return }
                // Undo and an explicit whole-checkout task can include siblings.
                guard owner.file(absolute: target) != nil || self.gitStatus.flatMap({ Workspace.relativePath(of: target, under: $0.root) }) != nil else {
                    self.say("Changes saved outside the open folder. Open the checkout to view them.")
                    return
                }
                do {
                    self.openInPlaceOfBlank(try EditorDocument.open(path: target, in: owner.session))
                } catch {
                    self.tell(title + ". Drift could not open " + (target as NSString).lastPathComponent + ".", String(describing: error))
                }
            }
            pane.manageRules = { [weak self] in self?.showGateStatus(nil) }
            pane.openPatterns = { [weak self] in self?.showCapabilities(nil) }
            pane.reviewRule = { [weak self] proposal in
                self?.openFlowConsole(at: .capabilities)?.reviewStandard(proposal)
            }
            pane.onAISettings = { [weak self] in self?.onAISettings() }
            pane.currentFile = { [weak self] in
                guard let self, let owner = self.workspace, owner.root == root, let path = self.currentTab.path else { return nil }
                return owner.file(absolute: path)?.relative
            }
            pane.editorText = { [weak self] path in
                guard let self, let owner = self.workspace, owner.root == root else { return nil }
                return try? ChatExcerpt.wholeFile(self.editorDocument, in: owner, path: path)
            }
            pane.selectedCode = { [weak self, weak pane] in
                guard let self, let pane else { return [] }
                let doc = self.editorDocument
                guard let info = try? doc.info() else { return [] }
                let path = info.path == nil ? "Untitled" : pane.currentFile()
                guard let path else { return [] }
                return (try? ChatExcerpt.capture(doc, path: path)) ?? []
            }
            pane.active = { [weak self] in self?.workspace?.root == root }
            pane.session = editorDocument.session
            pane.restyle(theme)
            pane.didApply = { [weak self] in self?.engineWasAskedFromOutside() }
            pane.onCollapse = { [weak self] in self?.collapseChat() }
            chat = pane
        }
        guard let chat else { return }
        chatDock.isHidden = false
        chatHandle.isHidden = false
        header.chatButton.contentTintColor = .controlAccentColor
        layOutSidebar()
        chatDock.addSubview(chat.view)
        NSLayoutConstraint.activate([
            chat.view.leadingAnchor.constraint(equalTo: chatDock.leadingAnchor),
            chat.view.trailingAnchor.constraint(equalTo: chatDock.trailingAnchor),
            chat.view.topAnchor.constraint(equalTo: chatDock.topAnchor),
            chat.view.bottomAnchor.constraint(equalTo: chatDock.bottomAnchor),
        ])
        chat.review.attach(to: grid)
        chat.focus()
    }

    private func collapseChat() {
        guard !chatDock.isHidden else { return }
        chat?.inspection.dismiss()
        window?.makeFirstResponder(editor)
        chat?.writing.clear()
        chat?.review.preview.removeFromSuperview()
        chat?.view.removeFromSuperview()
        chatDock.isHidden = true
        chatHandle.isHidden = true
        header.chatButton.contentTintColor = nil
        layOutSidebar()
    }

    func discardChat() {
        guard let chat else { return }
        collapseChat()
        chat.clear()
        self.chat = nil
    }
}

@MainActor
final class ChatSheet: NSObject, NSTextFieldDelegate, NSTextViewDelegate {
    let view = NSView()
    let chatView = NSView()
    let chatScroll = NSScrollView()
    let activity = ChatActivityView()
    let inspection = ActivityPreview()
    var manageRules: () -> Void = {}
    var openPatterns: () -> Void = {}
    var reviewRule: (RulePreview) -> Void = { _ in }
    private lazy var rules = RuleAssistant(self, helper: helper)
    private let ruleButton = NSButton(title: "Rules", target: nil, action: nil)
    var onCollapse: () -> Void = {}
    var onAISettings: () -> Void = {}
    let provider = NSButton(title: "", target: nil, action: nil)
    private(set) var destination: Settings.AIProvider
    private(set) var localPort: Int
    private var providerLabel: String {
        destination == .local ? "Local · \(localPort)" : destination.title
    }
    let mode = NSPopUpButton()
    let model = NSPopUpButton()
    let reload = NSButton(title: "Load Models", target: nil, action: nil)
    private let providerRow = NSStackView()
    private let modelRow = NSStackView()
    var selectedModel: String? { model.indexOfSelectedItem > 0 ? model.titleOfSelectedItem : nil }
    let file = NSTextField()
    let source = NSButton(checkboxWithTitle: "Include committed source", target: nil, action: nil)
    let prompt = NSTextView()
    let details = NSTextView()
    var currentFile: () -> String? = { nil }
    var editorText: (String) -> ChatExcerpt? = { _ in nil }
    var selectedCode: () -> [ChatExcerpt] = { [] }
    private(set) var excerpts: [ChatExcerpt] = []
    private let addCode = NSButton(title: "+ Selection", target: nil, action: nil)
    private let attached = NSStackView()
    private(set) var history = ChatHistory()
    private let logView = ChatLogView()
    private var chatID: Int?
    private var readOnlyChat = false
    private var matchCount = 0
    private var ruleReference: String?
    private static let projectHelp = "Include relevant committed excerpts from this folder as read-only context. Choose View request to inspect the exact text before sending."
    private let project = NSButton(checkboxWithTitle: "Project context", target: nil, action: nil)
    private var projectReference: String?
    private var projectID: String?
    private var reviewedProjectID: String?
    private var direct = false
    private var pending: String?
    private var answer = ""
    private let controlZoom = ControlZoom()
    private var theme = EditorTheme.standard
    private var replyLanguage: String?
    private var replyStart: Int?
    private var lastRender = TimeInterval.zero
    private let folder = NSTextField(labelWithString: "")
    private let heading = NSTextField(labelWithString: "Ask Drift")
    let latest = NSButton(title: "↓ Latest", target: nil, action: nil)
    let setup = NSButton(title: "Model settings", target: nil, action: nil)
    let scope = NSTextField(wrappingLabelWithString: "")
    private var settingsRows: [NSView] = []
    private var composerInset: CGFloat { 6 * theme.scale }
    let composer = ChatComposer()
    private var payload = ""
    let placeholder: NSTextField = ComposerHint(labelWithString: "Message Drift…")
    private var lastReply = ""
    private var lastQuestion = ""
    private let files = NSButton(title: "+ Files", target: nil, action: nil)
    private let fileActions = NSStackView()
    private let attachText = NSButton(title: "Attach editor text", target: nil, action: nil)
    private var missingFile: String? {
        didSet {
            attachText.isHidden = missingFile == nil
            status.textColor = missingFile == nil ? .secondaryLabelColor : .systemOrange
        }
    }
    private let matches = NSPopUpButton(frame: .zero, pullsDown: true)
    let writing = AgentWriting()
    var openResult: ([String], String) -> Void = { _, _ in }
    let agentOptions = AgentOptionsView()
    private let hint = NSTextField(labelWithString: "⇧ Return for a new line")
    private var taskGoal: String?
    let refreshGit = NSButton(title: "Refresh Git", target: nil, action: nil)
    private let copilotSetup = NSButton(title: "Set Up Copilot…", target: nil, action: nil)
    private var taskAction: String?
    private var retryingCheck = false
    private var taskPaths: [String] = []
    private var previousText: NSAttributedString?
    private var workspaceTask: Bool {
        mode.indexOfSelectedItem == 3 && file.stringValue.isEmpty && handoff == nil
    }
    private let primary = NSButton(title: "Send", target: nil, action: nil)
    private let cancel = NSButton(title: "Stop", target: nil, action: nil)
    private let retry = NSButton(title: "Retry", target: nil, action: nil)
    private let previewButton = NSButton(title: "Preview", target: nil, action: nil)
    private let copyReply = NSButton(title: "Copy reply", target: nil, action: nil)
    let welcome = NSTextField(wrappingLabelWithString: "What can I help with?\n\nAsk about this project or a coding idea. Choose Preview to check what you’ll share.")
    let transcript: NSTextView = ChatTranscript()
    let status = NSTextField(labelWithString: "Load models to start chatting. Plan works offline.")
    let root: String
    var session: EngineSession?
    var didApply: () -> Void = {}
    private var buffers: ChatBuffers?
    let review = ChatReviewView(frame: .zero)
    private var reviewControls: [NSView] = []
    private var suspendedControls: [NSView] = []
    private var proposalStart: Int?
    // Text-only helpers do not send structured patch data.
    let selection = NSTextField()
    var active: () -> Bool = { true }
    private var exchange: ChatExchange?
    private var handoff: [String: Any]?
    private var reference = ""
    private var location = ""
    let sendButton = NSButton(title: "Send", target: nil, action: nil)
    private let referenceButton = NSButton(title: "View file", target: nil, action: nil)

    private let helper: URL

    init(root: String, file path: String, destination: Settings.AIProvider = .copilot, port: Int = 1234,
         helper: URL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/drift-chat")) {
        self.destination = destination
        self.localPort = port
        self.helper = helper
        self.root = root
        super.init()
        view.translatesAutoresizingMaskIntoConstraints = false
        for child in [chatView, rules.view] as [NSView] {
            child.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(child)
            NSLayoutConstraint.activate([
                child.leadingAnchor.constraint(equalTo: view.leadingAnchor),
                child.trailingAnchor.constraint(equalTo: view.trailingAnchor),
                child.topAnchor.constraint(equalTo: view.topAnchor),
                child.bottomAnchor.constraint(equalTo: view.bottomAnchor)
            ])
        }
        chatScroll.translatesAutoresizingMaskIntoConstraints = false
        chatView.addSubview(chatScroll)
        chatScroll.hasVerticalScroller = true
        chatScroll.autohidesScrollers = true
        chatScroll.scrollerStyle = .overlay
        // The editor already supplies the same material behind both sidebars.
        chatScroll.drawsBackground = false
        chatScroll.setAccessibilityLabel("Ask Drift")
        provider.title = providerLabel
        provider.image = NSImage(systemSymbolName: "gearshape", accessibilityDescription: "AI settings")
        provider.imagePosition = .imageLeading
        provider.controlSize = .small
        provider.toolTip = "Open Settings → AI to set up Copilot or change the provider or local port"
        provider.target = self
        provider.action = #selector(openAISettings)
        mode.addItems(withTitles: ["Ask", "Plan", "Edit", "Agent"])
        model.setAccessibilityLabel("Model")
        model.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        model.setContentHuggingPriority(.defaultLow, for: .horizontal)
        model.cell?.lineBreakMode = .byTruncatingMiddle
        reload.target = self
        reload.action = #selector(loadModels)
        reload.controlSize = .small
        reload.toolTip = "Contact the selected provider to list models without sending the question or files"
        setModels([])
        file.stringValue = path
        file.placeholderString = "Tracked paths, separated by commas"
        file.setAccessibilityLabel("Repository file")
        func textArea(_ text: NSTextView, editable: Bool) -> NSScrollView {
            text.isEditable = editable
            text.isRichText = false
            text.isSelectable = true
            text.isVerticallyResizable = true
            text.autoresizingMask = [.width]
            text.textContainer?.widthTracksTextView = true
            text.textContainerInset = NSSize(width: 8, height: 9)
            text.font = .systemFont(ofSize: 13)
            text.isAutomaticQuoteSubstitutionEnabled = false
            text.isAutomaticDashSubstitutionEnabled = false
            text.isAutomaticTextReplacementEnabled = false
            let scroll = NSScrollView()
            scroll.hasVerticalScroller = true
            scroll.autohidesScrollers = true
            scroll.scrollerStyle = .overlay
            scroll.documentView = text
            scroll.wantsLayer = true
            scroll.layer?.cornerRadius = 9
            return scroll
        }
        // NSScrollView tiles its own subviews. Keep hints in the fixed
        // viewport as siblings of the scroll view, outside the document.
        func withHint(_ scroll: NSScrollView, _ hint: NSTextField) -> NSView {
            let container = NSView()
            scroll.autoresizingMask = [.width, .height]
            hint.translatesAutoresizingMaskIntoConstraints = false
            container.addSubview(scroll)
            container.addSubview(hint)
            return container
        }
        let transcriptScroll = textArea(transcript, editable: false)
        transcriptScroll.drawsBackground = false
        transcript.drawsBackground = false
        let conversation = withHint(transcriptScroll, welcome)
        latest.isHidden = true
        latest.toolTip = "Jump to the latest message"
        latest.setAccessibilityLabel("Jump to the latest message")
        let viewport = transcriptScroll.contentView
        viewport.postsBoundsChangedNotifications = true
        transcript.postsFrameChangedNotifications = true
        NotificationCenter.default.addObserver(self, selector: #selector(copilotSignedIn), name: .copilotSignedIn, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(updateLatest), name: NSView.boundsDidChangeNotification, object: viewport)
        NotificationCenter.default.addObserver(self, selector: #selector(updateLatest), name: NSView.frameDidChangeNotification, object: transcript)
        let promptScroll = textArea(prompt, editable: true)
        // Put padding outside the scrolling text so the edges of the box
        // don't show a sliver of the next line when the draft fills it.
        prompt.textContainerInset.height = 0
        prompt.drawsBackground = false
        promptScroll.drawsBackground = false
        promptScroll.layer?.cornerRadius = 0
        composer.boxType = .custom
        composer.titlePosition = .noTitle
        composer.fillColor = .textBackgroundColor
        composer.borderColor = .separatorColor
        composer.cornerRadius = 9
        composer.contentView = withHint(promptScroll, placeholder)
        composer.contentViewMargins = NSSize(width: 0, height: composerInset - composer.borderWidth)
        let inspector = textArea(details, editable: false)
        details.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        details.setAccessibilityLabel("Request details")
        inspector.isHidden = true
        // Inspecting a large prompt uses the conversation viewport. The
        // current approval, Activity and Stop stay reachable at every width.
        chatView.addSubview(inspector)
        inspector.translatesAutoresizingMaskIntoConstraints = false
        composer.setContentHuggingPriority(.required, for: .vertical)
        composer.setContentCompressionResistancePriority(.required, for: .vertical)
        prompt.isHorizontallyResizable = false
        prompt.alignment = .left
        for viewport in [chatView, composer] {
            viewport.postsFrameChangedNotifications = true
            NotificationCenter.default.addObserver(self, selector: #selector(composerResized),
                                                   name: NSView.frameDidChangeNotification, object: viewport)
        }
        prompt.delegate = self
        placeholder.font = prompt.font
        placeholder.textColor = .placeholderTextColor
        let inset = prompt.textContainerInset
        let padding = prompt.textContainer?.lineFragmentPadding ?? 0
        NSLayoutConstraint.activate([
            placeholder.leadingAnchor.constraint(equalTo: promptScroll.leadingAnchor, constant: inset.width + padding),
            placeholder.topAnchor.constraint(equalTo: promptScroll.topAnchor, constant: inset.height)
        ])
        transcript.setAccessibilityLabel("Conversation")
        welcome.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        welcome.textColor = .secondaryLabelColor
        welcome.alignment = .center
        welcome.font = .systemFont(ofSize: 13, weight: .medium)
        NSLayoutConstraint.activate([
            welcome.centerYAnchor.constraint(equalTo: conversation.centerYAnchor),
            welcome.leadingAnchor.constraint(equalTo: conversation.leadingAnchor, constant: 22),
            welcome.trailingAnchor.constraint(equalTo: conversation.trailingAnchor, constant: -22)
        ])
        model.target = self
        model.action = #selector(changeModel)
        mode.target = self
        mode.action = #selector(modeChanged)
        source.target = self
        source.action = #selector(fileChanged)
        setup.target = self
        setup.action = #selector(toggleSetup)
        setup.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        setup.cell?.lineBreakMode = .byTruncatingMiddle
        setup.setAccessibilityLabel("Show or hide chat settings")
        heading.font = .boldSystemFont(ofSize: 14)
        let dismiss = NSButton(title: "Hide", target: self, action: #selector(close))
        dismiss.toolTip = "Collapse chat"
        let reset = NSButton(title: "New Chat", target: self, action: #selector(newChat))
        reset.toolTip = "Stop and start a new saved chat in this project"
        logView.request = { [weak self] in self?.manage($0) }
        logView.toggle.target = self
        logView.toggle.action = #selector(toggleLog)
        ruleButton.target = self
        ruleButton.action = #selector(openRules)
        ruleButton.toolTip = "Inspect rules, compare patterns and simulate a standard"
        heading.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        heading.lineBreakMode = .byTruncatingTail
        // Rules simulates a standard. History is project-scoped. Both need
        // distinct shortcuts even when the model name uses all remaining width.
        for (button, symbol) in [(ruleButton,"checklist"), (logView.toggle,"clock.arrow.circlepath"),
                                 (reset,"square.and.pencil"), (dismiss,"sidebar.right"),
                                 (copyReply,"doc.on.doc")] {
            button.setAccessibilityLabel(button.title)
            button.toolTip = button.toolTip ?? button.title
            if let image = NSImage(systemSymbolName: symbol, accessibilityDescription: button.title) {
                button.image = image
                button.imagePosition = .imageOnly
                button.isBordered = false
                button.contentTintColor = .secondaryLabelColor
                button.widthAnchor.constraint(equalToConstant: 25).isActive = true
                button.heightAnchor.constraint(greaterThanOrEqualToConstant: 24).isActive = true
            }
        }
        for action in [setup, provider, reload, files, addCode, retry, previewButton] {
            action.isBordered = false
            action.contentTintColor = .secondaryLabelColor
        }
        let title = NSStackView(views: [heading, setup, NSView(), ruleButton, logView.toggle, reset, dismiss])
        folder.stringValue = URL(fileURLWithPath: root).lastPathComponent
        folder.toolTip = root
        folder.lineBreakMode = .byTruncatingMiddle
        folder.font = .systemFont(ofSize: 11)
        folder.textColor = .secondaryLabelColor
        refreshGit.target = self
        refreshGit.action = #selector(refreshRepository)
        refreshGit.isHidden = true
        refreshGit.controlSize = .small
        copilotSetup.target = self
        copilotSetup.action = #selector(openAISettings)
        copilotSetup.controlSize = .small
        copilotSetup.isHidden = true
        copilotSetup.toolTip = "Open Settings → AI to sign in with GitHub"
        status.isSelectable = true
        status.lineBreakMode = .byWordWrapping
        status.maximumNumberOfLines = 5
        status.font = .systemFont(ofSize: 12)
        status.textColor = .secondaryLabelColor
        for field in [folder, file, selection, status] {
            field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        }
        for field in [file, selection] {
            field.usesSingleLineMode = true
            field.delegate = self
        }
        for item in [mode, provider, NSView(), reload] { providerRow.addArrangedSubview(item) }
        providerRow.spacing = 4
        provider.cell?.lineBreakMode = .byTruncatingMiddle
        provider.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        modelRow.addArrangedSubview(model)
        modelRow.spacing = 4
        attached.orientation = .vertical
        attached.alignment = .leading
        attached.spacing = 3
        attached.isHidden = true
        addCode.target = self
        addCode.action = #selector(addSelection)
        addCode.toolTip = "Attach highlighted code from the editor, including unsaved changes"
        attachText.target = self
        attachText.action = #selector(attachEditorText)
        attachText.toolTip = "Replace the missing attachment with a snapshot of the entire editor buffer, including unsaved changes"
        attachText.isHidden = true
        agentOptions.undo.target = self
        agentOptions.undo.action = #selector(restoreTask)
        agentOptions.scope.delegate = self
        project.state = .on
        project.controlSize = .small
        project.target = self
        project.action = #selector(toggleProject)
        project.toolTip = Self.projectHelp
        let paths = NSStackView(views: [project, files, addCode, NSView(), copyReply])
        fileActions.addArrangedSubview(source)
        fileActions.addArrangedSubview(NSView())
        fileActions.addArrangedSubview(referenceButton)
        let current = NSButton(title: "Current file", target: self, action: #selector(addCurrent))
        let suggest = NSButton(title: "Suggest", target: self, action: #selector(suggestFiles))
        suggest.toolTip = "Find committed filenames related to your question locally"
        matches.target = self
        matches.action = #selector(chooseMatch)
        matches.isHidden = true
        matches.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let choices = NSStackView(views: [current, suggest, NSView(), matches])
        for (button, action) in [
            (sendButton, #selector(send)), (primary, #selector(submit)), (cancel, #selector(stop)),
            (retry, #selector(restore)), (previewButton, #selector(preview)), (files, #selector(toggleFiles)),
            (activity.request, #selector(toggleInspector)), (referenceButton, #selector(showReference)),
            (copyReply, #selector(copyAnswer)), (latest, #selector(jumpToLatest))
        ] {
            button.target = self
            button.action = action
        }
        primary.bezelColor = .controlAccentColor
        sendButton.bezelColor = .controlAccentColor
        hint.font = .systemFont(ofSize: 11)
        hint.textColor = .secondaryLabelColor
        hint.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        hint.lineBreakMode = .byTruncatingTail
        let controls = NSStackView(views: [latest, hint, agentOptions.approval, NSView(), retry, previewButton, primary, cancel, sendButton])
        for group in [controls, paths, choices, fileActions, title] {
            group.spacing = 4
            for case let button as NSButton in group.arrangedSubviews { button.controlSize = .small }
        }
        selection.placeholderString = "Hunks or whole files, e.g. 1 3 F2"
        selection.setAccessibilityLabel("Hunks or file IDs to check")
        // Keep the draft and its actions visible even when the options above
        // the composer are taller than the sidebar.
        let stack = NSStackView(views: [title, logView.stack, logView.recall, folder, providerRow, modelRow, scope, conversation, agentOptions, paths, attached, choices, file, fileActions, copilotSetup, attachText, refreshGit])
        reviewControls = [agentOptions, paths, attached, choices, file, fileActions]
        composer.translatesAutoresizingMaskIntoConstraints = false
        chatView.addSubview(composer)
        chatView.addSubview(activity)
        status.translatesAutoresizingMaskIntoConstraints = false
        chatView.addSubview(status)
        activity.onPreview = { [weak self] entry, current in self?.inspectActivity(entry, current: current) }
        activity.onDismiss = { [weak self] in self?.inspection.dismiss() }
        activity.onDecision = { [weak self] in self?.decideCheck($0) }
        activity.onActionsChanged = { [weak self] in
            guard let self, exchange != nil else { return }
            sendButton.isHidden = activity.showingActions || (review.active && review.isHidden)
            sizeComposer()
        }
        let jump: (UUID, ChatActivity.Location) -> Void = { [weak self] id, location in
            guard let self, active(), let item = activity.model.entries.first(where: { $0.id == id }),
                  item.locations.contains(location) else { return }
            inspectActivity(item, current: false, location: location)
        }
        activity.check.text.onJump = jump
        inspection.source.onJump = jump
        inspection.onDismiss = { [weak self] in
            guard let self else { return }
            activity.previewID = nil
            if review.active {
                review.isHidden = false
                sendButton.isHidden = activity.showingActions
            }
            if activity.expanded { view.window?.makeFirstResponder(activity.list) }
        }
        review.onChange = { [weak self] ready in
            guard let self else { return }
            sendButton.isEnabled = ready
            if retryingCheck {
                if ready { activity.offer([.check], note: "Check only the accepted changes.") }
                else { activity.resetOffer() }
            }
        }
        let footer = NSStackView(views: [review, selection, controls])
        chatView.addSubview(footer)
        for column in [stack, footer] {
            column.orientation = .vertical
            column.alignment = .leading
            column.spacing = 5
            column.translatesAutoresizingMaskIntoConstraints = false
            for child in column.arrangedSubviews {
                child.widthAnchor.constraint(equalTo: column.widthAnchor, constant: -24).isActive = true
            }
        }
        stack.edgeInsets = NSEdgeInsets(top: 8, left: 12, bottom: 5, right: 12)
        footer.edgeInsets = NSEdgeInsets(top: 5, left: 12, bottom: 8, right: 12)
        chatScroll.documentView = stack
        let clip = chatScroll.contentView
        let fit = stack.heightAnchor.constraint(equalTo: clip.heightAnchor)
        fit.priority = .defaultLow
        NSLayoutConstraint.activate([
            chatScroll.topAnchor.constraint(equalTo: chatView.topAnchor),
            chatScroll.leadingAnchor.constraint(equalTo: chatView.leadingAnchor),
            chatScroll.trailingAnchor.constraint(equalTo: chatView.trailingAnchor),
            chatScroll.bottomAnchor.constraint(equalTo: activity.topAnchor),
            activity.leadingAnchor.constraint(equalTo: composer.leadingAnchor),
            activity.trailingAnchor.constraint(equalTo: composer.trailingAnchor),
            activity.bottomAnchor.constraint(equalTo: status.topAnchor),
            status.leadingAnchor.constraint(equalTo: composer.leadingAnchor),
            status.trailingAnchor.constraint(equalTo: composer.trailingAnchor),
            status.bottomAnchor.constraint(equalTo: composer.topAnchor, constant: -5),
            inspector.leadingAnchor.constraint(equalTo: composer.leadingAnchor),
            inspector.trailingAnchor.constraint(equalTo: composer.trailingAnchor),
            inspector.topAnchor.constraint(equalTo: chatScroll.topAnchor, constant: 6),
            inspector.bottomAnchor.constraint(equalTo: chatScroll.bottomAnchor, constant: -4),
            composer.leadingAnchor.constraint(equalTo: chatView.leadingAnchor, constant: 12),
            composer.trailingAnchor.constraint(equalTo: chatView.trailingAnchor, constant: -12),
            composer.bottomAnchor.constraint(equalTo: footer.topAnchor),
            footer.leadingAnchor.constraint(equalTo: chatView.leadingAnchor),
            footer.trailingAnchor.constraint(equalTo: chatView.trailingAnchor),
            footer.bottomAnchor.constraint(equalTo: chatView.bottomAnchor),
            stack.topAnchor.constraint(equalTo: clip.topAnchor),
            stack.leadingAnchor.constraint(equalTo: clip.leadingAnchor),
            stack.widthAnchor.constraint(equalTo: clip.widthAnchor),
            stack.heightAnchor.constraint(greaterThanOrEqualTo: clip.heightAnchor),
            conversation.heightAnchor.constraint(greaterThanOrEqualToConstant: 100),
            fit,
        ])
        referenceButton.isEnabled = false
        scope.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        scope.textColor = .secondaryLabelColor
        scope.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        settingsRows = [folder, providerRow, modelRow, scope]
        showSetup(true)
        fileChoices = choices
        showFiles(!path.isEmpty)
        idle()
    }

    @objc func openRules() {
        guard exchange == nil else { status.stringValue = "Finish or stop the current request to open Rules."; return }
        if rules.view.isHidden { rules.open() }
        else { focus() }
    }
    @objc private func toggleLog() {
        logView.show()
        updateAction()
    }

    @objc private func toggleSetup() {
        showSetup(heading.isHidden)
    }

    private func showSetup(_ visible: Bool) {
        let expanded = visible || selectedModel == nil
        heading.isHidden = !expanded
        setup.isHidden = selectedModel == nil
        let name = [mode.titleOfSelectedItem, providerLabel, selectedModel].compactMap { $0 }.joined(separator: " · ")
        setup.title = expanded ? "Done" : "⌄  " + name
        updateScope()
        for row in settingsRows { row.isHidden = !expanded }
    }

    private func updateScope() {
        let files = file.stringValue.split(separator: ",").filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        var summary = [mode.titleOfSelectedItem == "Plan" ? "Offline plan" : providerLabel]
        if !files.isEmpty {
            summary.append("\(files.count) file" + (files.count == 1 ? "" : "s"))
            summary.append(source.state == .on ? "committed source" : "rules only")
        }
        if project.state == .on { summary.append("Committed excerpts") }
        if !excerpts.isEmpty {
            let count = excerpts.count
            summary.append("\(count) snapshot" + (count == 1 ? "" : "s") + " (may include unsaved text)")
        }
        if logView.recall.state == .on { summary.append("History") }
        if !payload.isEmpty { summary.append(exchange == nil ? "Previous request" : "Request prepared") }
        let label = summary.joined(separator: " · ")
        if scope.stringValue != label { scope.stringValue = label }
        setup.setAccessibilityHelp(label)
        setup.toolTip = [selectedModel, label, root].compactMap { $0 }.joined(separator: "\n")
    }

    private var fileChoices = NSStackView()

    private var canSendDirectly: Bool {
        mode.indexOfSelectedItem == 0 && handoff == nil
    }

    // Only attachment-free questions belong in automatic conversation history.
    private var plain: Bool {
        canSendDirectly && ruleReference == nil && logView.recall.state == .off && excerpts.isEmpty && file.stringValue.isEmpty && source.state == .off
    }

    /// Zoom changes presentation only. In particular, do not replay a request or
    /// rebuild the conversation from history, which omits in-flight turns.
    func restyle(_ look: EditorTheme) {
        let oldScale = theme.scale
        theme = look
        let scale = look.scale
        guard scale != oldScale else { return }
        let restoreReadingLine = captureReadingLine()
        let body = NSFont.systemFont(ofSize: 13 * scale)
        for item in [mode, model, provider, project, file, matches, fileActions, attached, agentOptions] as [NSView] {
            controlZoom.apply(scale, to: item)
        }
        logView.restyle(scale)
        rules.restyle(scale)
        inspection.restyle(look)
        writing.restyle(look)
        prompt.font = body
        composer.contentViewMargins = NSSize(width: 0, height: composerInset - composer.borderWidth)
        placeholder.font = body
        welcome.font = .systemFont(ofSize: 13 * scale, weight: .medium)
        details.font = .monospacedSystemFont(ofSize: 11 * scale, weight: .regular)
        status.font = .systemFont(ofSize: 12 * scale)
        heading.font = .boldSystemFont(ofSize: 14 * scale)
        folder.font = .systemFont(ofSize: 11 * scale)
        hint.font = folder.font
        scope.font = .systemFont(ofSize: NSFont.smallSystemFontSize * scale)

        if let storage = transcript.textStorage, storage.length > 0 {
            ControlZoom.resizeFonts(in: storage, from: oldScale, to: scale)
        } else {
            transcript.font = body
        }
        transcript.typingAttributes[.font] = body
        if let previousText {
            // A workspace task restores the previous conversation on completion.
            let saved = NSMutableAttributedString(attributedString: previousText)
            ControlZoom.resizeFonts(in: saved, from: oldScale, to: scale)
            self.previousText = saved
        }
        activity.restyle(look)
        review.restyle(look)
        composerResized()
        // Resolve the frame of the enclosing split and the controls above the
        // transcript before restoring the line. A later resize moves the clip.
        if let window = view.window {
            window.layoutIfNeeded()
        } else {
            view.layoutSubtreeIfNeeded()
        }
        restoreReadingLine()
    }

    /// A pixel offset drifts to a different paragraph when the transcript reflows.
    /// Anchor the first visible character and keep its offset within the line.
    private func captureReadingLine() -> () -> Void {
        guard let position = readingPosition,
              let layout = transcript.layoutManager, let container = transcript.textContainer,
              layout.numberOfGlyphs > 0 else { return { self.jumpToLatest() } }
        let origin = transcript.textContainerOrigin
        let point = NSPoint(x: 0, y: max(0, position.y - origin.y))
        let glyph = layout.glyphIndex(for: point, in: container)
        guard glyph < layout.numberOfGlyphs else { return { self.restorePosition(position) } }
        let index = layout.characterIndexForGlyph(at: glyph)
        let line = layout.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
        let fraction = (position.y - origin.y - line.minY) / max(1, line.height)
        return {
            layout.ensureLayout(for: container)
            let start = layout.glyphIndexForCharacter(at: index)
            let rect = layout.lineFragmentRect(forGlyphAt: start, effectiveRange: nil)
            let y = self.transcript.textContainerOrigin.y + rect.minY + fraction * rect.height
            self.restorePosition(NSPoint(x: position.x, y: y))
        }
    }

    // Keep the action alongside the provider when it fits. Move just
    // that button to the model row without rebuilding either picker.
    private func fitModelControls() {
        let room = chatView.bounds.width - 24
        guard room > 0, let current = reload.superview as? NSStackView else { return }
        let required = [mode, provider, reload].reduce(CGFloat(12)) { $0 + $1.intrinsicContentSize.width }
        let destination = required <= room ? providerRow : modelRow
        if current != destination {
            current.removeArrangedSubview(reload)
            reload.removeFromSuperview()
            destination.addArrangedSubview(reload)
        }
    }

    @objc private func composerResized() {
        fitModelControls()
        activity.compact = chatView.bounds.height < 490
        sizeComposer()
        if prompt.window?.firstResponder === prompt {
            prompt.scrollRangeToVisible(prompt.selectedRange())
        }
    }

    private func sizeComposer() {
        composer.isHidden = review.active || activity.showingActions || taskGoal != nil
        if composer.isHidden {
            composer.height = 0
            return
        }
        guard let layout = prompt.layoutManager, let container = prompt.textContainer, let font = prompt.font else { return }
        let line = layout.defaultLineHeight(for: font)
        layout.ensureLayout(for: container)
        // Let a draft take up to a third of the sidebar in whole lines.
        // Include the empty line at the caret after Shift-Return.
        let padding = 2 * composerInset
        let available = floor((chatView.bounds.height / 3 - padding) / line)
        let limit = min(10, max(3, available)) * line
        let used = max(layout.usedRect(for: container).maxY, layout.extraLineFragmentRect.maxY)
        let height = ceil(min(limit, max(3 * line, used)) + padding)
        composer.height = height
    }

    @objc private func updateAction() {
        updateScope()
        sizeComposer()
        logView.recall.isHidden = !canSendDirectly || readOnlyChat || (logView.stack.isHidden && logView.recall.state == .off)
        prompt.isEditable = exchange == nil && !readOnlyChat
        placeholder.isHidden = !prompt.string.isEmpty || !prompt.isEditable
        primary.isEnabled = exchange == nil
        previewButton.isEnabled = !readOnlyChat
        addCode.isHidden = mode.indexOfSelectedItem != 0 || handoff != nil
        addCode.isEnabled = exchange == nil && !readOnlyChat
        for case let button as NSButton in attached.arrangedSubviews { button.isEnabled = exchange == nil }
        agentOptions.configure(visible: workspaceTask && exchange == nil, enabled: exchange == nil && !readOnlyChat)
        let keyboardHelp = workspaceTask ? "Agent task. Return to review the request, Shift Return for a new line." :
            "Message Drift. Return to send, Shift Return for a new line."
        if prompt.accessibilityLabel() != keyboardHelp { prompt.setAccessibilityLabel(keyboardHelp) }
        hint.isHidden = workspaceTask || review.active || exchange != nil
        primary.title = readOnlyChat ? "Restore Chat" : workspaceTask ? "Review request" : canSendDirectly ? "Send" : mode.indexOfSelectedItem == 1 ? "Plan" : "Review"
        previewButton.isHidden = !canSendDirectly || exchange != nil
        retry.isHidden = readOnlyChat || lastQuestion.isEmpty || !prompt.string.isEmpty || exchange != nil
        copyReply.isHidden = lastReply.isEmpty
        files.isHidden = workspaceTask && exchange != nil
        project.isHidden = files.isHidden
        files.title = file.isHidden ? "+ Files" : file.stringValue.isEmpty ? "Done" : "Remove files"
        welcome.isHidden = !transcript.string.isEmpty || transcript.isEditable
    }

    private func busy(_ running: Bool) {
        if running {
            missingFile = nil
            copilotSetup.isHidden = true
        }
        refreshGit.isEnabled = !running
        ruleButton.isEnabled = !running
        logView.busy(running)
        for field: NSControl in [file, provider, mode, reload, source, files, project] { field.isEnabled = !running }
        fileChoices.isHidden = running || file.isHidden
        mode.isEnabled = !running && excerpts.isEmpty
        prompt.isEditable = !running
        model.isEnabled = !running && model.numberOfItems > 1
        primary.isHidden = running
        cancel.isHidden = !running
        cancel.isEnabled = true
        sendButton.isHidden = !running
        updateAction()
    }

    @objc private func refreshRepository() {
        guard active(), exchange == nil else { return }
        let run = ChatExchange()
        exchange = run
        busy(true)
        status.stringValue = "Checking the current folder…"
        do {
            try run.start(helper: helper, root: root, draft: ["repository_status": true]) { [weak self, weak run] reply in
                guard let self, let run, self.exchange === run, self.active() else { return }
                self.receive(reply)
            }
        } catch {
            idle()
            status.stringValue = "Couldn’t start the chat helper."
        }
    }

    private func idle() {
        activity.finish(.failed, "Task interrupted")
        closeInspector()
        if let taskGoal { prompt.string = taskGoal }
        taskGoal = nil
        retryingCheck = false
        writing.clear()
        endReview()
        taskAction = nil
        taskPaths = []
        if let previousText { transcript.textStorage?.setAttributedString(previousText) }
        previousText = nil
        exchange = nil
        direct = false
        if let pending { prompt.string = pending }
        pending = nil
        answer = ""
        buffers = nil
        selection.isHidden = true
        selection.stringValue = ""
        transcript.isEditable = false
        sendButton.title = "Send"
        sendButton.isEnabled = false
        busy(false)
    }

    private static let driftColor = NSColor(name: nil) { appearance in
        if appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua {
            return NSColor(srgbRed: 1, green: 0xab / 255, blue: 0x64 / 255, alpha: 1)
        }
        return NSColor(srgbRed: 0xa3 / 255, green: 0x46 / 255, blue: 0, alpha: 1)
    }

    private static let userColor = NSColor(name: nil) { appearance in
        if appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua {
            return NSColor(srgbRed: 0xc6 / 255, green: 0xa0 / 255, blue: 1, alpha: 1)
        }
        return NSColor(srgbRed: 0x71 / 255, green: 0x26 / 255, blue: 0xb5 / 255, alpha: 1)
    }

    // Follow the tail within one line. Preserve the reading position across
    // both raw deltas and replacements of the current Markdown reply.
    private var readingPosition: NSPoint? {
        guard let clip = transcript.enclosingScrollView?.contentView,
              transcript.frame.height - clip.bounds.maxY > 20 else { return nil }
        return clip.bounds.origin
    }

    @objc private func updateLatest() {
        latest.isHidden = readingPosition == nil
    }

    @objc private func jumpToLatest() {
        transcript.scrollToEndOfDocument(nil)
        updateLatest()
    }

    private func restorePosition(_ position: NSPoint?) {
        if let position {
            // Settle pending glyph metrics before restoring the clip origin.
            if let container = transcript.textContainer { transcript.layoutManager?.ensureLayout(for: container) }
            transcript.enclosingScrollView?.contentView.scroll(to: position)
            updateLatest()
        } else {
            jumpToLatest()
        }
    }

    private func append(_ text: String, headingColor: NSColor? = nil, user: Bool = false) {
        let heading = headingColor != nil
        welcome.isHidden = true
        let style = NSMutableParagraphStyle()
        style.lineSpacing = 1
        style.paragraphSpacingBefore = heading ? 6 : 0
        style.alignment = .left
        var attributes: [NSAttributedString.Key: Any] = [
            .foregroundColor: headingColor ?? NSColor.textColor,
            .font: NSFont.systemFont(ofSize: (heading ? 12 : 13) * theme.scale, weight: heading ? .semibold : .regular),
            .paragraphStyle: style
        ]
        if user && !heading { attributes[ChatTranscript.question] = true }
        let position = pending != nil && !user ? readingPosition : nil
        let message = NSMutableAttributedString(string: text, attributes: attributes)
        if user && !heading {
            // Room for the bubble's padding, inside its first and last lines.
            let string = text as NSString
            let first = string.paragraphRange(for: NSRange(location: 0, length: 0))
            let last = string.paragraphRange(for: NSRange(location: max(0, string.length - 1), length: 0))
            for paragraph in [first, last] {
                let spaced = NSMutableParagraphStyle()
                spaced.setParagraphStyle(style)
                if paragraph.location == first.location { spaced.paragraphSpacingBefore = 6 }
                if paragraph.location == last.location { spaced.paragraphSpacing = 6 }
                message.addAttribute(.paragraphStyle, value: spaced, range: paragraph)
            }
        }
        transcript.textStorage?.append(message)
        restorePosition(position)
    }

    @objc private func toggleProject() {
        history = ChatHistory()
        reviewedProjectID = nil
        project.toolTip = Self.projectHelp
        status.stringValue = project.state == .on
            ? "Choose Preview, then View request to inspect committed excerpts."
            : "Automatic excerpts off. Explicit attachments still apply."
        updateAction()
    }

    private func showFiles(_ visible: Bool) {
        missingFile = nil
        file.isHidden = !visible
        fileActions.isHidden = !visible
        fileChoices.isHidden = !visible
        updateAction()
    }

    @objc private func toggleFiles() {
        if !file.isHidden {
            referenceButton.isEnabled = false
            file.stringValue = ""
            source.state = .off
            matches.isHidden = true
            status.stringValue = "Whole files removed."
        } else if file.stringValue.isEmpty && mode.indexOfSelectedItem == 0 && handoff == nil {
            source.state = .on
            fileChanged()
        }
        showFiles(file.isHidden)
    }

    @objc private func fileChanged() {
        missingFile = nil
        referenceButton.isEnabled = false
        updateAction()
        guard mode.indexOfSelectedItem == 0 else { return }
        status.stringValue = source.state == .on
            ? "Send includes committed contents. Use + Selection for unsaved text."
            : "File rules and findings only. Selected excerpts are separate."
    }

    func prepareFromEditor(edit: Bool) {
        guard active(), exchange == nil, prompt.isEditable, handoff == nil, !readOnlyChat else {
            status.stringValue = "Finish the current review before changing context."
            return
        }
        mode.selectItem(at: edit ? 2 : 0)
        modeChanged()
        if edit { addCurrent() } else { addSelection() }
        focus()
    }

    @objc func addSelection() {
        guard active(), exchange == nil else { return }
        let batch = selectedCode()
        guard !batch.isEmpty else {
            status.stringValue = "Highlight code in a project tab, then choose + Selection."
            return
        }
        attachExcerpts(batch)
    }

    @objc private func attachEditorText() {
        guard active(), exchange == nil, canSendDirectly, source.state == .on,
              let path = missingFile, fileNames.contains(path) else { return }
        guard currentFile() == path else {
            status.stringValue = "Open \(path) in the editor first."
            return
        }
        guard let excerpt = editorText(path) else {
            status.stringValue = "Couldn't attach \(path). Choose up to 64 KiB of text with + Selection."
            return
        }
        attachExcerpts([excerpt])
    }

    private func attachExcerpts(_ batch: [ChatExcerpt]) {
        let combined = excerpts + batch.filter { !excerpts.contains($0) }
        guard combined.count <= 8, combined.reduce(0, { $0 + $1.text.utf8.count }) <= 65536 else {
            status.stringValue = "Choose at most eight ranges totaling 64 KiB."
            return
        }
        // Only replace the failed path once its replacement fits the selection budget.
        if let path = missingFile, batch.contains(where: { $0.path == path }) {
            let remaining = fileNames.filter { $0 != path }
            file.stringValue = remaining.joined(separator: ", ")
            if remaining.isEmpty { source.state = .off }
            showFiles(!remaining.isEmpty)
            fileChanged()
        }
        excerpts = combined
        displayExcerpts()
        status.stringValue = "Send includes selected text, even unsaved changes."
        focus()
    }

    private func displayExcerpts() {
        for child in attached.arrangedSubviews { child.removeFromSuperview() }
        for (index, excerpt) in excerpts.enumerated() {
            let remove = NSButton(title: "×  " + excerpt.label, target: self, action: #selector(removeExcerpt(_:)))
            remove.toolTip = "Remove \(excerpt.label)"
            remove.tag = index
            remove.controlSize = .small
            remove.cell?.lineBreakMode = .byTruncatingMiddle
            remove.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            attached.addArrangedSubview(remove)
            remove.widthAnchor.constraint(lessThanOrEqualTo: attached.widthAnchor).isActive = true
        }
        attached.isHidden = excerpts.isEmpty
        mode.isEnabled = exchange == nil && excerpts.isEmpty
        updateAction()
    }

    @objc private func removeExcerpt(_ sender: NSButton) {
        guard exchange == nil, excerpts.indices.contains(sender.tag) else { return }
        excerpts.remove(at: sender.tag)
        displayExcerpts()
        status.stringValue = "Selection removed."
    }

    private var fileNames: [String] {
        file.stringValue.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }
    }

    func attach(_ path: String) {
        var list = fileNames
        guard !path.isEmpty, !path.contains(","), path == path.trimmingCharacters(in: .whitespacesAndNewlines),
              path.rangeOfCharacter(from: .controlCharacters) == nil, list.count < 8, !list.contains(path) else {
            status.stringValue = "Choose up to eight distinct tracked paths without commas."
            return
        }
        if file.isHidden { toggleFiles() }
        list.append(path)
        file.stringValue = list.joined(separator: ", ")
        fileChanged()
    }

    @objc private func addCurrent() {
        guard let path = currentFile() else { status.stringValue = "Open a file in this project first."; return }
        attach(path)
    }

    @objc private func chooseMatch() {
        if matches.indexOfSelectedItem > 0, let path = matches.titleOfSelectedItem { attach(path) }
    }

    @objc private func suggestFiles() {
        guard exchange == nil, active() else { return }
        let run = ChatExchange()
        exchange = run
        busy(true)
        status.stringValue = "Finding related filenames locally…"
        do {
            try run.start(helper: helper, root: root, draft: ["suggest": prompt.string]) { [weak self, weak run] value in
                guard let self, let run, self.exchange === run else { return }
                guard self.active() else { self.clear(); return }
                self.idle()
                let paths = value["suggestions"] as? [String] ?? []
                self.matches.removeAllItems()
                self.matches.addItems(withTitles: ["Matches"] + paths)
                self.matches.isHidden = paths.isEmpty
                self.status.stringValue = value["error"] as? String ?? (paths.isEmpty
                    ? "No matches. Try a filename in your question." : "Choose a file from Matches to attach it.")
            }
        } catch {
            idle()
            status.stringValue = "The chat helper is unavailable."
        }
    }

    func setModels(_ ids: [String]) {
        copilotSetup.isHidden = true
        let previous = selectedModel
        model.removeAllItems()
        model.addItem(withTitle: "Select model")
        model.addItems(withTitles: ids)
        if let previous, ids.contains(previous) { model.selectItem(withTitle: previous) }
        if previous != selectedModel { forget() }
        if selectedModel == nil { showSetup(true) }
        model.isEnabled = !ids.isEmpty
        reload.title = ids.isEmpty ? "Load Models" : "Refresh"
        fitModelControls()
    }

    func controlTextDidChange(_ notification: Notification) {
        if notification.object as? NSTextField === file { fileChanged(); return }
        updateAction()
    }

    @objc private func copilotSignedIn() {
        guard destination == .copilot, !copilotSetup.isHidden, view.window?.isVisible == true else { return }
        loadModels()
    }

    @objc func loadModels() {
        guard active(), exchange == nil else { return }
        let service = destination.rawValue
        var request: [String: Any] = ["list_models": service]
        if service == "local" { request["port"] = String(localPort) }
        let run = ChatExchange()
        exchange = run
        busy(true)
        status.stringValue = "Loading available models..."
        do {
            try run.start(helper: helper, root: root, draft: request) { [weak self, weak run] value in
                guard let self, let run, self.exchange === run else { return }
                guard self.active() else { self.clear(); return }
                self.idle()
                self.refreshGit.isHidden = value["repository"] == nil
                if let error = value["error"] as? String {
                    self.copilotSetup.isHidden = self.destination != .copilot || !self.refreshGit.isHidden
                    self.status.stringValue = self.selectedModel == nil ? error : "Refresh failed. \(error)"
                    return
                }
                guard let ids = value["models"] as? [String] else {
                    self.status.stringValue = "Couldn’t read the model list. Try loading it again."
                    return
                }
                self.setModels(ids)
                if ids.isEmpty {
                    self.copilotSetup.isHidden = self.destination != .copilot
                    self.status.stringValue = "No models available. Check the provider in Settings > AI."
                } else {
                    self.status.stringValue = self.selectedModel == nil ? "Choose a model to start chatting." : "Model list updated."
                }
            }
        } catch {
            idle()
            status.stringValue = "The chat helper is unavailable."
        }
    }

    @objc private func restoreTask() { beginTask(undo: true) }

    private func beginTask(undo: Bool) {
        guard active(), exchange == nil, !readOnlyChat else { return }
        let run = ChatExchange()
        exchange = run
        previousText = NSAttributedString(attributedString: transcript.attributedString())
        var task = agentOptions.selection.fields
        task["scope"] = agentOptions.scope.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        task["goal"] = prompt.string
        task["project_context"] = project.state == .on
        task["rollback"] = undo
        setRequest("")
        activity.start(theme: theme, detailed: true)
        task["activity"] = ["details":true,"actions":true]
        task["visual_review"] = true
        task["provider"] = destination.rawValue
        task["model"] = selectedModel ?? ""
        if destination == .local { task["port"] = String(localPort) }
        busy(true)
        status.stringValue = undo ? "Checking the latest checkpoint…" : ""
        do {
            try run.start(helper: helper, root: root, draft: ["workspace":task]) { [weak self, weak run] message in
                guard let self, let run, self.exchange === run else { return }
                guard self.active() else { self.clear(); return }
                self.receive(message)
            }
            if !undo {
                taskGoal = prompt.string
                showQuestion(prompt.string, references: "Agent")
                prompt.string = ""
                updateAction()
            }
        } catch {
            idle()
            status.stringValue = "Could not start Agent."
        }
    }

    private func decideCheck(_ choice: ChatActivityView.Decision) {
        guard active(), sendButton.isEnabled else { return }
        switch choice {
        case .fix:
            guard taskAction == "send" || taskAction == "repair" else { return }
        case .rerun:
            guard taskAction == "send" || taskAction == "repair" || taskAction == "rerun" else { return }
            taskAction = "rerun"
        case .check:
            guard taskAction == "check" || (taskAction == nil && review.active && !review.locked && !review.approval.isEmpty) else { return }
        case .run:
            guard taskAction == "run" else { return }
        }
        inspection.dismiss()
        send()
    }

    private func inspectActivity(_ entry: ChatActivity.Entry, current: Bool, location: ChatActivity.Location? = nil) {
        guard let grid = writing.grid, view.window != nil else { return }
        // A row in the current proposal navigates the real review. Older
        // snapshots never leave controls for a different file on screen.
        if current, let files = review.files.review?.files,
           let index = files.firstIndex(where: { $0.path == entry.files.first }) {
            inspection.dismiss()
            review.files.choose(index)
            view.window?.makeFirstResponder(review.diff)
            return
        }
        inspection.show(entry, over: grid, theme: theme, session: session, location: location)
        activity.previewID = entry.id
        if review.active {
            review.isHidden = true
            sendButton.isHidden = true
        }
    }

    private func endReview() {
        guard review.active else { return }
        inspection.dismiss()
        review.clear()
        proposalStart = nil
        for control in suspendedControls { control.isHidden = false }
        suspendedControls = []
        composer.isHidden = false
        hint.isHidden = workspaceTask || exchange != nil
        sizeComposer()
    }

    private func beginReview(_ value: [String: Any]) {
        inspection.dismiss()
        guard let parts = value["patches"] as? [[String: Any]], let model = ChatReview(parts) else {
            stop(nil)
            status.stringValue = "Could not review these changes. Nothing applied."
            return
        }
        endReview()
        if value["review"] != nil {
            if !prompt.string.isEmpty { showQuestion(prompt.string, references: mode.titleOfSelectedItem ?? "") }
            proposalStart = transcript.textStorage?.length
            append("\nDrift  ·  Proposed changes\n", headingColor: Self.driftColor)
            // A short plain text copy remains available for selection and
            // assistive technologies. The patch view owns the decisions.
            for file in model.files {
                append("\(file.label)   +\(file.added)  −\(file.removed)\n", headingColor: .secondaryLabelColor)
                if model.files.count == 1 && file.added + file.removed <= 8 {
                    for row in file.sheet.rows where row.kind == .added || row.kind == .removed {
                        let sign = row.kind == .added ? "+" : "-"
                        append("\(sign) \(row.text.prefix(120))\n")
                    }
                }
            }
        }
        writing.clear()
        suspendedControls = reviewControls.filter { !$0.isHidden }
        for control in suspendedControls { control.isHidden = true }
        selection.isHidden = true
        sendButton.title = "Check"
        referenceButton.isEnabled = false
        hint.isHidden = true
        composer.isHidden = true
        activity.proposal(model, locked: false)
        activity.waiting("Review changes")
        status.stringValue = "Only accepted changes will be checked. Stop discards the proposal."
        review.start(model, theme: theme) { [weak self] sheet in
            guard let session = self?.session else { return sheet }
            var result = sheet
            result.color { text in
                text.utf16.count > 400_000 ? [] : ((try? session.syntaxRoles(of: text, like: sheet.path)) ?? [])
            }
            return result
        }
        sizeComposer()
        if view.superview != nil {
            review.attach(to: writing.grid)
            if let focus = view.window?.firstResponder as? NSView, focus.isDescendant(of: view) {
                view.window?.makeFirstResponder(review.files)
            }
        }
    }

    private func taskPage(_ action: String, _ text: String, _ message: [String: Any]) {
        refreshGit.isHidden = true
        let title = message["title"] as? String ?? "Agent"
        if action == "working" {
            sendButton.isEnabled = false
            if activity.isHidden { activity.start(theme: theme, detailed: true) }
            // Structured model events already track streaming. A legacy
            // progress frame can update the headline but never the chat.
            if message["progress"] as? Bool != true || activity.model.entries.isEmpty {
                activity.resume(title)
            }
            return
        }
        closeInspector()
        status.stringValue = title
        if action == "select" {
            taskAction = nil
            taskPaths = []
            append("\nDrift  ·  Plan\n", headingColor: Self.driftColor)
            append(text + "\n")
            beginReview(message)
            return
        }
        if action == "done" {
            let failed = activity.model.hasFailure || message["unresolved"] as? Bool == true
            activity.finish(failed ? .failed : .done, failed ? "Checks unresolved" : title)
            let affected = taskPaths
            let goal = taskGoal ?? prompt.string
            idle()
            if title != "Task undone" { showQuestion(goal, references: "Agent") }
            append("Drift  ·  " + title + "\n", headingColor: Self.driftColor)
            append(text + "\n")
            if title == "Saved to disk" || title == "Task undone" {
                didApply()
                openResult(affected, title)
            }
            if title == "Saved to disk" || title == "Agent summary" { prompt.string = "" }
            updateAction()
            return
        }
        welcome.isHidden = true
        taskAction = action
        taskPaths = message["paths"] as? [String] ?? []
        switch action {
        case "send":
            endReview()
            setRequest(message["details"] as? String ?? "")
            let step = (message["turn"] as? Int).map { " · Step \($0) of 6" } ?? ""
            let revision = (message["repair_attempt"] as? Int ?? 0) > 0
            activity.waiting((revision ? "Approve revision" : "Ready to send") + step)
            status.stringValue = sharingQuestion(message)
        case "rerun":
            activity.waiting("Review failed check")
        case "check", "run", "apply":
            if action == "check" { activity.waiting("Approve Drift rules") }
            if action == "run" { activity.waiting("Approve project command") }
            if action == "apply" { activity.readyToApply() }
            if review.locked {
                // The locked review shows the accepted diff and Activity
                // holds the output. Keep the decision next to its button.
                status.stringValue = AgentOptions.approvalNotice(action) ?? title
            } else {
                transcript.string = text
            }
        default:
            // Recovery has no visual diff. Keep its path list and warnings.
            activity.waiting("Review recovery")
            transcript.string = text
            transcript.scrollToBeginningOfDocument(nil)
        }
        sendButton.title = AgentOptions.decisionTitle(action, message: message)
        sendButton.isEnabled = true
        if action == "send", message["rerun"] as? Bool == true {
            retryingCheck = true
            status.stringValue = "Fix shares edits, check output and project context with \(providerLabel). Rerun skips the model."
            activity.offer([.fix, .rerun])
        } else if action == "rerun" {
            retryingCheck = true
            activity.offer([.rerun], note: "Recheck the same accepted changes.")
        } else if retryingCheck && action == "run" {
            activity.offer([.run(sendButton.title)])
        } else if retryingCheck && action == "check" {
            activity.offer([.check])
        }
    }

    @objc func submit() {
        if readOnlyChat, let chatID {
            manage(["action":"restore", "id":chatID])
            return
        }
        begin(directly: true)
    }
    @objc func preview() { begin(directly: false) }

    private func begin(directly: Bool) {
        guard exchange == nil, !readOnlyChat else { return }
        guard !prompt.string.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            status.stringValue = "Type a message to get started."
            return
        }
        guard active() else { status.stringValue = "Workspace changed. Reopen Ask Drift."; return }
        guard mode.titleOfSelectedItem == "Plan" || selectedModel != nil else {
            status.stringValue = model.isEnabled ? "Select a model to start chatting." : "Load models and choose one to start chatting."
            return
        }
        if workspaceTask { beginTask(undo: false); return }
        if mode.titleOfSelectedItem == "Edit" || mode.titleOfSelectedItem == "Agent" {
            guard let session, let snapshot = try? ChatBuffers(session: session, root: root, paths: file.stringValue) else {
                status.stringValue = "Open clean, distinct UTF-8 files and preview again."
                return
            }
            buffers = snapshot
        }
        let service = destination.rawValue
        let run = ChatExchange()
        exchange = run
        setRequest("")
        activity.start(theme: theme, detailed: !canSendDirectly)
        var draft: [String: Any] = [
            "activity": ["details":true,"actions":true],
            "provider": service,
            "mode": mode.titleOfSelectedItem?.lowercased() ?? "ask", "model": selectedModel ?? "", "path": file.stringValue,
            "project_context": project.state == .on,
            "include_source": source.state == .on, "prompt": prompt.string, "live": true
        ]
        if service == "local" { draft["port"] = String(localPort) }
        if mode.titleOfSelectedItem == "Plan" {
            handoff = nil
        } else if let handoff {
            draft["handoff"] = handoff
        }
        logView.stack.isHidden = true
        if canSendDirectly {
            draft["history"] = history.turns
            draft["save_chat"] = true
            draft["chat_id"] = chatID
            draft["search_history"] = logView.recall.state == .on
        }
        if !excerpts.isEmpty { draft["selections"] = excerpts.map(\.fields) }
        direct = directly && canSendDirectly
        status.stringValue = ""
        busy(true)
        do {
            try run.start(helper: helper, root: root, draft: draft) { [weak self, weak run] value in
                guard let self, let run, self.exchange === run else { return }
                guard self.active() else { self.clear(); return }
                self.receive(value)
            }
        } catch {
            status.stringValue = "The chat helper is unavailable."
            idle()
        }
    }

    func receive(_ value: [String: Any]) {
        if let step = value["activity"] as? [String: Any] {
            activity.receive(step, theme: theme, detail: value["activity_detail"] as? String,
                             locations: value["activity_locations"] as? [[String: Any]] ?? [])
            return
        }
        welcome.isHidden = true
        if let repository = value["repository"] as? String {
            refreshGit.isHidden = repository == "ready"
            if repository == "ready" {
                idle()
                status.stringValue = "Git is ready. Your chat and draft are unchanged."
                return
            }
        }
        if let failure = value["check_failed"] as? String {
            closeInspector()
            let repair = value["repair"] as? Bool == true
            retryingCheck = true
            activity.waiting("Review failed check")
            status.stringValue = "Drift rules failed. No changes applied."
            taskAction = repair ? "repair" : "rerun"
            sendButton.title = repair ? "Preview Fix" : "Rerun"
            sendButton.isEnabled = true
            if activity.model.entries.last?.isCheck != true { append("\n" + failure + "\n") }
            activity.offer(repair ? [.fix, .rerun] : [.rerun],
                           note: repair ? "Preview a fix request before sending." : "Recheck the same accepted changes.")
            return
        }
        if let frame = value["live"] as? [String: Any] {
            activity.preview(frame)
            if activity.model.entries.last?.kind == .draft {
                status.stringValue = "Draft only. Review changes before applying."
            }
            if view.superview != nil { writing.render(frame, theme: theme, session: session) }
        } else if let action = value["action"] as? String, let content = value["workspace"] as? String {
            taskPage(action, content, value)
        } else if let result = value["log"] as? [String: Any] {
            displayLog(result)
        } else if let review = value["review"] as? String {
            closeInspector()
            if value["patches"] != nil {
                beginReview(value)
                return
            }
            if mode.titleOfSelectedItem == "Agent" { append("\n" + review + "\n") }
            else { transcript.string = review }
            selection.stringValue = ""
            selection.isHidden = false
            selection.isEnabled = true
            if let focus = view.window?.firstResponder as? NSView, focus.isDescendant(of: view) {
                view.window?.makeFirstResponder(selection)
            }
            referenceButton.isEnabled = false
            sendButton.title = "Check"
            sendButton.isEnabled = true
            status.stringValue = "Enter file or hunk IDs to allow a local gate check. Stop rejects all."
        } else if let checked = value["checked"] as? String {
            closeInspector()
            activity.readyToApply()
            if let start = proposalStart, let text = transcript.textStorage, start <= text.length {
                text.deleteCharacters(in: NSRange(location: start, length: text.length - start))
                proposalStart = nil
                append("\nDrift  ·  Project checks passed\n", headingColor: Self.driftColor)
            }
            append(checked + "\n")
            sendButton.title = "Apply"
            sendButton.isEnabled = true
            status.stringValue = "Apply edits to the open tabs. Save separately or undo in each tab."
        } else if let edits = value["edits"] as? [[String: String]] {
            if let changed = try? buffers?.apply(edits) {
                activity.finish(.done, changed.count == 1 ? "Applied to one tab" : "Applied to \(changed.count) tabs")
                didApply()
                append("\nChanged buffers\n\(changed.joined(separator: "\n"))\n")
                status.stringValue = "Applied to \(changed.count) buffers. Review before saving."
            } else {
                activity.finish(.failed, "Nothing applied")
                status.stringValue = "Files changed or unavailable. Nothing applied."
            }
            idle()
        } else if let plan = value["plan"] as? String {
            activity.waiting("Review plan")
            transcript.string = plan
            transcript.isEditable = true
            sendButton.isEnabled = true
            sendButton.title = "Approve"
            status.stringValue = "Local plan. Edit the steps, then approve for review or stop to reject."
        } else if let text = value["handoff"] as? String {
            activity.finish(.done, "Plan approved")
            handoff = value
            transcript.string = text
            mode.selectItem(withTitle: "Ask")
            showSetup(false)
            prompt.string = "Review the approved plan."
            source.state = .off
            status.stringValue = "Plan approved locally. Preview again before sharing."
            idle()
        } else if let preview = value["preview"] as? String {
            endReview()
            selection.isHidden = true
            sendButton.title = "Send"
            ruleReference = value["rule_reference"] as? String
            projectReference = value["project_reference"] as? String
            projectID = value["project_id"] as? String
            project.toolTip = projectReference.map { "Last preview • " + $0 } ?? Self.projectHelp
            matchCount = value["matches"] as? Int ?? 0
            setRequest(preview)
            reference = value["reference"] as? String ?? ""
            location = "\(value["path"] as? String ?? "") @ \(value["revision"] as? String ?? "")"
            referenceButton.isEnabled = !(value["path"] as? String ?? "").isEmpty
            sendButton.isEnabled = true
            let sendNow = direct
            direct = false
            let paths = file.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            let needsReview = projectID != nil && projectID != reviewedProjectID
            if sendNow && canSendDirectly && !needsReview && value["confirm_rules"] as? Bool != true && value["path"] as? String == paths {
                send()
            } else {
                activity.waiting(activity.model.hasFailure ? "Approve revision" : "Ready to send")
                status.stringValue = sharingQuestion(value)
            }
        } else if let error = value["error"] as? String {
            activity.finish(.failed, activity.model.hasFailure ? "Check failed" : "Task failed", error: error)
            if pending != nil {
                append(replyStart == nil ? "No reply received" : "\nReply interrupted", headingColor: .controlAccentColor)
            }
            idle()
            if let path = value["missing_file"] as? String, canSendDirectly, source.state == .on,
               fileNames.contains(path) {
                missingFile = path
                status.stringValue = "Not sent. \(path) isn’t in the last commit. Attach its editor text, including unsaved changes, or remove the file."
            } else {
                status.stringValue = error
            }
        } else if let event = value["event"] as? [String: Any], let text = event["text"] as? String {
            answer += text
            if pending != nil && replyStart == nil {
                guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
                startReply(model: selectedModel ?? "")
                status.stringValue = "Receiving reply…"
            }
            // Reflow a bounded partial answer at most eight times a second.
            // The original provider text stays intact for copy and history.
            let now = ProcessInfo.processInfo.systemUptime
            if pending != nil && now - lastRender >= 0.125 && answer.utf8.count <= 32768 {
                renderReply()
                lastRender = now
            } else {
                append(text)
            }
        } else if value["event"] as? String == "done" {
            if let pending {
                guard replyStart != nil else {
                    activity.finish(.failed, "No reply")
                    status.stringValue = "The model returned no text. Try again or choose another model."
                    idle()
                    return
                }
                if plain && value["truncated"] as? Bool != true { history.remember(user: pending, assistant: answer) }
                renderReply(finished: true)
                lastReply = answer
                lastQuestion = pending
                self.pending = nil
                if let id = value["chat_id"] as? Int { chatID = id }
                logView.recall.state = .off
                excerpts.removeAll()
                displayExcerpts()
                prompt.string = ""
                handoff = nil
            }
            if value["truncated"] as? Bool == true { activity.finish(.stopped, "Reply interrupted") }
            else { activity.finish(.done, "Reply received") }
            let count = history.turns.count
            status.stringValue = count == 0 ? "Ready for your next question."
                : "Next Ask includes \(count) recent \(count == 1 ? "turn" : "turns")."
            if value["truncated"] as? Bool == true { status.stringValue = "Reply stopped at the limit. Paste the last lines to continue." }
            if value["unsaved"] as? Bool == true { status.stringValue = "Reply received but could not be saved. Copy it before leaving." }
            idle()
        }
    }

    @objc private func newChat() {
        guard active() else { clear(); return }
        // displayLog clears the old session once creation succeeds.
        stop(nil)
        status.stringValue = "Starting a new chat…"
        manage(["action": "new"])
    }

    private func manage(_ request: [String: Any]) {
        guard active(), exchange == nil else { return }
        let action = request["action"] as? String
        if action == "open" && request["id"] as? Int == chatID {
            logView.stack.isHidden = true
            updateAction()
            focus()
            return
        }
        if (action == "open" || (action == "archive" && request["id"] as? Int == chatID)),
           !prompt.string.isEmpty || !file.stringValue.isEmpty || !excerpts.isEmpty {
            let warning = NSAlert()
            warning.messageText = "Discard your unsent message and attachments?"
            warning.informativeText = "Switching chats clears this draft."
            warning.addButton(withTitle:"Keep Editing")
            warning.addButton(withTitle:"Discard Draft")
            guard warning.runModal() == .alertSecondButtonReturn else { focus(); return }
        }
        let run = ChatExchange()
        exchange = run
        busy(true)
        do {
            try run.start(helper: helper, root: root, draft: ["log": request]) { [weak self, weak run] value in
                guard let self, let run, self.exchange === run else { return }
                guard self.active() else { self.clear(); return }
                self.receive(value)
            }
        } catch {
            status.stringValue = "Chat history is unavailable."
            idle()
        }
    }

    private func displayLog(_ result: [String: Any]) {
        idle()
        let id = result["id"] as? Int
        if let rows = result["rows"] as? [[String: Any]] {
            if id != nil && id == chatID {
                if result["action"] as? String == "restore" {
                    readOnlyChat = false
                    logView.stack.isHidden = true
                    updateAction()
                    focus()
                }
                else { clear(); logView.stack.isHidden = false }
            }
            logView.display(rows, more: result["more"] as? Bool == true, current: chatID)
            status.stringValue = "Saved on this Mac. Archived chats can be deleted after 7 idle days."
            updateAction()
            return
        }
        guard let id else { return }
        clear()
        mode.selectItem(at: 0)
        chatID = id
        readOnlyChat = result["archived"] as? Bool == true
        replyLanguage = nil
        for turn in result["turns"] as? [[String: Any]] ?? [] {
            guard let user = turn["user"] as? String, let text = turn["assistant"] as? String,
                  let name = turn["model"] as? String else { continue }
            showQuestion(user, references: turn["references"] as? String ?? "")
            startReply(model: name)
            answer = text
            renderReply(finished: true)
            answer = ""
            lastQuestion = user
            lastReply = text
            if turn["truncated"] as? Bool == true {
                append("\nReply stopped at the limit. Paste the last lines to continue.\n")
            } else if turn["plain"] as? Bool == true, name == selectedModel,
               let service = turn["provider"] as? String, service == destination.rawValue,
               service != "local" || turn["port"] as? String == String(localPort) {
                history.remember(user: user, assistant: text)
            }
        }
        status.stringValue = readOnlyChat ? "Archived chat #\(id) is read-only. Choose Restore Chat to continue."
            : "Chat #\(id) • Saved on this Mac."
        showSetup(!heading.isHidden)
        updateAction()
        focus()
    }

    private func showQuestion(_ question: String, references: String) {
        append(transcript.string.isEmpty ? "You\n" : "\nYou\n", headingColor: Self.userColor, user: true)
        append((references.isEmpty ? "" : references + "\n") + question + "\n", user: true)
        replyStart = nil
    }

    private func startReply(model: String) {
        append("Drift  ·  \(model)\n", headingColor: Self.driftColor)
        replyStart = transcript.textStorage?.length ?? 0
    }

    @objc func send() {
        guard active(), sendButton.isEnabled else { clear(); return }
        sendButton.isEnabled = false
        closeInspector()
        if let taskAction {
            if retryingCheck { inspection.dismiss() }
            if ["apply", "restore"].contains(taskAction) {
                struct Disk: Encodable { let paths: [String]; let disk = true; let restoring: Bool }
                guard let session, (try? session.run(.editSnapshot, Disk(paths: taskPaths, restoring: taskAction == "restore"), as: [String].self)) != nil else {
                    stop(nil)
                    status.stringValue = "Resolve unsaved or external changes in the affected tabs before continuing."
                    return
                }
            }
            self.taskAction = nil
            sendButton.isEnabled = false
            if ["apply", "restore"].contains(taskAction) { cancel.isEnabled = false }
            if taskAction == "repair" || taskAction == "rerun" { setRequest("") }
            status.stringValue = ""
            let step = ["send":"Waiting for model", "repair":"Preparing revision", "rerun":"Rechecking changes",
                        "apply":"Writing files", "restore":"Restoring checkpoint", "check":"Checking changes",
                        "run":"Starting verification"][taskAction] ?? "Working"
            activity.resume(step, applying: taskAction == "apply" || taskAction == "restore")
            exchange?.taskDecision(taskAction)
            return
        }
        if sendButton.title == "Check" {
            if review.active {
                let approved = review.approval
                guard !review.locked, !approved.isEmpty else { return }
                if let proposal = review.files.review { activity.proposal(proposal, locked: true) }
                review.lock()
                status.stringValue = "Checking accepted changes against the latest commit…"
                activity.resume("Preparing checks")
                exchange?.approve(approved)
                return
            }
            // Read before it is turned off: that drops what is being typed.
            let chosen = selection.stringValue
            selection.isEnabled = false
            status.stringValue = "Checking selected edits against HEAD..."
            activity.resume("Preparing checks")
            exchange?.approve(chosen)
            return
        }
        if sendButton.title == "Apply" {
            status.stringValue = "Rechecking permissions and buffers..."
            activity.resume("Applying to tabs", applying: true)
            exchange?.apply()
            return
        }
        if transcript.isEditable {
            transcript.isEditable = false
            status.stringValue = "Checking the plan revision..."
            activity.resume("Verifying plan")
            exchange?.approve(transcript.string)
            return
        }
        status.stringValue = ""
        if mode.indexOfSelectedItem == 0 {
            pending = prompt.string
            var labels = excerpts.map(\.label)
            if !file.stringValue.isEmpty {
                let kind = source.state == .on ? "Committed" : "Rules only"
                labels.insert("\(kind) · \(file.stringValue)", at: 0)
            }
            if let projectReference {
                labels.append(projectReference)
                reviewedProjectID = projectID
            }
            if let ruleReference { labels.insert(ruleReference, at: 0) }
            if logView.recall.state == .on { labels.append("History · \(matchCount) matches") }
            showQuestion(prompt.string, references: labels.joined(separator: ", "))
            prompt.string = ""
            updateAction()
            // Remember the language hint even if the user changes tabs while waiting.
            let path = excerpts.first?.path ?? file.stringValue.split(separator: ",").first.map(String.init) ?? currentFile()
            replyLanguage = path.map { ($0.trimmingCharacters(in: .whitespaces) as NSString).pathExtension }
            lastRender = 0
        }
        activity.resume("Waiting for model")
        exchange?.send()
    }

    private func renderReply(finished: Bool = false) {
        guard let replyStart, let storage = transcript.textStorage, replyStart <= storage.length else { return }
        let styled = MarkdownPreview.styled(answer)
        // Parse once on completion, with bounded work for model-generated text.
        var packs: [LanguageNames]?
        var remaining = 32768
        var blocks = 24
        let reply = NSMutableAttributedString(attributedString: TipStyle.attributed(
            styled, theme: theme, size: 13 * theme.scale, headingScale: 1.16
        ) { language, code in
            guard finished, let session, blocks > 0, code.utf8.count <= remaining else { return [] }
            if packs == nil { packs = (try? session.languageNames()) ?? [] }
            guard let pack = HoverText.pack(forFence: language ?? replyLanguage, among: packs ?? []) else { return [] }
            blocks -= 1
            remaining -= code.utf8.count
            return (try? session.syntaxRoles(of: code, as: pack)) ?? []
        })
        let whole = NSRange(location: 0, length: reply.length)
        reply.removeAttribute(.link, range: whole)
        // Only prose uses the system text color. Keep the editor palette on
        // its own background so a light sidebar can show a dark editor theme.
        var proseStart = 0
        for run in styled.runs {
            let range = NSRange(location: run.range.lowerBound, length: run.range.count)
            switch run.style {
            case .code:
                reply.addAttributes([.backgroundColor: NSColor.quaternaryLabelColor,
                                     .font: NSFont.monospacedSystemFont(ofSize: 12 * theme.scale, weight: .regular)], range: range)
            case .block:
                reply.addAttribute(.foregroundColor, value: NSColor.textColor,
                                   range: NSRange(location: proseStart, length: range.location - proseStart))
                proseStart = NSMaxRange(range)
                let paragraph = NSMutableParagraphStyle()
                paragraph.firstLineHeadIndent = 9
                paragraph.headIndent = 32
                paragraph.tailIndent = -9
                paragraph.lineSpacing = 1
                reply.addAttributes([ChatTranscript.block: theme.background.withAlphaComponent(1),
                                     .paragraphStyle: paragraph], range: range)
                let text = styled.text as NSString
                let first = NSIntersectionRange(range, text.lineRange(for: NSRange(location: range.location, length: 0)))
                let last = NSIntersectionRange(range, text.lineRange(for: NSRange(location: NSMaxRange(range) - 1, length: 0)))
                let top = NSMutableParagraphStyle()
                top.setParagraphStyle(paragraph)
                top.paragraphSpacingBefore = 6
                if first == last { top.paragraphSpacing = 6 }
                reply.addAttribute(.paragraphStyle, value: top, range: first)
                if first != last {
                    let bottom = NSMutableParagraphStyle()
                    bottom.setParagraphStyle(paragraph)
                    bottom.paragraphSpacing = 6
                    reply.addAttribute(.paragraphStyle, value: bottom, range: last)
                }
            default: break
            }
        }
        reply.addAttribute(.foregroundColor, value: NSColor.textColor,
                           range: NSRange(location: proseStart, length: whole.length - proseStart))
        // Preserve paragraph breaks for selection, with a smaller visual gap.
        let text = reply.string as NSString
        var search = whole
        while search.length > 0 {
            let gap = text.range(of: "\n\n", range: search)
            guard gap.location != NSNotFound else { break }
            reply.addAttribute(.font, value: NSFont.systemFont(ofSize: 6 * theme.scale),
                               range: NSRange(location: gap.location + 1, length: 1))
            search = NSRange(location: NSMaxRange(gap), length: reply.length - NSMaxRange(gap))
        }
        let position = pending == nil ? nil : readingPosition
        storage.replaceCharacters(in: NSRange(location: replyStart, length: storage.length - replyStart), with: reply)
        restorePosition(position)
    }

    @objc func stop(_ sender: Any?) {
        activity.finish(.stopped, "Stopped")
        logView.recall.state = .off
        if pending != nil { append(replyStart == nil ? "Stopped" : "\nStopped", headingColor: .controlAccentColor) }
        exchange?.stop()
        setRequest("")
        idle()
        status.stringValue = "Stopped."
    }

    @objc private func openAISettings() { onAISettings() }

    func configure(_ service: Settings.AIProvider, port: Int) {
        let changed = service != destination || (service == .local && port != localPort)
        localPort = port
        guard changed else { return }
        clear()
        destination = service
        provider.title = providerLabel
        setModels([])
        status.stringValue = "Provider settings changed. Load models to continue."
    }

    @objc func clear() {
        activity.clear()
        copilotSetup.isHidden = true
        agentOptions.reset()
        if !rules.view.isHidden { rules.close() }
        chatID = nil
        readOnlyChat = false
        logView.stack.isHidden = true
        file.stringValue = ""
        stop(nil)
        handoff = nil
        prompt.string = ""
        reference = ""
        location = ""
        referenceButton.isEnabled = false
        source.state = .off
        transcript.string = ""
        excerpts.removeAll()
        displayExcerpts()
        forget()
        showFiles(false)
        status.stringValue = project.state == .on ? "New chat • Project context on." : "New chat • No files attached."
        focus()
    }

    private func forget() {
        reviewedProjectID = nil
        projectID = nil
        projectReference = nil
        project.toolTip = Self.projectHelp
        logView.recall.state = .off
        referenceButton.isEnabled = false
        reference = ""
        location = ""
        history = ChatHistory()
        lastReply = ""
        lastQuestion = ""
        setRequest("")
        matches.removeAllItems()
        matches.isHidden = true
        updateAction()
    }

    @objc private func changeModel() {
        forget()
        showSetup(false)
        status.stringValue = "Previous messages stay local. Review any attachments."
    }

    @objc private func modeChanged() {
        closeInspector()
        logView.recall.state = .off
        showSetup(!heading.isHidden)
        if mode.indexOfSelectedItem != 0 { showFiles(!workspaceTask) }
        if workspaceTask { status.stringValue = "Agent finds files in the latest commit." }
        updateAction()
    }

    @objc private func restore() {
        prompt.string = lastQuestion
        updateAction()
        focus()
    }

    @objc private func copyAnswer() {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(lastReply, forType: .string)
        if exchange == nil { status.stringValue = "Reply copied." }
    }

    private func sharingQuestion(_ message: [String: Any]) -> String {
        let context = message["sharing"] as? String ?? (
            projectReference != nil ? "project excerpts" : ruleReference != nil ? "project rules" :
            !file.stringValue.isEmpty && source.state == .off ? "file rules without file contents" : "this request"
        )
        return "Share \(context) with \(providerLabel)?"
    }

    private func setRequest(_ text: String) {
        closeInspector()
        payload = text
        updateScope()
        if text.isEmpty { referenceButton.isEnabled = false }
        if !text.isEmpty && activity.isHidden { activity.start(theme: theme, detailed: !canSendDirectly) }
        activity.request.isHidden = text.isEmpty
    }

    private func closeInspector() {
        guard let scroll = details.enclosingScrollView, !scroll.isHidden else { return }
        scroll.isHidden = true
        chatScroll.isHidden = false
        details.string = ""
        activity.request.title = "View request"
    }

    private func inspect(_ text: String, closeTitle: String) {
        details.string = text
        details.scrollToBeginningOfDocument(nil)
        chatScroll.isHidden = true
        details.enclosingScrollView?.isHidden = false
        activity.request.title = closeTitle
    }

    @objc private func toggleInspector() {
        if chatScroll.isHidden { closeInspector() }
        else if !payload.isEmpty { inspect(payload, closeTitle: "Hide request") }
    }

    @objc private func showReference() {
        inspect("Snapshot · \(location)\n\(reference)", closeTitle: "Hide file")
    }

    func textDidChange(_ notification: Notification) {
        matches.isHidden = true
        updateAction()
    }

    func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        if selector == #selector(NSResponder.cancelOperation(_:)) {
            if !agentOptions.collapse(focus: true) { onCollapse() }
            return true
        }
        guard selector == #selector(NSResponder.insertNewline(_:)) else { return false }
        if NSApp.currentEvent?.modifierFlags.contains(.shift) == true { return false }
        submit()
        return true
    }

    func focus() {
        if !rules.view.isHidden { view.window?.makeFirstResponder(rules.goal); return }
        if review.active { view.window?.makeFirstResponder(review.files) }
        else if prompt.isEditable { view.window?.makeFirstResponder(prompt) }
        else if !selection.isHidden && selection.isEnabled { view.window?.makeFirstResponder(selection) }
        else { view.window?.makeFirstResponder(transcript) }
    }

    func control(_: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(NSResponder.cancelOperation(_:)) else { return false }
        if !agentOptions.collapse(focus: true) { onCollapse() }
        return true
    }

    @objc private func close() { onCollapse() }
}

/// Paint behind native, selectable text. Resizing the dock reflows the bubbles.
private final class ChatTranscript: NSTextView {
    static let question = NSAttributedString.Key("DriftQuestion")
    static let block = NSAttributedString.Key("DriftCodeBlock")

    override func drawBackground(in rect: NSRect) {
        super.drawBackground(in: rect)
        guard let storage = textStorage, let layout = layoutManager, let container = textContainer else { return }
        let origin = textContainerOrigin
        let visible = layout.glyphRange(forBoundingRect: rect.offsetBy(dx: -origin.x, dy: -origin.y), in: container)
        let range = layout.characterRange(forGlyphRange: visible, actualGlyphRange: nil)
        storage.enumerateAttribute(Self.block, in: range) { value, part, _ in
            guard let color = value as? NSColor else { return }
            var full = NSRange()
            _ = storage.attribute(Self.block, at: part.location, longestEffectiveRange: &full,
                                  in: NSRange(location: 0, length: storage.length))
            let glyphs = layout.glyphRange(forCharacterRange: full, actualCharacterRange: nil)
            let bounds = layout.boundingRect(forGlyphRange: glyphs, in: container)
            let box = NSRect(x: origin.x, y: origin.y + bounds.minY - 3,
                             width: container.containerSize.width, height: bounds.height + 6)
            color.setFill()
            NSBezierPath(roundedRect: box, xRadius: 6, yRadius: 6).fill()
        }
        storage.enumerateAttribute(Self.question, in: range) { value, part, _ in
            guard value != nil else { return }
            var full = NSRange()
            _ = storage.attribute(Self.question, at: part.location, longestEffectiveRange: &full,
                                  in: NSRange(location: 0, length: storage.length))
            // The closing newline of the last message also measures the empty
            // line after it, where the reply's heading is about to go.
            if full.length > 1, (storage.string as NSString).character(at: NSMaxRange(full) - 1) == 10 { full.length -= 1 }
            let glyphs = layout.glyphRange(forCharacterRange: full, actualCharacterRange: nil)
            let text = layout.boundingRect(forGlyphRange: glyphs, in: container)
            let margin = container.lineFragmentPadding - 8
            let bounds = NSRect(x: origin.x + margin, y: origin.y + text.minY - 4,
                                width: container.containerSize.width - 2 * margin, height: text.height + 8)
            NSColor.controlAccentColor.withAlphaComponent(0.16).setFill()
            NSBezierPath(roundedRect: bounds, xRadius: 9, yRadius: 9).fill()
        }
    }
}

// Let Auto Layout resize the border and the scrolling text together
// when a change in sidebar width reflows the draft.
final class ChatComposer: NSBox {
    var height: CGFloat = 0 {
        didSet { if height != oldValue { invalidateIntrinsicContentSize() } }
    }

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: height)
    }
}

private final class ComposerHint: NSTextField {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
