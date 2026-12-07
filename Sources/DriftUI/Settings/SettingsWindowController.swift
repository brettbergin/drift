import AppKit
import DriftCore

/// The Settings window: the categories down the side, and beside them
/// what the chosen one has to set.
///
/// Everything it shows is read from drift's config files, and every
/// change is kept as a draft (`SettingsDraft`) until Apply writes it to
/// those files, each value where it is and the rest of the file left as
/// it is written. Nothing here decides what a setting means: the files
/// are read as they always are (`Settings`, `Keymap`, `ThemeOverrides`),
/// and what is in a category is `SettingsCatalog`'s to say.
@MainActor
public final class SettingsWindowController: NSWindowController, NSWindowDelegate, NSTableViewDataSource,
    NSTableViewDelegate {
    /// What the window is told of the drift it is opened in.
    public struct Context {
        /// Where drift's config files are.
        public var location: DriftConfigLocation
        /// The folders of the window in front, for the Project category.
        public var folders: [String]
        /// The version this drift is, for the Updates category.
        public var version: String
        /// The features drift runs, for what settings each declares.
        public var features: [FeatureProgram]
        /// Every server the language packs name, for the Languages
        /// category, and where drift puts what it gets
        /// (`ServerSupply.bin`).
        public var servers: [LanguageServers.Known]
        public var serverBin: String

        public init(
            location: DriftConfigLocation, folders: [String] = [], version: String = "", features: [FeatureProgram] = [],
            servers: [LanguageServers.Known] = [], serverBin: String = ""
        ) {
            self.location = location
            self.folders = folders
            self.version = version
            self.features = features
            self.servers = servers
            self.serverBin = serverBin
        }
    }

    /// Called after Apply has written files, with the ones written.
    public var onApply: (([SettingsFile]) -> Void)?
    /// Asked to open a file in an editor window.
    public var onOpenFile: ((URL) -> Void)?
    /// Asked to check for a newer release now.
    public var onCheckForUpdates: (() -> Void)?

    /// Asked what is looked for in a folder (`flow.catalog`), for what
    /// a requirement can be from, to, and through. Nil, or an answer
    /// of nil, leaves the packs' kinds to choose from.
    public var flowCatalog: ((String) -> Flow.Catalog?)?
    /// Asked what the last check of a folder's architecture rules
    /// found, if a window has checked them.
    public var architectureFound: ((String) -> ArchRules.Progress?)?

    public private(set) var context: Context
    public private(set) var draft = SettingsDraft()
    public private(set) var selected = SettingsCategory.ID.general
    /// The folder the Project category is showing.
    public private(set) var projectFolder: String?

    let store: SettingsStore
    let sidebar = NSTableView()
    let titleLabel = NSTextField(labelWithString: "")
    let summaryLabel = NSTextField(wrappingLabelWithString: "")
    let applyButton = NSButton(title: "Apply", target: nil, action: nil)
    let revertButton = NSButton(title: "Revert", target: nil, action: nil)
    let defaultsButton = NSButton(title: "Restore Defaults", target: nil, action: nil)
    let statusLabel = NSTextField(labelWithString: "")
    private let scroll = NSScrollView()
    /// The pane the chosen category's settings scroll in. For tests.
    var paneScroll: NSScrollView { scroll }
    /// What the buttons and controls of the pane call, kept while the
    /// pane is.
    private var handlers: [SettingsAction] = []
    /// The pane's controls, by the setting or the name each is for.
    private var controls: [String: NSView] = [:]
    /// The list of keys, while the Keys category is shown.
    var keysView: SettingsKeysView?
    /// The lists of named values of the pane, by what each lists.
    var entryViews: [String: SettingsEntriesView] = [:]
    /// The marks and the requirements the Architecture Rules category
    /// is showing, each as its row has it now.
    var ruleMarks: [ArchRuleEdit.Mark] = []
    var ruleRequirements: [ArchRuleEdit.Requirement] = []
    /// What is looked for in each folder that has been asked about,
    /// until the window is shown again or something is applied.
    var catalogs: [String: Flow.Catalog] = [:]

    public init(context: Context) {
        self.context = context
        store = SettingsStore(location: context.location)
        projectFolder = context.folders.first
        TestWindows.keepOffScreen()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 880, height: 600),
            styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true
        )
        window.title = "Settings"
        window.minSize = NSSize(width: 720, height: 440)
        window.isReleasedWhenClosed = false
        window.identifier = NSUserInterfaceItemIdentifier("drift.settings")
        super.init(window: window)
        window.delegate = self
        build()
        window.center()
        sidebar.selectRowIndexes([0], byExtendingSelection: false)
        rebuildPane()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    /// Takes in what has changed outside while the window was away:
    /// the folders of the window now in front, the features there are.
    public func update(context: Context) {
        self.context.folders = context.folders
        self.context.version = context.version
        self.context.features = context.features
        if projectFolder.map({ !context.folders.contains($0) }) ?? true { projectFolder = context.folders.first }
        catalogs = [:]
        rebuildPane()
    }

    // MARK: The files

    /// `file` as it would be with what is waiting applied.
    func document(_ file: SettingsFile) -> TOMLDocument {
        store.document(file, with: draft)
    }

    /// The text of `file` as it would be with what is waiting applied.
    func text(of file: SettingsFile) -> String {
        draft.text(of: file, over: store.read(file))
    }

    /// What is wrong with the architecture rules as they would be
    /// applied that is not wrong with them as they are: an entry made
    /// here that the engine would refuse the folder's whole file for.
    /// While there is any, nothing is applied.
    public var ruleProblems: [String] {
        draft.files.flatMap { file -> [String] in
            guard case .projectFlow = file else { return [] }
            let disk = store.read(file)
            let had = ArchRuleEdit.problems(in: disk)
            return ArchRuleEdit.problems(in: draft.text(of: file, over: disk)).filter { !had.contains($0) }
        }
    }

    /// Makes a change to the architecture rules of `file`, in the draft.
    func make(_ change: ArchRuleEdit.Change, in file: SettingsFile) {
        draft.make(change, in: file)
        refreshButtons()
    }

    /// The settings as they would be with what is waiting applied.
    public var settings: Settings {
        Settings(file: document(.config))
    }

    /// The value the setting called `name` has now: what its file, with
    /// what is waiting, says, or its standard value.
    public func value(of name: String) -> TOMLValue {
        document(.config)[name] ?? Settings.all.first { $0.name == name }?.standardValue ?? .string("")
    }

    /// Changes one value of one file, in the draft. Nil takes it out.
    public func change(_ path: String, to value: TOMLValue?, in file: SettingsFile) {
        draft.set(path, to: value, in: file)
        refreshButtons()
    }

    /// Changes a setting of config.toml and shows the pane again.
    public func set(_ name: String, to value: TOMLValue?) {
        change(name, to: value, in: .config)
        rebuildPane()
    }

    /// Whether Apply would change any file.
    public var hasChanges: Bool {
        draft.changesAnything(read: store.read)
    }

    /// Writes what is waiting to the files, and tells `onApply`.
    public func apply() {
        window?.makeFirstResponder(nil)
        guard ruleProblems.isEmpty else {
            refreshButtons()
            return
        }
        do {
            let written = try store.apply(draft)
            draft.discard()
            catalogs = [:]
            problem = nil
            if !written.isEmpty { onApply?(written) }
        } catch {
            problem = "The settings could not be written: \(error.localizedDescription)"
        }
        rebuildPane()
    }

    /// Forgets what is waiting.
    public func revert() {
        window?.makeFirstResponder(nil)
        draft.discard()
        problem = nil
        rebuildPane()
    }

    /// Puts everything the category shows back to what drift has with
    /// no file. Like any change, it waits for Apply.
    public func restoreDefaults() {
        window?.makeFirstResponder(nil)
        for field in SettingsCatalog.category(selected).fields {
            draft.set(field.setting, to: nil, in: .config)
        }
        func clear(_ file: SettingsFile, where matches: (String) -> Bool = { _ in true }) {
            for entry in document(file).entries where matches(entry.path) {
                draft.set(entry.path, to: nil, in: file)
            }
        }
        switch selected {
        case .syntax: clear(.theme)
        case .keys: clear(.keys)
        case .languages: clear(.config) { $0.hasPrefix("servers.") }
        case .extensions: clear(.config) { $0.hasPrefix("features.") }
        default: break
        }
        rebuildPane()
    }

    /// What went wrong with the last Apply, said in the bar.
    private var problem: String?

    // MARK: The window

    /// Shows `id`'s settings.
    public func select(_ id: SettingsCategory.ID) {
        guard let row = SettingsCatalog.categories.firstIndex(where: { $0.id == id }) else { return }
        if sidebar.selectedRow != row { sidebar.selectRowIndexes([row], byExtendingSelection: false) }
        guard selected != id else { return }
        window?.makeFirstResponder(nil)
        selected = id
        rebuildPane()
    }

    /// Shows the settings of `folder`, one of the context's, in the
    /// Project category.
    public func selectProject(_ folder: String) {
        guard context.folders.contains(folder) else { return }
        projectFolder = folder
        rebuildPane()
    }

    /// File > Close, which a window of this kind answers by closing.
    @objc public func closePane(_ sender: Any?) {
        window?.performClose(sender)
    }

    private func build() {
        guard let content = window?.contentView else { return }

        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("category"))
        column.resizingMask = .autoresizingMask
        sidebar.addTableColumn(column)
        sidebar.headerView = nil
        sidebar.style = .sourceList
        sidebar.rowHeight = 28
        sidebar.allowsEmptySelection = false
        sidebar.dataSource = self
        sidebar.delegate = self
        sidebar.setAccessibilityLabel("Categories")
        let side = NSScrollView()
        side.documentView = sidebar
        side.hasVerticalScroller = true
        side.drawsBackground = false
        side.borderType = .noBorder

        titleLabel.font = .systemFont(ofSize: 20, weight: .semibold)
        summaryLabel.textColor = .secondaryLabelColor
        summaryLabel.font = .systemFont(ofSize: NSFont.systemFontSize)

        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.autohidesScrollers = true

        applyButton.keyEquivalent = "\r"
        applyButton.target = self
        applyButton.action = #selector(applyPressed(_:))
        revertButton.target = self
        revertButton.action = #selector(revertPressed(_:))
        defaultsButton.target = self
        defaultsButton.action = #selector(defaultsPressed(_:))
        // Two lines of small type fit beside the buttons; what is
        // longer still is all in the label's tooltip.
        statusLabel.textColor = .secondaryLabelColor
        statusLabel.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        statusLabel.maximumNumberOfLines = 2
        statusLabel.cell?.wraps = true
        statusLabel.cell?.truncatesLastVisibleLine = true
        statusLabel.lineBreakMode = .byWordWrapping
        statusLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        // It takes the room between the buttons, which keep their size.
        statusLabel.setContentHuggingPriority(.init(1), for: .horizontal)

        let divider = NSBox()
        divider.boxType = .separator
        let rule = NSBox()
        rule.boxType = .separator

        for view in [side, divider, titleLabel, summaryLabel, scroll, rule, defaultsButton, statusLabel, revertButton, applyButton] {
            view.translatesAutoresizingMaskIntoConstraints = false
            content.addSubview(view)
        }
        NSLayoutConstraint.activate([
            side.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            side.topAnchor.constraint(equalTo: content.topAnchor),
            side.bottomAnchor.constraint(equalTo: content.bottomAnchor),
            side.widthAnchor.constraint(equalToConstant: 200),
            divider.leadingAnchor.constraint(equalTo: side.trailingAnchor),
            divider.topAnchor.constraint(equalTo: content.topAnchor),
            divider.bottomAnchor.constraint(equalTo: content.bottomAnchor),
            divider.widthAnchor.constraint(equalToConstant: 1),

            titleLabel.leadingAnchor.constraint(equalTo: divider.trailingAnchor, constant: 24),
            titleLabel.trailingAnchor.constraint(lessThanOrEqualTo: content.trailingAnchor, constant: -24),
            titleLabel.topAnchor.constraint(equalTo: content.topAnchor, constant: 20),
            summaryLabel.leadingAnchor.constraint(equalTo: titleLabel.leadingAnchor),
            summaryLabel.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -24),
            summaryLabel.topAnchor.constraint(equalTo: titleLabel.bottomAnchor, constant: 4),

            scroll.leadingAnchor.constraint(equalTo: divider.trailingAnchor),
            scroll.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            scroll.topAnchor.constraint(equalTo: summaryLabel.bottomAnchor, constant: 14),
            scroll.bottomAnchor.constraint(equalTo: rule.topAnchor),

            rule.leadingAnchor.constraint(equalTo: divider.trailingAnchor),
            rule.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            rule.heightAnchor.constraint(equalToConstant: 1),
            rule.bottomAnchor.constraint(equalTo: applyButton.topAnchor, constant: -12),

            applyButton.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -20),
            applyButton.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -14),
            applyButton.widthAnchor.constraint(greaterThanOrEqualToConstant: 84),
            revertButton.trailingAnchor.constraint(equalTo: applyButton.leadingAnchor, constant: -10),
            revertButton.centerYAnchor.constraint(equalTo: applyButton.centerYAnchor),
            revertButton.widthAnchor.constraint(greaterThanOrEqualToConstant: 84),
            defaultsButton.leadingAnchor.constraint(equalTo: divider.trailingAnchor, constant: 20),
            defaultsButton.centerYAnchor.constraint(equalTo: applyButton.centerYAnchor),
            statusLabel.leadingAnchor.constraint(equalTo: defaultsButton.trailingAnchor, constant: 14),
            statusLabel.trailingAnchor.constraint(equalTo: revertButton.leadingAnchor, constant: -14),
            statusLabel.centerYAnchor.constraint(equalTo: applyButton.centerYAnchor),
        ])
    }

    @objc private func applyPressed(_: Any?) { apply() }
    @objc private func revertPressed(_: Any?) { revert() }
    @objc private func defaultsPressed(_: Any?) { restoreDefaults() }

    /// The buttons as what is waiting leaves them.
    func refreshButtons() {
        let waiting = hasChanges
        let refused = ruleProblems.first
        applyButton.isEnabled = waiting && refused == nil
        revertButton.isEnabled = waiting || !draft.isEmpty
        let category = SettingsCatalog.category(selected)
        defaultsButton.isEnabled = !category.fields.isEmpty || [.syntax, .keys].contains(selected)
        if let problem {
            statusLabel.stringValue = problem
            statusLabel.textColor = .systemRed
        } else if let refused {
            statusLabel.stringValue = refused
            statusLabel.textColor = .systemRed
        } else {
            statusLabel.stringValue = waiting ? "Changes wait until you press Apply." : ""
            statusLabel.textColor = .secondaryLabelColor
        }
        statusLabel.toolTip = statusLabel.stringValue.isEmpty ? nil : statusLabel.stringValue
        window?.isDocumentEdited = waiting
    }

    // MARK: The side

    public func numberOfRows(in _: NSTableView) -> Int {
        SettingsCatalog.categories.count
    }

    public func tableView(_ tableView: NSTableView, viewFor _: NSTableColumn?, row: Int) -> NSView? {
        let category = SettingsCatalog.categories[row]
        let cell = NSTableCellView()
        let image = NSImageView()
        image.image = NSImage(systemSymbolName: category.symbol, accessibilityDescription: nil)
        image.contentTintColor = .secondaryLabelColor
        let text = NSTextField(labelWithString: category.title)
        text.lineBreakMode = .byTruncatingTail
        for view in [image, text] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            cell.addSubview(view)
        }
        cell.imageView = image
        cell.textField = text
        NSLayoutConstraint.activate([
            image.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 4),
            image.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
            image.widthAnchor.constraint(equalToConstant: 20),
            text.leadingAnchor.constraint(equalTo: image.trailingAnchor, constant: 6),
            text.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -4),
            text.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
        ])
        cell.identifier = NSUserInterfaceItemIdentifier(category.id.rawValue)
        return cell
    }

    public func tableViewSelectionDidChange(_ notification: Notification) {
        guard notification.object as? NSTableView === sidebar else { return }
        let row = sidebar.selectedRow
        guard SettingsCatalog.categories.indices.contains(row) else { return }
        select(SettingsCatalog.categories[row].id)
    }

    // MARK: The pane

    /// The control for the setting or the thing called `name` in the
    /// pane that is showing.
    func control(_ name: String) -> NSView? {
        controls[name]
    }

    func keep(_ action: SettingsAction) -> SettingsAction {
        handlers.append(action)
        return action
    }

    func register(_ view: NSView, as name: String) {
        view.identifier = NSUserInterfaceItemIdentifier(name)
        controls[name] = view
    }

    /// Makes the pane again from the files and what is waiting.
    func rebuildPane() {
        handlers = []
        controls = [:]
        keysView = nil
        entryViews = [:]
        let category = SettingsCatalog.category(selected)
        titleLabel.stringValue = category.title
        summaryLabel.stringValue = category.summary

        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 16
        stack.edgeInsets = NSEdgeInsets(top: 4, left: 24, bottom: 20, right: 24)
        for view in views(for: category) {
            stack.addArrangedSubview(view)
            if view is SettingsEntriesView || view is SettingsKeysView {
                view.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -48).isActive = true
            }
        }
        let holder = FlippedView()
        stack.translatesAutoresizingMaskIntoConstraints = false
        holder.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(stack)
        scroll.documentView = holder
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: holder.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: holder.trailingAnchor),
            stack.topAnchor.constraint(equalTo: holder.topAnchor),
            stack.bottomAnchor.constraint(equalTo: holder.bottomAnchor),
            holder.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            holder.trailingAnchor.constraint(equalTo: scroll.contentView.trailingAnchor),
            holder.topAnchor.constraint(equalTo: scroll.contentView.topAnchor),
        ])
        if selected == .keys, let keysView {
            // The list of keys scrolls by itself, and fills the pane.
            holder.bottomAnchor.constraint(equalTo: scroll.contentView.bottomAnchor).isActive = true
            keysView.heightAnchor.constraint(greaterThanOrEqualToConstant: 240).isActive = true
        }
        refreshButtons()
    }

    private func views(for category: SettingsCategory) -> [NSView] {
        var views: [NSView] = []
        if !category.fields.isEmpty { views.append(form(category.fields)) }
        switch category.id {
        case .general: views += generalViews()
        case .syntax: views += syntaxViews()
        case .keys:
            let keys = SettingsKeysView(owner: self)
            keysView = keys
            views.append(keys)
        case .languages: views += languagesViews()
        case .extensions: views += extensionsViews()
        case .updates: views += updatesViews()
        case .project: views += projectViews()
        case .architecture: views += architectureViews()
        case .editor, .appearance, .git: break
        }
        return views
    }
}

/// What a control does when it is used: AppKit calls a method of an
/// object, and this is the object.
@MainActor
final class SettingsAction: NSObject {
    private let run: (Any?) -> Void

    init(_ run: @escaping (Any?) -> Void) {
        self.run = run
    }

    @objc func fire(_ sender: Any?) {
        run(sender)
    }
}

/// A view whose top is where its content starts, for a scroll view.
final class FlippedView: NSView {
    override var isFlipped: Bool { true }
}
