import AppKit
import DriftCore

extension EditorWindowController {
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
            let current = currentTab.path ?? ""
            let relative = current.hasPrefix(root + "/") ? String(current.dropFirst(root.count + 1)) : ""
            let pane = ChatSheet(root: root, file: relative)
            pane.active = { [weak self] in self?.workspace?.root == root }
            pane.session = editorDocument.session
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
        chat.focus()
    }

    private func collapseChat() {
        guard !chatDock.isHidden else { return }
        window?.makeFirstResponder(editor)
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
final class ChatSheet: NSObject, NSTextFieldDelegate {
    let view = NSScrollView()
    var onCollapse: () -> Void = {}
    let provider = NSPopUpButton()
    let mode = NSPopUpButton()
    let model = NSPopUpButton()
    let reload = NSButton(title: "Load Models", target: nil, action: nil)
    var selectedModel: String? { model.indexOfSelectedItem > 0 ? model.titleOfSelectedItem : nil }
    let port = NSTextField(string: "1234")
    private let portLabel = NSTextField(labelWithString: "Port")
    private let providerIDs = ["copilot", "anthropic", "openai", "local"]
    let file = NSTextField()
    let source = NSButton(checkboxWithTitle: "Include committed source", target: nil, action: nil)
    let prompt = NSTextField()
    let transcript = NSTextView()
    let status = NSTextField(labelWithString: "Choose a provider and load models. Plan works offline.")
    let root: String
    var session: EngineSession?
    var didApply: () -> Void = {}
    private var buffers: ChatBuffers?
    private let selection = NSTextField()
    var active: () -> Bool = { true }
    private var exchange: ChatExchange?
    private var handoff: [String: Any]?
    private var reference = ""
    private var location = ""
    let sendButton = NSButton(title: "Send", target: nil, action: nil)
    private let referenceButton = NSButton(title: "View file", target: nil, action: nil)

    private let helper: URL

    init(root: String, file path: String, helper: URL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/drift-chat")) {
        self.helper = helper
        self.root = root
        super.init()
        view.translatesAutoresizingMaskIntoConstraints = false
        view.hasVerticalScroller = true
        view.autohidesScrollers = true
        view.scrollerStyle = .overlay
        view.backgroundColor = .windowBackgroundColor
        view.setAccessibilityLabel("Ask Drift")
        provider.addItems(withTitles: ["GitHub Copilot", "Anthropic", "OpenAI", "Local"])
        provider.target = self
        provider.action = #selector(changeProvider)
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
        prompt.placeholderString = "Ask a question about this project"
        prompt.setAccessibilityLabel("Question")
        prompt.target = self
        prompt.action = #selector(preview)
        transcript.isEditable = false
        transcript.isRichText = false
        transcript.isSelectable = true
        transcript.isVerticallyResizable = true
        transcript.autoresizingMask = [.width]
        transcript.textContainer?.widthTracksTextView = true
        transcript.textContainerInset = NSSize(width: 10, height: 10)
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.documentView = transcript
        scroll.borderType = .bezelBorder
        let heading = NSTextField(labelWithString: "Ask Drift")
        heading.font = .boldSystemFont(ofSize: 14)
        let dismiss = NSButton(title: "Hide", target: self, action: #selector(close))
        dismiss.toolTip = "Collapse chat"
        let reset = NSButton(title: "New Chat", target: self, action: #selector(clear))
        reset.toolTip = "Stop this request and clear the conversation and file selection"
        let title = NSStackView(views: [heading, NSView(), reset, dismiss])
        let folder = NSTextField(labelWithString: root)
        folder.toolTip = root
        folder.lineBreakMode = .byTruncatingMiddle
        folder.font = .systemFont(ofSize: 11)
        folder.textColor = .secondaryLabelColor
        status.lineBreakMode = .byWordWrapping
        status.maximumNumberOfLines = 3
        status.font = .systemFont(ofSize: 12)
        status.textColor = .secondaryLabelColor
        for field in [folder, file, prompt, selection, status] {
            field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        }
        for field in [file, prompt, selection, port] {
            field.usesSingleLineMode = true
            field.delegate = self
        }
        port.setAccessibilityLabel("Local server port")
        port.toolTip = "127.0.0.1 only. LM Studio uses 1234 and Ollama uses 11434."
        port.widthAnchor.constraint(equalToConstant: 66).isActive = true
        let row = NSStackView(views: [mode, provider, NSView(), reload])
        row.spacing = 4
        let server = NSStackView(views: [model, portLabel, port])
        port.isHidden = true
        portLabel.isHidden = true
        let paths = NSStackView(views: [source, NSView(), referenceButton])
        sendButton.target = self
        sendButton.action = #selector(send)
        referenceButton.target = self
        referenceButton.action = #selector(showReference)
        let controls = NSStackView(views: [
            NSButton(title: "Stop", target: self, action: #selector(stop)),
            NSButton(title: "Retry", target: self, action: #selector(preview)), NSView(),
            NSButton(title: "Preview", target: self, action: #selector(preview)), sendButton
        ])
        controls.spacing = 4
        for case let button as NSButton in controls.arrangedSubviews { button.controlSize = .small }
        selection.placeholderString = "Hunks or whole files, e.g. 1 3 F2"
        selection.setAccessibilityLabel("Hunks or file IDs to check")
        let stack = NSStackView(views: [title, folder, row, server, file, paths, scroll, status, prompt, selection, controls])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.edgeInsets = NSEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.documentView = stack
        let clip = view.contentView
        let fit = stack.heightAnchor.constraint(equalTo: clip.heightAnchor)
        fit.priority = .defaultLow
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: clip.topAnchor),
            stack.leadingAnchor.constraint(equalTo: clip.leadingAnchor),
            stack.widthAnchor.constraint(equalTo: clip.widthAnchor),
            stack.heightAnchor.constraint(greaterThanOrEqualTo: clip.heightAnchor),
            scroll.heightAnchor.constraint(greaterThanOrEqualToConstant: 100),
            fit,
        ])
        for child in stack.arrangedSubviews {
            child.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -24).isActive = true
        }
        referenceButton.isEnabled = false
        idle()
    }

    private func idle() {
        exchange = nil
        buffers = nil
        selection.isHidden = true
        selection.stringValue = ""
        transcript.isEditable = false
        sendButton.title = "Send"
        sendButton.isEnabled = false
        for field: NSControl in [file, prompt, provider, mode, reload, port, source] { field.isEnabled = true }
        model.isEnabled = model.numberOfItems > 1
    }

    private func append(_ text: String) {
        transcript.textStorage?.append(NSAttributedString(string: text, attributes: [
            .foregroundColor: NSColor.textColor, .font: NSFont.systemFont(ofSize: 13)
        ]))
        transcript.scrollToEndOfDocument(nil)
    }

    func setModels(_ ids: [String]) {
        let previous = selectedModel
        model.removeAllItems()
        model.addItem(withTitle: "Select model")
        model.addItems(withTitles: ids)
        if let previous, ids.contains(previous) { model.selectItem(withTitle: previous) }
        model.isEnabled = !ids.isEmpty
        reload.title = ids.isEmpty ? "Load Models" : "Refresh"
    }

    func controlTextDidChange(_ notification: Notification) {
        guard notification.object as? NSTextField === port else { return }
        stop(nil)
        setModels([])
        status.stringValue = "Load models from the new local port."
    }

    @objc func loadModels() {
        guard active(), exchange == nil, providerIDs.indices.contains(provider.indexOfSelectedItem) else { return }
        let service = providerIDs[provider.indexOfSelectedItem]
        var request: [String: Any] = ["list_models": service]
        if service == "local" { request["port"] = port.stringValue }
        let run = ChatExchange()
        exchange = run
        model.isEnabled = false
        reload.isEnabled = false
        status.stringValue = "Loading available models..."
        do {
            try run.start(helper: helper, root: root, draft: request) { [weak self, weak run] value in
                guard let self, let run, self.exchange === run else { return }
                guard self.active() else { self.clear(); return }
                self.idle()
                let ids = value["models"] as? [String] ?? []
                self.setModels(ids)
                self.status.stringValue = value["error"] as? String ?? (ids.isEmpty
                    ? "No models available. Check the provider and try again."
                    : "Loaded \(ids.count) models. Review your selection before sending.")
            }
        } catch {
            idle()
            status.stringValue = "The chat helper is unavailable."
        }
    }

    @objc func preview() {
        stop(nil)
        guard active() else { status.stringValue = "Workspace changed. Reopen Ask Drift."; return }
        guard mode.titleOfSelectedItem == "Plan" || selectedModel != nil else {
            status.stringValue = model.isEnabled ? "Select a model before previewing." : "Load models and choose one before previewing."
            return
        }
        if mode.titleOfSelectedItem == "Edit" || mode.titleOfSelectedItem == "Agent" {
            guard let session, let snapshot = try? ChatBuffers(session: session, root: root, paths: file.stringValue) else {
                status.stringValue = "Open clean, distinct UTF-8 files and preview again."
                return
            }
            buffers = snapshot
        }
        guard providerIDs.indices.contains(provider.indexOfSelectedItem) else { return }
        let service = providerIDs[provider.indexOfSelectedItem]
        let run = ChatExchange()
        exchange = run
        referenceButton.isEnabled = false
        var draft: [String: Any] = [
            "provider": service,
            "mode": mode.titleOfSelectedItem?.lowercased() ?? "ask", "model": selectedModel ?? "", "path": file.stringValue,
            "include_source": source.state == .on, "prompt": prompt.stringValue
        ]
        if service == "local" { draft["port"] = port.stringValue }
        if mode.titleOfSelectedItem == "Plan" {
            handoff = nil
        } else if let handoff {
            draft["handoff"] = handoff
        }
        status.stringValue = "Reading local policy..."
        for field: NSControl in [file, prompt, provider, mode, model, reload, port, source] { field.isEnabled = false }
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
        if let review = value["review"] as? String {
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
            append("\n\(checked)\n")
            sendButton.title = "Apply"
            sendButton.isEnabled = true
            status.stringValue = "Apply selected changes to open buffers? Undo in each tab."
        } else if let edits = value["edits"] as? [[String: String]] {
            if let changed = try? buffers?.apply(edits) {
                didApply()
                append("\nChanged buffers\n\(changed.joined(separator: "\n"))\n")
                status.stringValue = "Applied to \(changed.count) buffers. Review before saving."
            } else {
                status.stringValue = "Files changed or unavailable. Nothing applied."
            }
            idle()
        } else if let plan = value["plan"] as? String {
            transcript.string = plan
            transcript.isEditable = true
            sendButton.isEnabled = true
            sendButton.title = "Approve"
            status.stringValue = "Local plan. Edit the steps, then approve for review or stop to reject."
        } else if let text = value["handoff"] as? String {
            handoff = value
            transcript.string = text
            mode.selectItem(withTitle: "Ask")
            prompt.stringValue = "Review the approved plan."
            source.state = .off
            status.stringValue = "Plan approved locally. Preview again before sharing."
            idle()
        } else if let preview = value["preview"] as? String {
            selection.isHidden = true
            sendButton.title = "Send"
            append("\n\(preview)\n")
            reference = value["reference"] as? String ?? ""
            location = "\(value["path"] as? String ?? "") @ \(value["revision"] as? String ?? "")"
            referenceButton.isEnabled = !(value["path"] as? String ?? "").isEmpty
            status.stringValue = "Review above. Send shares this turn with \(provider.titleOfSelectedItem ?? "")."
            sendButton.isEnabled = true
        } else if let error = value["error"] as? String {
            append("\n" + error + "\n")
            status.stringValue = error
            idle()
        } else if let event = value["event"] as? [String: Any], let text = event["text"] as? String {
            append(text)
        } else if value["event"] as? String == "done" {
            status.stringValue = "Finished. Only the next preview is sent on a new turn."
            idle()
        }
    }

    @objc func send() {
        guard active(), sendButton.isEnabled else { clear(); return }
        sendButton.isEnabled = false
        if sendButton.title == "Check" {
            selection.isEnabled = false
            status.stringValue = "Checking selected edits against HEAD..."
            exchange?.approve(selection.stringValue)
            return
        }
        if sendButton.title == "Apply" {
            status.stringValue = "Rechecking permissions and buffers..."
            exchange?.apply()
            return
        }
        if transcript.isEditable {
            transcript.isEditable = false
            status.stringValue = "Checking the plan revision..."
            exchange?.approve(transcript.string)
            return
        }
        status.stringValue = "Waiting for \(provider.titleOfSelectedItem ?? "")..."
        append("\n")
        exchange?.send()
    }

    @objc func stop(_ sender: Any?) {
        exchange?.stop()
        idle()
        status.stringValue = "Stopped."
    }

    @objc private func changeProvider() {
        clear()
        setModels([])
        let local = provider.indexOfSelectedItem == providerIDs.firstIndex(of: "local")
        port.stringValue = "1234"
        port.isHidden = !local
        portLabel.isHidden = !local
        status.stringValue = local
            ? "Check the port and load models from 127.0.0.1."
            : "Provider changed. Load models and select new context."
    }

    @objc func clear() {
        file.stringValue = ""
        stop(nil)
        handoff = nil
        prompt.stringValue = ""
        reference = ""
        location = ""
        referenceButton.isEnabled = false
        source.state = .off
        transcript.string = ""
        status.stringValue = "Cleared."
    }

    @objc private func showReference() {
        append("\nSnapshot · \(location)\n\(reference)\n")
    }

    func focus() {
        if prompt.isEnabled { view.window?.makeFirstResponder(prompt) }
        else if !selection.isHidden && selection.isEnabled { view.window?.makeFirstResponder(selection) }
        else { view.window?.makeFirstResponder(transcript) }
    }

    func control(_: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(NSResponder.cancelOperation(_:)) else { return false }
        onCollapse()
        return true
    }

    @objc private func close() { onCollapse() }
}
