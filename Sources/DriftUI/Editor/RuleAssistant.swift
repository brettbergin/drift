import AppKit
import DriftCore

/// An independent, disposable review in the chat sidebar. The chat draft,
/// transcript and attachments never enter this exchange.
@MainActor
final class RuleAssistant: NSObject {
    let view = NSStackView()
    let goal = NSTextField()
    private let path = NSTextField()
    private let result = NSTextView()
    private let message = NSTextField(wrappingLabelWithString: "")
    private let alternatives = NSPopUpButton()
    private let action = NSButton()
    private let cancel = NSButton()
    private let ask = NSButton()
    private let scan = NSButton()
    private weak var host: ChatSheet?
    private var run: ChatExchange?
    private var pending: RulePreview?
    private var sending = false
    private let helper: URL

    init(_ sheet: ChatSheet, helper: URL) {
        self.helper = helper
        self.host = sheet
        super.init()
        view.orientation = .vertical
        view.alignment = .leading
        view.spacing = 8
        view.edgeInsets = NSEdgeInsets(top: 10, left: 12, bottom: 10, right: 12)
        let title = NSTextField(labelWithString: "Rules")
        title.font = .boldSystemFont(ofSize: 15)
        let back = NSButton(title: "Back to Chat", target: self, action: #selector(close))
        let manage = NSButton(title: "Manage Rules", target: self, action: #selector(manageRules))
        let patterns = NSButton(title: "Capabilities", target: self, action: #selector(openPatterns))
        let header = NSStackView(views: [title, NSView(), back])
        let links = NSStackView(views: [manage, patterns, NSView()])
        let query = NSStackView(views: [scan, ask, NSView(), cancel])
        for (button, name, selector) in [(scan,"Scan locally",#selector(load)), (ask,"Ask model",#selector(compare)),
                                           (cancel,"Stop",#selector(stop)), (action,"Simulate",#selector(proceed))] {
            button.title = name
            button.target = self
            button.action = selector
        }
        for button in [back, manage, patterns, scan, ask, cancel] { button.controlSize = .small }
        path.placeholderString = "Scope lookup · optional project path"
        path.setAccessibilityLabel("Path for effective rules")
        goal.placeholderString = "e.g. Standardize our logging"
        goal.setAccessibilityLabel("Ask the model about a project standard")
        goal.target = self
        goal.action = #selector(compare)
        message.font = .systemFont(ofSize: 12)
        message.textColor = .secondaryLabelColor
        result.isEditable = false
        result.isSelectable = true
        result.font = .systemFont(ofSize: 13)
        result.autoresizingMask = [.width]
        result.textContainer?.widthTracksTextView = true
        result.textContainerInset = NSSize(width: 7, height: 8)
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = result
        scroll.heightAnchor.constraint(greaterThanOrEqualToConstant: 60).isActive = true
        alternatives.cell?.lineBreakMode = .byTruncatingMiddle
        alternatives.setAccessibilityLabel("Implementation to simulate")
        action.bezelColor = .controlAccentColor
        for item: NSView in [header, links, path, goal, query, message, scroll, alternatives, action] {
            item.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            view.addArrangedSubview(item)
            item.widthAnchor.constraint(equalTo: view.widthAnchor, constant: -24).isActive = true
        }
        view.isHidden = true
        reset()
    }

    private let zoom = ControlZoom()

    func restyle(_ scale: CGFloat) {
        zoom.apply(scale, to: view)
        result.font = .systemFont(ofSize: 13 * scale)
    }

    func open() {
        guard let host else { return }
        host.chatView.isHidden = true
        view.isHidden = false
        path.stringValue = host.currentFile() ?? ""
        load()
        view.window?.makeFirstResponder(goal)
    }

    @objc func close() {
        reset()
        result.string = ""
        goal.stringValue = ""
        path.stringValue = ""
        view.isHidden = true
        host?.chatView.isHidden = false
        host?.focus()
    }

    @objc private func manageRules() { host?.manageRules() }
    @objc private func openPatterns() { host?.openPatterns() }
    @objc private func load() { start("") }
    @objc private func compare() {
        let question = goal.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !question.isEmpty else { message.stringValue = "Describe the convention you want to enforce."; return }
        guard host?.selectedModel != nil else { message.stringValue = "Load a model in chat first, or choose an implementation locally."; return }
        start(question)
    }

    private func reset() {
        run?.stop()
        run = nil
        pending = nil
        sending = false
        alternatives.removeAllItems()
        alternatives.isHidden = true
        action.isHidden = true
        cancel.isHidden = true
    }

    @objc private func stop() {
        reset()
        message.stringValue = "Stopped. No rule was changed."
    }

    private func start(_ question: String) {
        guard let host, host.active() else { return }
        reset()
        let exchange = ChatExchange()
        run = exchange
        cancel.isHidden = false
        message.stringValue = "Scanning the latest commit…"
        result.string = ""
        var request = ["path": path.stringValue, "goal": question, "model": host.selectedModel ?? "", "provider": host.destination.rawValue]
        if host.destination == .local { request["port"] = String(host.localPort) }
        do {
            try exchange.start(helper: helper, root: host.root, draft: ["rules": request]) { [weak self, weak exchange] value in
                guard let self, let exchange, self.run === exchange else { return }
                guard self.host?.active() == true else { self.close(); return }
                self.receive(value)
            }
        } catch {
            reset()
            message.stringValue = "The rule scan could not start. Open Manage Rules to inspect this project."
        }
    }

    private func receive(_ value: [String: Any]) {
        if let report = value["report"] as? String {
            if let preview = value["preview"] as? String {
                sending = true
                message.stringValue = "Review the request below. Send shares the listed project metadata with the selected model."
                result.string = preview + "\n\nLocal only\n" + report
                action.title = "Send to Model"
                action.isHidden = false
            } else {
                result.string = report
                let names = value["choices"] as? [String] ?? []
                if names.isEmpty { reset() }
                else {
                    alternatives.addItems(withTitles: names)
                    alternatives.isHidden = false
                    action.title = "Simulate"
                    action.isHidden = false
                }
                message.stringValue = names.isEmpty ? "No new standards found." : "Choose a standard below or ask the model to compare implementations."
            }
        } else if let report = value["proposal"] as? String,
                  let data = try? JSONSerialization.data(withJSONObject: value),
                  let proposal = try? JSONDecoder().decode(RulePreview.self, from: data) {
            reset()
            result.string = report
            pending = proposal
            message.stringValue = "Pending review · No changes made"
            action.title = "Review in Rules"
            action.isHidden = false
        } else {
            reset()
            message.stringValue = value["error"] as? String ?? "Could not read this proposal. Scan again."
        }
        result.scrollRangeToVisible(NSRange(location: 0, length: 0))
    }

    @objc private func proceed() {
        guard let host, host.active() else { close(); return }
        if let pending {
            reset()
            message.stringValue = "Check the working folder and approve the exact change in Capabilities."
            host.reviewRule(pending)
            return
        }
        guard let run else { return }
        action.isHidden = true
        alternatives.isHidden = true
        if sending {
            message.stringValue = "Comparing implementations…"
            run.send()
        } else {
            message.stringValue = "Simulating this rule…"
            run.chooseStandard(alternatives.indexOfSelectedItem + 1)
        }
    }
}
