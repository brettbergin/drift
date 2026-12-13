import AppKit
import DriftCore

extension EditorWindowController {
    @objc public func showChat(_ sender: Any?) {
        guard let parent = window, let root = workspace?.root else {
            say("Open a Git repository before asking a question.")
            return
        }
        let current = currentTab.path ?? ""
        let relative = current.hasPrefix(root + "/") ? String(current.dropFirst(root.count + 1)) : ""
        let sheet = ChatSheet(root: root, file: relative)
        sheet.active = { [weak self] in self?.workspace?.root == root }
        sheet.session = editorDocument.session
        sheet.didApply = { [weak self] in self?.engineWasAskedFromOutside() }
        parent.beginSheet(sheet.window) { _ in sheet.stop(nil) }
    }
}

@MainActor
final class ChatSheet: NSObject {
    let window = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 680, height: 555),
                         styleMask: [.titled, .resizable], backing: .buffered, defer: false)
    let provider = NSPopUpButton()
    let mode = NSPopUpButton()
    let model = NSTextField()
    let port = NSTextField(string: "1234")
    private let portLabel = NSTextField(labelWithString: "Port")
    private let providerIDs = ["copilot", "anthropic", "openai", "local"]
    let file = NSTextField()
    let source = NSButton(checkboxWithTitle: "Include committed source", target: nil, action: nil)
    let prompt = NSTextField()
    let transcript = NSTextView()
    let status = NSTextField(labelWithString: "Preview the context before sending.")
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
        window.title = "Ask Drift"
        window.minSize = NSSize(width: 650, height: 430)
        provider.addItems(withTitles: ["GitHub Copilot", "Anthropic", "OpenAI", "Local"])
        provider.target = self
        provider.action = #selector(changeProvider)
        mode.addItems(withTitles: ["Ask", "Plan", "Edit", "Agent"])
        model.placeholderString = "Model ID"
        model.setAccessibilityLabel("Model ID")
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
        let heading = NSTextField(labelWithString: root)
        heading.lineBreakMode = .byTruncatingMiddle
        heading.font = .boldSystemFont(ofSize: 13)
        status.lineBreakMode = .byTruncatingTail
        status.textColor = .secondaryLabelColor
        port.setAccessibilityLabel("Local server port")
        port.toolTip = "127.0.0.1 only. LM Studio uses 1234 and Ollama uses 11434."
        port.widthAnchor.constraint(equalToConstant: 66).isActive = true
        let row = NSStackView(views: [mode, provider, model, portLabel, port])
        port.isHidden = true
        portLabel.isHidden = true
        let paths = NSStackView(views: [file, source])
        let dismiss = NSButton(title: "Close", target: self, action: #selector(close))
        dismiss.keyEquivalent = "\u{1b}"
        sendButton.target = self
        sendButton.action = #selector(send)
        referenceButton.target = self
        referenceButton.action = #selector(showReference)
        let controls = NSStackView(views: [
            dismiss, NSButton(title: "Clear", target: self, action: #selector(clear)),
            referenceButton, NSView(), NSButton(title: "Stop", target: self, action: #selector(stop)),
            NSButton(title: "Retry", target: self, action: #selector(preview)),
            NSButton(title: "Preview", target: self, action: #selector(preview)), sendButton
        ])
        selection.placeholderString = "Hunks or whole files, e.g. 1 3 F2"
        selection.setAccessibilityLabel("Hunks or file IDs to check")
        let stack = NSStackView(views: [heading, row, paths, scroll, status, prompt, selection, controls])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        guard let content = window.contentView else { return }
        content.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: content.topAnchor, constant: 18),
            stack.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -18),
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 18),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -18)
        ])
        for view in stack.arrangedSubviews { view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        window.initialFirstResponder = prompt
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
        for field: NSControl in [file, prompt, provider, mode, model, port, source] { field.isEnabled = true }
    }

    private func append(_ text: String) {
        transcript.textStorage?.append(NSAttributedString(string: text, attributes: [
            .foregroundColor: NSColor.textColor, .font: NSFont.systemFont(ofSize: 13)
        ]))
        transcript.scrollToEndOfDocument(nil)
    }

    @objc func preview() {
        stop(nil)
        guard active() else { status.stringValue = "Workspace changed. Reopen Ask Drift."; return }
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
            "mode": mode.titleOfSelectedItem?.lowercased() ?? "ask", "model": model.stringValue, "path": file.stringValue,
            "include_source": source.state == .on, "prompt": prompt.stringValue
        ]
        if service == "local" { draft["port"] = port.stringValue }
        if mode.titleOfSelectedItem == "Plan" {
            handoff = nil
        } else if let handoff {
            draft["handoff"] = handoff
        }
        status.stringValue = "Reading local policy..."
        for field: NSControl in [file, prompt, provider, mode, model, port, source] { field.isEnabled = false }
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
            window.makeFirstResponder(selection)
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
        model.stringValue = ""
        let local = provider.indexOfSelectedItem == providerIDs.firstIndex(of: "local")
        port.stringValue = "1234"
        port.isHidden = !local
        portLabel.isHidden = !local
        status.stringValue = local
            ? "Enter the model ID from your local server on 127.0.0.1."
            : "Provider changed. Select a model and new context."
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

    @objc private func close() {
        clear()
        window.sheetParent?.endSheet(window)
    }
}
