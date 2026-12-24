import AppKit
import DriftCore

/// The Flow Console of one folder, in a tab of its own: everything that
/// sets what flow looks for there, shown as one thing and changed from
/// here (`FlowConsole`, in DriftCore, says what it works out).
///
/// What it shows comes only from the engine (`flow.config`); every
/// change goes back through it (`flow.config_edit`) with the version
/// last read. A change to the file made meanwhile by hand is never
/// written over: the console reads the file again, keeps what was being
/// typed in its forms, and says so.
@MainActor
public final class FlowConsoleTab: PaneTab {
    /// Numbers given so far: after the previews'.
    private static var given: DocumentID = 0
    static let firstNumber: DocumentID = MarkdownPreview.firstNumber + (1 << 60)

    public let id: DocumentID
    /// The folder it is of.
    public let workspace: Workspace
    let view: FlowConsoleView

    /// What the engine last said, if it could say.
    public private(set) var config: FlowConfig?
    /// Why it could not, if it could not.
    public private(set) var failure: String?
    /// The section shown.
    public private(set) var section = FlowConsole.Section.overview
    /// What the rules are filtered by.
    public private(set) var filter = ""
    /// What the top of the section says: what was done, or went wrong.
    public internal(set) var message: String?

    /// A rule being written: added, or one of the folder's changed.
    struct RuleForm: Equatable {
        var role: FlowConfig.Role
        /// The name of the rule changed, nil for a new one.
        var was: String?
        var name: String
        var kind: String
        var framework: String
        /// Nil for every language.
        var language: String?
        var symbols: String
        var query: String
        /// Of a sink: the argument judged, as typed; blank for every
        /// one.
        var argument: String = ""
        /// Of a sink: whether it builds a command.
        var builds: Bool = false
    }

    var selectedCall: (example: String, language: String?, reference: String)?
    private var guideText: String?
    private var guideExample: FlowConsole.Example?
    private var previewedForm: RuleForm?
    var ruleForm: RuleForm?
    /// Where the rule being written would find its places, as Try It
    /// last said.
    var tried: FlowConfig.Tried?
    // MARK: Assertions (FlowConsoleTab+Assertions.swift)

    /// The assertion being written, and which: "new", or the name of
    /// the one it changes. One form is open at a time.
    var draft: Assertions.Draft?
    var formKey: String?
    /// Whether anything was typed or chosen in the open form: until
    /// then, what it still needs is said quietly, not as a mistake.
    var formTouched = false
    /// The part of the Assertions page shown.
    public internal(set) var pane = Assertions.Pane.assertions
    /// The assertions whose rows a person opened or closed, by name:
    /// the rest open only when there is something to do about them.
    var rowsOpen: [String: Bool] = [:]
    /// Whether the details of the gate's and the seal's strips show,
    /// where a person said: else only when something wants doing.
    var detailsOpen: [String: Bool] = [:]
    /// How many breaks .drift/accepted.toml accepts, and the text that
    /// was counted from.
    var acceptedCounted: (text: String?, count: Int) = (nil, 0)
    /// How far the text of what is being drawn is in from the page's
    /// edge: the padding of the cards it is in.
    var cardInset: CGFloat = 0
    /// What the open form's What Would This Break? found.
    var preview: Result<Assertions.Proposal, any Error>?
    /// The parts of the open form that follow what is typed.
    weak var readsAs: NSTextField?
    weak var problemsLabel: NSTextField?
    weak var saveButton: NSButton?
    /// How the gate and the seal stand, as last read.
    var gate: Assertions.Gate = .unknown
    var seal: Assertions.Seal = .unknown
    /// Whether an action of the strip is under way.
    var gateBusy = false
    /// Which read of the gate is the latest: a later one wins.
    var gateReads = 0
    /// The reads and runs under way: done off the main thread, and
    /// what they came to taken in on it.
    let gateWork = DispatchGroup()
    let gateInbox = GateInbox()
    var gateOutstanding = 0
    var gateTimer: Timer?
    var gateThen: [Int: (Assertions.Ran, Assertions.Seal) -> Void] = [:]
    var gateRuns = 0
    /// git's `user.name` in the folder, once read.
    var gitName: String?
    /// The census under way or last taken, and what waits for it.
    var censusID: UInt64?
    var census: Assertions.Census? {
        didSet { censusDrawn += 1 }
    }
    /// How many times the census changed: what its part is kept by.
    var censusDrawn = 0
    var censusTimer: Timer?
    /// What says how the census is getting on, changed in place.
    weak var censusSaid: NSTextField?
    weak var censusSpinner: NSProgressIndicator?
    /// What says how the check of the assertions is getting on.
    weak var checkingSaid: NSTextField?
    /// How many times more was asked for, of each family's ways (by
    /// kind) and of the accepted breaks.
    var waysAsked: [String: Int] = [:]
    var acceptedAsked = 0
    var afterCensus: [(UInt64) -> Void] = []
    /// The census's families that were opened, by kind: each starts
    /// shut, saying itself in a line.
    var unfolded: Set<String> = []
    /// Those asked to list all they call, by kind: a few until then.
    var calleesAll: Set<String> = []
    // MARK: Capabilities (FlowConsoleTab+Capabilities.swift)

    /// The census over capabilities, the read of the packages, and what
    /// is open of them.
    var caps = CapsState()

    /// The app the gate's program comes from, and what Install names.
    var gateProgram: () -> Assertions.GateProgram = { FlowConsoleTab.installProgram(app: Bundle.main.bundlePath) }
    var helper: Assertions.GateHelper? = Assertions.GateHelper.of(app: Bundle.main.bundleURL)
    /// The files of the folder open in the window, from the folder.
    var openFiles: () -> [String] = { [] }
    /// Said in the window's status line too.
    var onSay: (String) -> Void = { _ in }
    /// Asks the person: each a sheet or an alert in the app, and a
    /// stand-in in tests.
    var tell: (_ heading: String, _ body: String) -> Void = { heading, body in FlowConsoleTab.alert(heading, body) }
    var confirmProposal: ((Assertions.Confirm) -> Bool)?
    var askReason: (_ body: String) -> String? = { FlowConsoleTab.ask("Allow This Violation", $0, placeholder: "search is public", button: "Allow") }
    var confirmUninstall: () -> Bool = { FlowConsoleTab.confirmUninstall() }
    var chooseFile: ([String]) -> String? = { FlowConsoleTab.choose($0) }
    var askSanction: (_ heading: String, _ body: String, _ titles: [String]) -> FlowConsoleTab.SanctionAnswer? = {
        FlowConsoleTab.askSanction($0, $1, $2)
    }
    /// Whether to seal what was just written, that waits for a seal.
    var askApprove: (_ said: String) -> Bool = { FlowConsoleTab.approveAlert($0) }
    /// Whether to hold the capability called this no more.
    var confirmStopHolding: (_ called: String) -> Bool = { FlowConsoleTab.stopHoldingAlert($0) }

    // MARK: What the window gives it

    /// What the window's last look found, if it is of this folder.
    var found: () -> Flow.Progress? = { nil }
    /// What the window's last check of the folder's requirements found.
    var checked: () -> ArchRules.Progress? = { nil }
    /// Whether the window is checking the folder's assertions, and how
    /// far it has read.
    var checking: () -> (under: Bool, progress: ArchRules.Progress?) = { (false, nil) }
    /// The personal settings the Look section shows.
    var settings: () -> (autoLook: Bool, groupBy: FlowGrouping) = { (true, .kind) }
    /// The folder's file was changed from here: the window looks again.
    var onChanged: () -> Void = {}
    /// Goes to a file of the folder, at a line from 0.
    var onGo: (String, Int) -> Void = { _, _ in }
    /// Sets a setting of config.toml.
    var onSetting: (String, TOMLValue) -> Void = { _, _ in }
    /// Opens a file by its whole path.
    var onOpenFile: (String) -> Void = { _ in }
    /// The keyboard came in.
    var onFocus: () -> Void = {}

    /// What its buttons and fields call, kept while they are shown.
    private var handlers: [SettingsAction] = []
    /// Its controls by name. For tests.
    private(set) var controls: [String: NSView] = [:]

    /// A part of a page, kept while what it is drawn from is the same: a
    /// census of thousands of ways is drawn once, not at every change.
    private struct Part {
        var key: AnyHashable
        var views: [NSView]
        var handlers: [SettingsAction]
        var controls: [String: NSView]
    }

    private var parts: [String: Part] = [:]
    /// How many times each part was drawn. For tests.
    private(set) var partsDrawn: [String: Int] = [:]
    /// The query being typed, while the rule form shows.
    private weak var queryView: NSTextView?

    init(of workspace: Workspace, theme: EditorTheme) {
        id = Self.firstNumber + Self.given
        Self.given += 1
        self.workspace = workspace
        view = FlowConsoleView(theme: theme)
        view.onPick = { [weak self] section in self?.show(section) }
        view.onFocus = { [weak self] in self?.onFocus() }
        view.onWidth = { [weak self] in self?.rebuild(keepScroll: true) }
    }

    public var title: String {
        FlowConsole.tabTitle(folder: URL(fileURLWithPath: workspace.root).lastPathComponent)
    }

    public var path: String? { nil }
    public var isDirty: Bool { false }
    public var isPreview: Bool { false }

    /// The control called `name`. For tests.
    public func control(_ name: String) -> NSView? {
        controls[name]
    }

    // MARK: Reading and changing

    /// Asks the engine again, and shows what it says. What is being
    /// typed in a form stays.
    public func reload() {
        captureForms()
        do {
            config = try workspace.flowConfig()
            failure = nil
        } catch {
            config = nil
            failure = "\(error)"
        }
        rebuild(keepScroll: true)
        // The gate and the seal may stand otherwise now: a file of
        // .drift may have changed.
        readStands()
    }

    /// Shows `section`.
    public func show(_ section: FlowConsole.Section) {
        captureForms()
        if section != self.section {
            self.section = section
            message = nil
        }
        if section == .capabilities { capabilitiesShown() }
        rebuild(keepScroll: false)
    }

    /// Makes `edits` to the folder's file, all of them or none, then
    /// reads it again; the window looks again if a look was made.
    /// Whether they were made. A file changed by hand since it was read
    /// is read again, and nothing is made: the form stays, to be saved
    /// again.
    @discardableResult
    public func apply(_ edits: [FlowConfig.Edit], said: String) -> Bool {
        guard let config else { return false }
        captureForms()
        do {
            let edited = try workspace.editFlowConfig(edits, version: config.version)
            message = edited.changed ? said : "Nothing to change"
            reload()
            if edited.changed { onChanged() }
            return true
        } catch let EngineError.command(code, text) where code == "changed" {
            _ = text
            message = "\(FlowRules.file) was changed outside the console. It has been read again: nothing was written; make the change again."
            reload()
            return false
        } catch {
            message = "Not changed: \(error)"
            rebuild(keepScroll: true)
            return false
        }
    }

    /// Takes in what is being typed, so that drawing again loses none
    /// of it.
    private func captureForms() {
        takeInField(but: "requirement.form.place")
        if var form = ruleForm, let queryView {
            form.query = queryView.string
            ruleForm = form
        }
    }

    /// Hands on what the field with the caret holds, as leaving it does.
    /// Pressing a button does not take the caret out of a field, so what
    /// was typed last would otherwise be missed, and lost as the page is
    /// drawn again. `sender` is the control that was used: a field sends
    /// its own. The filter follows typing by itself. `but` names one to
    /// leave alone.
    private func takeInField(from sender: Any? = nil, but name: String? = nil) {
        guard let editor = view.window?.firstResponder as? NSTextView, editor.isFieldEditor,
              let field = editor.delegate as? NSTextField, field !== sender as AnyObject?, field.isDescendant(of: view),
              field !== control("rules.filter"), name.map({ field !== control($0) }) ?? true
        else { return }
        field.validateEditing()
        _ = field.sendAction(field.action, to: field.target)
    }

    // MARK: Drawing

    /// Draws the side and the section again.
    func rebuild(keepScroll: Bool) {
        handlers = []
        controls = [:]
        queryView = nil
        let broken = checked().map { $0.requirements.reduce(0) { $0 + $1.broken } }
        let rows = FlowConsole.Section.allCases.map { section in
            FlowConsoleView.Row(section: section, count: config.flatMap { FlowConsole.count(of: section, in: $0, broken: broken) })
        }
        view.show(rows, selected: section)
        var views: [NSView] = [heading(section.title, size: 20)]
        if let about = Self.about(section) { views.append(note(about)) }
        if let message, !message.isEmpty { views.append(banner(message)) }
        guard let config else {
            let said = wrapping("The folder's rules could not be read: \(failure ?? "the engine did not answer")")
            said.textColor = .systemOrange
            register(said, "failure")
            views.append(said)
            view.show(views, keepScroll: keepScroll)
            return
        }
        switch section {
        case .overview: views += overview(config)
        case .rules: views += rules(config)
        case .requirements: views += assertions(config)
        case .capabilities: views += capabilities(config)
        case .reviews: views += reviews(config)
        case .look: views += look(config)
        }
        view.show(views, keepScroll: keepScroll)
    }

    // MARK: Overview

    private func overview(_ config: FlowConfig) -> [NSView] {
        let lines = FlowConsole.overview(config, found: found(), broken: checked().map { $0.requirements.reduce(0) { $0 + $1.broken } })
        var views: [NSView] = []
        if !config.problems.isEmpty {
            views.append(card {
                var views: [NSView] = [spread([icon(.attention), heading("Problems", size: 14)], [])]
                for (index, problem) in config.problems.enumerated() {
                    let label = wrapping(problem)
                    label.textColor = .systemOrange
                    register(label, "overview.problem.\(index)")
                    views.append(label)
                }
                return views
            })
        }
        views.append(standCard(config, goes: true))
        views.append(card {
            [heading("This Folder", size: 14)] + lines.enumerated().map { index, line in
                let label = wrapping(line)
                register(label, "overview.\(index)")
                return label
            }
        })
        views.append(row([
            button("Sources & Sinks", "overview.rules") { [weak self] in self?.show(.rules) },
            button("Open flow.toml", "overview.open") { [weak self] in self?.onOpenFile(config.path) },
        ]))
        return views
    }

    // MARK: Sources & Sinks

    private func rules(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = [note(
            "What flow looks for in this folder: the packs' rules and the folder's own. A rule switched off is "
                + "switched off by its name, in every language. Overriding a pack's rule copies it into the folder's "
                + "file, where it can be changed, and it takes the pack's place."
        )]
        let filterField = NSSearchField()
        filterField.placeholderString = "Filter by name, kind, framework, or language"
        filterField.stringValue = filter
        filterField.widthAnchor.constraint(equalToConstant: 360).isActive = true
        let typed = keep { [weak self] sender in
            guard let self, let field = sender as? NSSearchField, field.stringValue != filter else { return }
            filter = field.stringValue
            rebuild(keepScroll: false)
            // The field drawn again keeps the keyboard.
            if let again = control("rules.filter") as? NSSearchField {
                view.window?.makeFirstResponder(again)
                again.currentEditor()?.selectedRange = NSRange(location: again.stringValue.utf16.count, length: 0)
            }
        }
        filterField.target = typed
        filterField.action = #selector(SettingsAction.fire(_:))
        register(filterField, "rules.filter")
        views.append(row([
            filterField,
            button("Add Source", "rules.add.source") { [weak self] in self?.startRule(.source) },
            button("Add Sink", "rules.add.sink") { [weak self] in self?.startRule(.sink) },
            button("Add Mark", "rules.add.mark") { [weak self] in self?.startRule(.mark) },
        ]))
        if ruleForm == nil {
            if let text = guideText {
                views.append(card { guideViews(text) })
            } else {
                views.append(button("Create Rule from Example…", "rules.guide") { [weak self] in
                    guard let self else { return }
                    guideText = selectedCall?.example ?? ""
                    message = nil
                    rebuild(keepScroll: false)
                })
            }
        }
        if let form = ruleForm { views.append(card { ruleFormViews(form, config: config) }) }
        let strays = FlowConsole.strays(config)
        if !strays.isEmpty {
            views.append(heading("Switched off, but no rule has the name", size: 14))
            for (index, name) in strays.enumerated() {
                let named = label(name)
                register(named, "stray.\(index).name")
                views.append(row([
                    named,
                    button("Take Out", "stray.\(index).remove") { [weak self] in
                        _ = self?.apply([.enable(name)], said: "\(name) is taken out")
                    },
                ]))
            }
        }
        let counts = found().map { FlowConsole.pathCounts($0.paths) }
        let groups = FlowConsole.groups(config.rules, filter: filter)
        if groups.isEmpty {
            views.append(note(filter.isEmpty ? "No rules are known." : "No rule is like \u{201C}\(filter)\u{201D}."))
        }
        for group in groups {
            views.append(card { [heading(group.title, size: 14)] + group.rules.map { ruleRow($0, counts: counts) } })
        }
        return views
    }

    /// What a rule is called among the controls: its table, language
    /// and name.
    static func key(_ rule: FlowConfig.Rule) -> String {
        "rule.\(rule.as.rawValue).\(rule.language ?? "*").\(rule.from).\(rule.name)"
    }

    private func ruleRow(_ rule: FlowConfig.Rule, counts: [String: Int]?) -> NSView {
        let key = Self.key(rule)
        let toggle = keep { [weak self] sender in
            guard let box = sender as? NSButton else { return }
            let on = box.state == .on
            self?.apply([on ? .enable(rule.name) : .disable(rule.name)], said: "\(rule.name) is switched \(on ? "on" : "off")")
        }
        let box = NSButton(checkboxWithTitle: rule.name, target: toggle, action: #selector(SettingsAction.fire(_:)))
        box.state = rule.on ? .on : .off
        box.toolTip = rule.on ? "Switch \(rule.name) off" : "Switch \(rule.name) on"
        register(box, "\(key).switch")
        let detail = small(FlowConsole.detail(of: rule))
        register(detail, "\(key).detail")
        var parts: [NSView] = [box, detail]
        if let counts {
            let paths = small(FlowConsole.plural(counts[rule.name] ?? 0, "path"))
            register(paths, "\(key).paths")
            parts.append(paths)
        }
        var actions: [NSButton] = []
        if rule.isFolders {
            actions.append(button("Edit", "\(key).edit") { [weak self] in self?.edit(rule) })
            actions.append(button("Remove", "\(key).remove") { [weak self] in
                self?.apply([.remove(rule.as, rule.name)], said: "\(rule.name) is taken out")
            })
        } else if !rule.overridden {
            actions.append(button("Override in This Folder", "\(key).override") { [weak self] in
                guard let self, let config, !config.rules.contains(where: { $0.isFolders && $0.name == rule.name && $0.as == rule.as }) else { return }
                if apply([FlowConsole.override(rule)], said: "\(rule.name) is now this folder's own, in \(FlowRules.file)"),
                   let own = self.config?.rules.first(where: { $0.isFolders && $0.name == rule.name && $0.as == rule.as }) {
                    edit(own)
                }
            })
        }
        for action in actions { action.controlSize = .small }
        detail.lineBreakMode = .byTruncatingTail
        detail.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let line = spread(parts, actions)
        if rule.overridden { line.alphaValue = 0.5 }
        return line
    }

    private func guideViews(_ text: String) -> [NSView] {
        let example = NSTextField(string: text)
        example.placeholderString = "db.run_query(user_id)"
        example.setAccessibilityLabel("Example function call")
        example.widthAnchor.constraint(equalToConstant: 420).isActive = true
        register(example, "guide.example")
        let typed = keep { [weak self] sender in self?.guideText = (sender as? NSTextField)?.stringValue }
        example.target = typed
        example.action = #selector(SettingsAction.fire(_:))
        example.cell?.sendsActionOnEndEditing = true
        func choice(_ title: String, _ role: FlowConfig.Role) -> NSButton {
            button(title, "guide." + role.rawValue) { [weak self] in
                guard let self else { return }
                guard let call = FlowConsole.Example(example.stringValue) else {
                    guideText = example.stringValue
                    message = "Enter a single call such as db.run_query(user_id), without an assignment or return."
                    rebuild(keepScroll: false)
                    return
                }
                startRule(role, example: call)
            }
        }
        return [
            heading("1. Choose a call to recognize", size: 14),
            note(selectedCall.map { "Selection from " + $0.reference + ". Change the example below to try another call." }
                 ?? "Select a call in the editor before opening Flow Console, or enter one below. The example stays local."),
            example,
            heading("2. What does this call do?", size: 14),
            note("A source introduces data, like read_input(). A sink uses data, like db.run_query(q). A mark identifies a step worth tracing, like validate(q)."),
            row([choice("Source", .source), choice("Sink", .sink), choice("Mark", .mark),
                button("Cancel", "guide.cancel") { [weak self] in
                    self?.guideText = nil
                    self?.message = nil
                    self?.rebuild(keepScroll: false)
                }])
        ]
    }

    private func startRule(_ role: FlowConfig.Role, example: FlowConsole.Example? = nil) {
        guard let config else { return }
        ruleForm = RuleForm(
            role: role, was: nil, name: FlowConsole.newName(role, in: config), kind: role == .mark ? "check" : "",
            framework: "", language: FlowConsole.languages(of: config).first, symbols: "", query: ""
        )
        guideText = nil
        guideExample = example
        previewedForm = nil
        if let example {
            ruleForm?.symbols = example.symbol
            ruleForm?.kind = role == .mark ? "check" : "custom"
            if let language = selectedCall?.language, FlowConsole.languages(of: config).contains(language) {
                ruleForm?.language = language
            }
        }
        tried = nil
        message = nil
        rebuild(keepScroll: false)
    }

    private func edit(_ rule: FlowConfig.Rule) {
        guideText = nil
        guideExample = nil
        previewedForm = nil
        ruleForm = RuleForm(
            role: rule.as, was: rule.name, name: rule.name, kind: rule.kind, framework: rule.framework ?? "",
            language: rule.language, symbols: rule.symbols.joined(separator: ", "), query: rule.query ?? "",
            argument: rule.argument.map(String.init) ?? "", builds: rule.builds
        )
        tried = nil
        rebuild(keepScroll: false)
    }

    private func ruleFormViews(_ form: RuleForm, config: FlowConfig) -> [NSView] {
        var views: [NSView] = [heading(form.was == nil ? "New \(form.role.rawValue)" : "\(form.role.title): \(form.was ?? "")", size: 14)]
        if let example = guideExample {
            let reference = wrapping(example.text)
            reference.isSelectable = true
            reference.font = .monospacedSystemFont(ofSize: 12, weight: .medium)
            views += [reference,heading("3. Choose what stays fixed", size:14),
                note("Symbols match call names. Arguments can vary. Check the language, name and kind before previewing.")]
            if let pattern = example.generalized {
                let useExact = form.symbols == pattern
                views.append(button(useExact ? "Use only " + example.symbol : "Allow other receivers (" + pattern + ")", "guide.generalize") { [weak self] in
                    guard let self else { return }
                    captureForms()
                    ruleForm?.symbols = useExact ? example.symbol : pattern
                    tried = nil
                    previewedForm = nil
                    rebuild(keepScroll:true)
                })
            }
        }
        func field(_ value: String, _ name: String, width: CGFloat = 260, hint: String = "", _ set: @escaping (inout RuleForm, String) -> Void) -> NSTextField {
            let field = NSTextField(string: value)
            field.placeholderString = hint
            field.widthAnchor.constraint(equalToConstant: width).isActive = true
            let typed = keep { [weak self] sender in
                guard let self, let field = sender as? NSTextField, var form = ruleForm else { return }
                set(&form, field.stringValue)
                ruleForm = form
            }
            field.target = typed
            field.action = #selector(SettingsAction.fire(_:))
            field.cell?.sendsActionOnEndEditing = true
            register(field, "form.\(name)")
            return field
        }
        let languages = FlowConsole.languages(of: config)
        let language = NSPopUpButton(frame: .zero, pullsDown: false)
        language.addItems(withTitles: languages + ["Every language"])
        language.selectItem(withTitle: form.language ?? "Every language")
        let chose = keep { [weak self] sender in
            guard let self, let popup = sender as? NSPopUpButton, var form = ruleForm else { return }
            let title = popup.titleOfSelectedItem ?? ""
            form.language = languages.contains(title) ? title : nil
            ruleForm = form
        }
        language.target = chose
        language.action = #selector(SettingsAction.fire(_:))
        register(language, "form.language")

        let query = NSTextView()
        query.string = form.query
        query.font = .monospacedSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
        query.isRichText = false
        query.isAutomaticQuoteSubstitutionEnabled = false
        query.isAutomaticDashSubstitutionEnabled = false
        query.minSize = NSSize(width: 0, height: 90)
        query.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        query.isVerticallyResizable = true
        query.autoresizingMask = [.width]
        let queryScroll = NSScrollView()
        queryScroll.documentView = query
        queryScroll.hasVerticalScroller = true
        queryScroll.borderType = .bezelBorder
        queryScroll.widthAnchor.constraint(equalToConstant: 520).isActive = true
        queryScroll.heightAnchor.constraint(equalToConstant: 100).isActive = true
        queryView = query
        register(query, "form.query")

        views += [
            row([label("Name"), field(form.name, "name") { $0.name = $1 }]),
            row([label("Kind"), field(form.kind, "kind", width: 160, hint: "sql, request, auth") { $0.kind = $1 },
                 label("Framework"), field(form.framework, "framework", width: 140, hint: "optional") { $0.framework = $1 }]),
            row([label("Language"), language]),
            row([label("Calls of"), field(form.symbols, "symbols", width: 420, hint: "run_query, *.execute") { $0.symbols = $1 }]),
            label("Query (tree-sitter), in place of or as well as the names:"),
            queryScroll,
        ]
        if form.role == .sink {
            let built = keep { [weak self] sender in
                guard let self, let box = sender as? NSButton, var form = ruleForm else { return }
                form.builds = box.state == .on
                ruleForm = form
            }
            let builds = NSButton(checkboxWithTitle: "Builds a command (never judged fixed)", target: built, action: #selector(SettingsAction.fire(_:)))
            builds.state = form.builds ? .on : .off
            register(builds, "form.builds")
            views += [
                row([label("Argument judged"), field(form.argument, "argument", width: 60, hint: "all") { $0.argument = $1 },
                     small("counted from 0; blank judges every argument")]),
                builds,
            ]
        }
        if guideExample != nil {
            views += [heading("4. Review coverage", size:14),
                note("Try It scans the selected language on disk. Open a match to inspect it. A name match alone does not prove data flow or block a commit.")]
        }
        views += [
            row([
                button("Try It", "form.try") { [weak self] in self?.tryRule() },
                button(form.was == nil ? "Add" : "Save", "form.save") { [weak self] in self?.saveRule() },
                button("Cancel", "form.cancel") { [weak self] in
                    self?.guideExample = nil
                    self?.previewedForm = nil
                    self?.ruleForm = nil
                    self?.tried = nil
                    self?.rebuild(keepScroll: true)
                },
            ]),
        ]
        if let tried {
            if let problem = tried.problem {
                let said = wrapping(problem)
                said.textColor = .systemOrange
                register(said, "form.tried.problem")
                views.append(said)
            } else {
                let count = FlowConsole.plural(tried.places.count, "place") + (tried.truncated ? " and more" : "")
                let said = small("It finds \(count)")
                register(said, "form.tried.count")
                views.append(said)
                for (index, place) in tried.places.prefix(50).enumerated() {
                    let go = button("\(place.file):\(place.line + 1)   \(place.text)", "form.tried.\(index)") { [weak self] in
                        self?.onGo(place.file, place.line)
                    }
                    go.isBordered = false
                    go.alignment = .left
                    go.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
                    views.append(go)
                }
            }
        }
        return views
    }

    /// The rule the form says, to be written.
    private func entry(_ form: RuleForm) -> FlowConfig.RuleEntry {
        let query = form.query.trimmingCharacters(in: .whitespacesAndNewlines)
        let framework = form.framework.trimmingCharacters(in: .whitespaces)
        let sink = form.role == .sink
        return FlowConfig.RuleEntry(
            name: form.name.trimmingCharacters(in: .whitespaces), kind: form.kind.trimmingCharacters(in: .whitespaces),
            framework: framework.isEmpty ? nil : framework, language: form.language,
            query: query.isEmpty ? nil : form.query, symbols: FlowConsole.symbols(from: form.symbols),
            argument: sink ? Int(form.argument.trimmingCharacters(in: .whitespaces)) : nil, builds: sink && form.builds
        )
    }

    /// Try It: where the rule being written would find its places.
    func tryRule() {
        captureForms()
        guard let form = ruleForm else { return }
        guard let language = form.language ?? config.flatMap({ FlowConsole.languages(of: $0).first }) else { return }
        if guideExample != nil && form.language == nil {
            message = "Choose one language to preview and save this guided rule."
            rebuild(keepScroll:true)
            return
        }
        message = nil
        previewedForm = form
        let rule = entry(form)
        do {
            tried = try workspace.tryFlowRule(as: form.role, language: language, query: rule.query, symbols: rule.symbols)
        } catch {
            tried = FlowConfig.Tried(places: [], truncated: false, problem: "\(error)")
        }
        rebuild(keepScroll: true)
    }

    /// Writes the rule being written, and closes its form if it could
    /// be.
    func saveRule() {
        captureForms()
        guard let form = ruleForm else { return }
        if guideExample != nil && (previewedForm != form || tried == nil || tried?.problem != nil || form.language == nil) {
            message = "Choose Try It and review the current rule before adding it."
            tried = nil
            rebuild(keepScroll:true)
            return
        }
        let argument = form.argument.trimmingCharacters(in: .whitespaces)
        if form.role == .sink, !argument.isEmpty, (Int(argument) ?? -1) < 0 {
            message = "The argument judged is a number from 0, or blank for every one"
            rebuild(keepScroll: true)
            return
        }
        let rule = entry(form)
        let said = form.was == nil ? "\(rule.name) is added" : "\(rule.name) is saved"
        let made = apply([.put(form.role, rule, was: form.was)], said: said)
        if made {
            guideExample = nil
            previewedForm = nil
            ruleForm = nil
            tried = nil
            rebuild(keepScroll: true)
        }
    }

    // MARK: Reviews

    private func reviews(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = [note(
            "What has been said of the folder's paths: each looked at and fine, or needing a fix (Flow > Mark Path "
                + "Reviewed). Kept in .drift/flow-reviews.toml, with the code."
        )]
        let counts = small("\(config.reviews.fine) fine, \(config.reviews.fix) to fix")
        register(counts, "reviews.counts")
        views.append(counts)
        if let problem = config.reviews.problem {
            let said = wrapping(problem)
            said.textColor = .systemOrange
            views.append(said)
        }
        let paths = config.reviews.paths ?? []
        let look = found()
        for (index, review) in paths.enumerated() {
            let key = "review.\(index)"
            let verdict = NSTextField(labelWithString: review.verdict == .fine ? "Fine" : "Fix")
            verdict.textColor = review.verdict == .fine ? .systemGreen : .systemOrange
            verdict.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            let title = NSTextField(labelWithString: review.title.isEmpty ? review.fingerprint : review.title)
            register(title, "\(key).title")
            var parts: [NSView] = [verdict, title]
            if FlowConsole.wasFound(review, in: look) == false {
                let gone = small("not found in the last look")
                register(gone, "\(key).gone")
                parts.append(gone)
            }
            let clear = button("Clear", "\(key).clear") { [weak self] in self?.clear(review) }
            clear.controlSize = .small
            views.append(card {
                var views: [NSView] = [spread(parts, [clear])]
                if !review.note.isEmpty { views.append(small(review.note)) }
                let fingerprint = small(review.fingerprint)
                fingerprint.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize - 1, weight: .regular)
                views.append(fingerprint)
                return views
            })
        }
        views.append(button("Open flow-reviews.toml", "reviews.open") { [weak self] in self?.onOpenFile(config.reviewsPath) })
        return views
    }

    func clear(_ review: FlowConfig.Reviewed) {
        do {
            try workspace.reviewFlow(fingerprint: review.fingerprint, title: review.title, as: nil)
            message = "What was said of \(review.title) is taken back"
        } catch {
            message = "Not taken back: \(error)"
        }
        reload()
        onChanged()
    }

    // MARK: Look

    private func look(_ config: FlowConfig) -> [NSView] {
        let about = note(
            "How far a look goes in this folder, kept in [look] in its flow.toml. Bigger bounds find more, and take longer."
        )
        return [about, card { lookFolder(config) }, card { lookYours() }]
    }

    /// The bounds of a look in this folder, and what it looks through.
    private func lookFolder(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = [heading("This Folder", size: 14)]
        for bound in FlowConfig.Bound.allCases {
            let key = "look.\(bound.rawValue)"
            let value = config.look[bound]
            let shown = NSTextField(labelWithString: "\(value)")
            shown.font = .monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
            shown.widthAnchor.constraint(equalToConstant: 48).isActive = true
            shown.alignment = .right
            register(shown, "\(key).value")
            let stepper = NSStepper()
            stepper.minValue = Double(FlowConsole.least(bound))
            stepper.maxValue = Double(config.most[bound])
            stepper.increment = 1
            stepper.valueWraps = false
            stepper.integerValue = value
            let stepped = keep { [weak self] sender in
                guard let self, let stepper = sender as? NSStepper, let config = self.config else { return }
                let to = FlowConsole.clamp(stepper.integerValue, bound, in: config)
                apply([.look(bound, to)], said: "\(bound.title): \(to)")
            }
            stepper.target = stepped
            stepper.action = #selector(SettingsAction.fire(_:))
            register(stepper, "\(key).stepper")
            let set = config.lookSet[bound.rawValue] != nil
            let usual = button("Usual (\(config.usual[bound]))", "\(key).usual") { [weak self] in
                self?.apply([.look(bound, nil)], said: "\(bound.title): the usual \(config.usual[bound])")
            }
            usual.isEnabled = set
            let name = label(bound.title)
            name.widthAnchor.constraint(equalToConstant: 230).isActive = true
            views.append(row([name, shown, stepper, usual, small("at most \(config.most[bound])")]))
        }
        let tests = keep { [weak self] sender in
            guard let box = sender as? NSButton else { return }
            let on = box.state == .on
            self?.apply([.tests(on)], said: on ? "Test files are looked through" : "Test files are left out")
        }
        let testsBox = NSButton(checkboxWithTitle: "Look through test files too", target: tests, action: #selector(SettingsAction.fire(_:)))
        testsBox.state = config.tests ? .on : .off
        register(testsBox, "look.tests")
        views.append(testsBox)
        let servers = keep { [weak self] sender in
            guard let box = sender as? NSButton else { return }
            let on = box.state == .on
            self?.apply([.servers(on)], said: on ? "A look asks the language servers where calls go" : "A look follows calls by name")
        }
        let serversBox = NSButton(checkboxWithTitle: "Ask language servers where calls go", target: servers, action: #selector(SettingsAction.fire(_:)))
        serversBox.state = config.servers ? .on : .off
        register(serversBox, "look.servers")
        views.append(serversBox)
        let serversNote = note(
            "Each call on the paths found is put to its language's server, which must be installed, and the look is made "
                + "again with what it says. It takes longer, and finds fewer paths that are not there."
        )
        register(serversNote, "look.servers.note")
        views.append(serversNote)

        return views
    }

    /// The person's own settings of a look, the same in every folder.
    private func lookYours() -> [NSView] {
        var views: [NSView] = [heading("Yours, in Every Folder", size: 14)]
        views.append(note("Kept with your settings, as flow.auto_look and flow.group_by."))
        let mine = settings()
        let auto = keep { [weak self] sender in
            guard let box = sender as? NSButton else { return }
            self?.onSetting("flow.auto_look", .boolean(box.state == .on))
        }
        let autoBox = NSButton(checkboxWithTitle: "Look again by itself when the folder changes", target: auto, action: #selector(SettingsAction.fire(_:)))
        autoBox.state = mine.autoLook ? .on : .off
        register(autoBox, "look.auto")
        views.append(autoBox)
        let group = NSPopUpButton(frame: .zero, pullsDown: false)
        group.addItems(withTitles: FlowGrouping.allCases.map(\.name))
        group.selectItem(withTitle: mine.groupBy.name)
        let grouped = keep { [weak self] sender in
            guard let popup = sender as? NSPopUpButton, FlowGrouping.allCases.indices.contains(popup.indexOfSelectedItem) else { return }
            self?.onSetting("flow.group_by", .string(FlowGrouping.allCases[popup.indexOfSelectedItem].rawValue))
        }
        group.target = grouped
        group.action = #selector(SettingsAction.fire(_:))
        register(group, "look.group_by")
        views.append(row([label("Group the list of flows by"), group]))
        return views
    }

    // MARK: Parts

    /// The part called `name`: drawn by `draw`, or as it was last drawn
    /// if `key` (and the width there is) is the same.
    func part(_ name: String, key: AnyHashable, _ draw: () -> [NSView]) -> [NSView] {
        let key = AnyHashable([key, AnyHashable(Int(contentWidth))])
        if let kept = parts[name], kept.key == key {
            handlers += kept.handlers
            controls.merge(kept.controls) { _, kept in kept }
            return kept.views
        }
        let firstHandler = handlers.count
        let before = Set(controls.keys)
        let views = draw()
        parts[name] = Part(
            key: key, views: views, handlers: Array(handlers[firstHandler...]),
            controls: controls.filter { !before.contains($0.key) }
        )
        partsDrawn[name, default: 0] += 1
        return views
    }

    /// Lets go of every part drawn: each is drawn again when next shown.
    func forgetParts() {
        parts = [:]
    }

    /// The width text in the section takes: what there is, up to 1000.
    /// Before the console has a size, a usual one. A narrow console is
    /// taken as it is: laid out wider, its rows are squeezed into it.
    var contentWidth: CGFloat {
        let width = view.detail.contentSize.width
        guard width > 0 else { return 640 - cardInset }
        return min(max((width / 40).rounded(.down) * 40 - 44, 160), 920) - cardInset
    }

    // MARK: Making controls

    func keep(_ run: @escaping (Any?) -> Void) -> SettingsAction {
        let action = SettingsAction { [weak self] sender in
            self?.takeInField(from: sender)
            run(sender)
        }
        handlers.append(action)
        return action
    }

    func register(_ view: NSView, _ name: String) {
        controls[name] = view
        view.identifier = NSUserInterfaceItemIdentifier("flow.console.\(name)")
    }

    func button(_ title: String, _ name: String, _ run: @escaping () -> Void) -> NSButton {
        let action = keep { _ in run() }
        let button = NSButton(title: title, target: action, action: #selector(SettingsAction.fire(_:)))
        button.bezelStyle = .rounded
        register(button, name)
        return button
    }

    func heading(_ text: String, size: CGFloat) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: size, weight: .semibold)
        return label
    }

    func label(_ text: String) -> NSTextField {
        NSTextField(labelWithString: text)
    }

    func small(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        label.textColor = .secondaryLabelColor
        return label
    }

    func wrapping(_ text: String) -> NSTextField {
        let label = NSTextField(wrappingLabelWithString: text)
        label.preferredMaxLayoutWidth = contentWidth
        label.isSelectable = true
        return label
    }

    func note(_ text: String) -> NSTextField {
        let label = wrapping(text)
        label.textColor = .secondaryLabelColor
        return label
    }

    func row(_ views: [NSView]) -> NSStackView {
        let row = NSStackView(views: views)
        row.orientation = .horizontal
        row.alignment = .firstBaseline
        row.spacing = 8
        return row
    }
}
