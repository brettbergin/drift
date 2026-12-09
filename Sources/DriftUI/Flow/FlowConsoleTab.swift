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
    public private(set) var message: String?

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

    /// A requirement being written.
    struct RequirementForm: Equatable {
        var was: String?
        var name: String
        var from: String
        var to: String
        /// Nil: no path may go at all.
        var through: String?
        var message: String
    }

    var ruleForm: RuleForm?
    var requirementForm: RequirementForm?
    /// Where the rule being written would find its places, as Try It
    /// last said.
    var tried: FlowConfig.Tried?
    /// The requirement whose breaking paths are listed.
    var brokenShown: String?

    // MARK: What the window gives it

    /// What the window's last look found, if it is of this folder.
    var found: () -> Flow.Progress? = { nil }
    /// What the window's last check of the folder's requirements found.
    var checked: () -> ArchRules.Progress? = { nil }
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
    /// The query being typed, while the rule form shows.
    private weak var queryView: NSTextView?

    init(of workspace: Workspace, theme: EditorTheme) {
        id = Self.firstNumber + Self.given
        Self.given += 1
        self.workspace = workspace
        view = FlowConsoleView(theme: theme)
        view.onPick = { [weak self] section in self?.show(section) }
        view.onFocus = { [weak self] in self?.onFocus() }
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
    }

    /// Shows `section`.
    public func show(_ section: FlowConsole.Section) {
        captureForms()
        if section != self.section {
            self.section = section
            message = nil
        }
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
        if var form = ruleForm, let queryView {
            form.query = queryView.string
            ruleForm = form
        }
    }

    // MARK: Drawing

    /// Draws the side and the section again.
    func rebuild(keepScroll: Bool) {
        handlers = []
        controls = [:]
        queryView = nil
        let broken = checked().map(\.broken.count)
        let rows = FlowConsole.Section.allCases.map { section in
            FlowConsoleView.Row(section: section, count: config.flatMap { FlowConsole.count(of: section, in: $0, broken: broken) })
        }
        view.show(rows, selected: section)
        var views: [NSView] = [heading(section.title, size: 20)]
        if let message {
            let said = wrapping(message)
            said.textColor = .secondaryLabelColor
            register(said, "message")
            views.append(said)
        }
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
        case .requirements: views += requirements(config)
        case .reviews: views += reviews(config)
        case .look: views += look(config)
        }
        view.show(views, keepScroll: keepScroll)
    }

    // MARK: Overview

    private func overview(_ config: FlowConfig) -> [NSView] {
        let lines = FlowConsole.overview(config, found: found(), broken: checked().map(\.broken.count))
        var views: [NSView] = lines.enumerated().map { index, line in
            let label = wrapping(line)
            register(label, "overview.\(index)")
            return label
        }
        if !config.problems.isEmpty {
            views.append(heading("Problems", size: 14))
            for (index, problem) in config.problems.enumerated() {
                let label = wrapping(problem)
                label.textColor = .systemOrange
                register(label, "overview.problem.\(index)")
                views.append(label)
            }
        }
        views.append(row([
            button("Sources & Sinks", "overview.rules") { [weak self] in self?.show(.rules) },
            button("Requirements", "overview.requirements") { [weak self] in self?.show(.requirements) },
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
        if let form = ruleForm { views += ruleFormViews(form, config: config) }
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
            views.append(heading(group.title, size: 14))
            for rule in group.rules { views.append(ruleRow(rule, counts: counts)) }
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
        if rule.isFolders {
            parts.append(button("Edit", "\(key).edit") { [weak self] in self?.edit(rule) })
            parts.append(button("Remove", "\(key).remove") { [weak self] in
                self?.apply([.remove(rule.as, rule.name)], said: "\(rule.name) is taken out")
            })
        } else if !rule.overridden {
            parts.append(button("Override in This Folder", "\(key).override") { [weak self] in
                guard let self, let config, !config.rules.contains(where: { $0.isFolders && $0.name == rule.name && $0.as == rule.as }) else { return }
                if apply([FlowConsole.override(rule)], said: "\(rule.name) is now this folder's own, in \(FlowRules.file)"),
                   let own = self.config?.rules.first(where: { $0.isFolders && $0.name == rule.name && $0.as == rule.as }) {
                    edit(own)
                }
            })
        }
        let line = row(parts)
        if rule.overridden { line.alphaValue = 0.5 }
        return line
    }

    private func startRule(_ role: FlowConfig.Role) {
        guard let config else { return }
        ruleForm = RuleForm(
            role: role, was: nil, name: FlowConsole.newName(role, in: config), kind: role == .mark ? "check" : "",
            framework: "", language: FlowConsole.languages(of: config).first, symbols: "", query: ""
        )
        tried = nil
        message = nil
        rebuild(keepScroll: false)
    }

    private func edit(_ rule: FlowConfig.Rule) {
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
        views += [
            row([
                button("Try It", "form.try") { [weak self] in self?.tryRule() },
                button(form.was == nil ? "Add" : "Save", "form.save") { [weak self] in self?.saveRule() },
                button("Cancel", "form.cancel") { [weak self] in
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
            ruleForm = nil
            tried = nil
            rebuild(keepScroll: true)
        }
    }

    // MARK: Requirements

    private func requirements(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = [note(
            "What the folder requires of its paths, by calls: from some sources to some sinks, every path must pass "
                + "a mark, or there must be none. A source, a sink, or a mark is named by its kind, its name, or *. "
                + "It is by calls and not by values: a mark on the way is passed whether or not it checks what goes by."
        )]
        views.append(button("Add Requirement", "requirements.add") { [weak self] in
            guard let self, let config = self.config else { return }
            requirementForm = RequirementForm(
                was: nil, name: FlowConsole.newRequirementName(in: config), from: "*", to: "*", through: nil, message: ""
            )
            rebuild(keepScroll: true)
        })
        if let form = requirementForm { views += requirementFormViews(form, config: config) }
        let found = checked()
        if config.requirements.isEmpty { views.append(note("This folder requires nothing of its paths.")) }
        for (index, requirement) in config.requirements.enumerated() {
            let key = "requirement.\(index)"
            let name = NSTextField(labelWithString: requirement.name)
            name.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            register(name, "\(key).name")
            let sentence = wrapping(FlowConsole.sentence(requirement))
            register(sentence, "\(key).sentence")
            var parts: [NSView] = [name]
            let broken = FlowConsole.broken(requirement.name, in: found)
            let standing: NSView
            if let broken, broken > 0 {
                standing = button(FlowConsole.plural(broken, "path") + " break it", "\(key).broken") { [weak self] in
                    guard let self else { return }
                    brokenShown = brokenShown == requirement.name ? nil : requirement.name
                    rebuild(keepScroll: true)
                }
                (standing as? NSButton)?.contentTintColor = .systemRed
            } else {
                standing = small(broken == nil ? "not checked yet" : "kept")
                register(standing, "\(key).standing")
            }
            parts.append(standing)
            parts.append(button("Edit", "\(key).edit") { [weak self] in
                self?.requirementForm = RequirementForm(
                    was: requirement.name, name: requirement.name, from: requirement.from, to: requirement.to,
                    through: requirement.through, message: requirement.message ?? ""
                )
                self?.rebuild(keepScroll: true)
            })
            parts.append(button("Remove", "\(key).remove") { [weak self] in
                self?.apply([.unrequire(requirement.name)], said: "\(requirement.name) is taken out")
            })
            views.append(row(parts))
            views.append(sentence)
            if let message = requirement.message, !message.isEmpty {
                views.append(small("Says: \(message)"))
            }
            if !requirement.unknown.isEmpty {
                let unknown = small("No rule is " + requirement.unknown.joined(separator: ", ") + ": it can never be broken")
                unknown.textColor = .systemOrange
                register(unknown, "\(key).unknown")
                views.append(unknown)
            }
            if brokenShown == requirement.name, let found {
                for (number, broken) in found.broken.filter({ $0.requirement == requirement.name }).enumerated() {
                    let go = button("\(broken.file):\(broken.at.start.line + 1)   \(broken.path.title)", "\(key).path.\(number)") { [weak self] in
                        self?.onGo(broken.file, Int(broken.at.start.line))
                    }
                    go.isBordered = false
                    go.alignment = .left
                    views.append(go)
                }
            }
        }
        return views
    }

    private func requirementFormViews(_ form: RequirementForm, config: FlowConfig) -> [NSView] {
        func popup(_ words: [String], _ chosen: String, _ name: String, none: String? = nil, _ set: @escaping (inout RequirementForm, String?) -> Void) -> NSPopUpButton {
            let popup = NSPopUpButton(frame: .zero, pullsDown: false)
            var titles = (none.map { [$0] } ?? []) + words
            if !chosen.isEmpty, !titles.contains(chosen) { titles.append(chosen) }
            popup.addItems(withTitles: titles)
            popup.selectItem(withTitle: chosen.isEmpty ? (none ?? "*") : chosen)
            let chose = keep { [weak self] sender in
                guard let self, let popup = sender as? NSPopUpButton, var form = requirementForm else { return }
                let title = popup.titleOfSelectedItem
                set(&form, title == none ? nil : title)
                requirementForm = form
            }
            popup.target = chose
            popup.action = #selector(SettingsAction.fire(_:))
            register(popup, "requirement.form.\(name)")
            return popup
        }
        let name = NSTextField(string: form.name)
        name.widthAnchor.constraint(equalToConstant: 280).isActive = true
        let named = keep { [weak self] sender in
            guard let self, let field = sender as? NSTextField, var form = requirementForm else { return }
            form.name = field.stringValue
            requirementForm = form
        }
        name.target = named
        name.action = #selector(SettingsAction.fire(_:))
        name.cell?.sendsActionOnEndEditing = true
        register(name, "requirement.form.name")
        let message = NSTextField(string: form.message)
        message.placeholderString = "What to say where it is broken (optional)"
        message.widthAnchor.constraint(equalToConstant: 420).isActive = true
        let said = keep { [weak self] sender in
            guard let self, let field = sender as? NSTextField, var form = requirementForm else { return }
            form.message = field.stringValue
            requirementForm = form
        }
        message.target = said
        message.action = #selector(SettingsAction.fire(_:))
        message.cell?.sendsActionOnEndEditing = true
        register(message, "requirement.form.message")
        let mustNot = "(none: no path may go)"
        return [
            heading(form.was == nil ? "New requirement" : "Requirement: \(form.was ?? "")", size: 14),
            row([label("Name"), name]),
            row([
                label("Paths from"), popup(FlowConsole.choices(.source, in: config), form.from, "from") { $0.from = $1 ?? "*" },
                label("to"), popup(FlowConsole.choices(.sink, in: config), form.to, "to") { $0.to = $1 ?? "*" },
            ]),
            row([label("must pass"), popup(Array(FlowConsole.choices(.mark, in: config).dropFirst()), form.through ?? "", "through", none: mustNot) { $0.through = $1 }]),
            row([label("Message"), message]),
            row([
                button(form.was == nil ? "Add" : "Save", "requirement.form.save") { [weak self] in self?.saveRequirement() },
                button("Cancel", "requirement.form.cancel") { [weak self] in
                    self?.requirementForm = nil
                    self?.rebuild(keepScroll: true)
                },
            ]),
        ]
    }

    func saveRequirement() {
        guard let form = requirementForm else { return }
        let message = form.message.trimmingCharacters(in: .whitespaces)
        let requirement = FlowConfig.RequirementEntry(
            name: form.name.trimmingCharacters(in: .whitespaces), from: form.from, to: form.to,
            through: form.through, message: message.isEmpty ? nil : message
        )
        let said = form.was == nil ? "\(requirement.name) is added" : "\(requirement.name) is saved"
        if apply([.require(requirement, was: form.was)], said: said) {
            requirementForm = nil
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
            parts.append(button("Clear", "\(key).clear") { [weak self] in self?.clear(review) })
            views.append(row(parts))
            if !review.note.isEmpty { views.append(small(review.note)) }
            let fingerprint = small(review.fingerprint)
            fingerprint.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize - 1, weight: .regular)
            views.append(fingerprint)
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
        var views: [NSView] = [note(
            "How far a look goes in this folder, kept in [look] in its flow.toml. Bigger bounds find more, and take longer."
        )]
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

        views.append(heading("Yours, in every folder", size: 14))
        views.append(note("Kept in your config.toml, under [flow]."))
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

    // MARK: Making controls

    private func keep(_ run: @escaping (Any?) -> Void) -> SettingsAction {
        let action = SettingsAction(run)
        handlers.append(action)
        return action
    }

    private func register(_ view: NSView, _ name: String) {
        controls[name] = view
        view.identifier = NSUserInterfaceItemIdentifier("flow.console.\(name)")
    }

    private func button(_ title: String, _ name: String, _ run: @escaping () -> Void) -> NSButton {
        let action = keep { _ in run() }
        let button = NSButton(title: title, target: action, action: #selector(SettingsAction.fire(_:)))
        button.bezelStyle = .rounded
        register(button, name)
        return button
    }

    private func heading(_ text: String, size: CGFloat) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: size, weight: .semibold)
        return label
    }

    private func label(_ text: String) -> NSTextField {
        NSTextField(labelWithString: text)
    }

    private func small(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        label.textColor = .secondaryLabelColor
        return label
    }

    private func wrapping(_ text: String) -> NSTextField {
        let label = NSTextField(wrappingLabelWithString: text)
        label.preferredMaxLayoutWidth = 640
        label.isSelectable = true
        return label
    }

    private func note(_ text: String) -> NSTextField {
        let label = wrapping(text)
        label.textColor = .secondaryLabelColor
        return label
    }

    private func row(_ views: [NSView]) -> NSStackView {
        let row = NSStackView(views: views)
        row.orientation = .horizontal
        row.alignment = .firstBaseline
        row.spacing = 8
        return row
    }
}
