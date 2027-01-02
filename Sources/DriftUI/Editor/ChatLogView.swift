import AppKit

/// The history drawer only sends local management operations to drift-chat.
@MainActor
final class ChatLogView: NSObject {
    let stack = NSStackView()
    let toggle = NSButton(title: "History", target: nil, action: nil)
    let recall = NSButton(checkboxWithTitle: "Share matching chats with next Ask", target: nil, action: nil)
    private let query = NSSearchField()
    private let archived = NSButton(checkboxWithTitle: "Archived", target: nil, action: nil)
    private let previous = NSButton(title: "‹", target: nil, action: nil)
    private let next = NSButton(title: "›", target: nil, action: nil)
    private var offset = 0
    var request: ([String: Any]) -> Void = { _ in }

    override init() {
        super.init()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 4
        stack.isHidden = true
        query.placeholderString = "Search this project"
        query.sendsWholeSearchString = true
        query.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        previous.setAccessibilityLabel("Previous chats")
        next.setAccessibilityLabel("More chats")
        toggle.toolTip = "Browse local chats for this project"
        recall.toolTip = "Include relevant excerpts from active and archived chats with the next message. Use Preview to inspect them."
        for (button, action) in [(previous, #selector(back)), (next, #selector(forward)),
                                 (archived, #selector(find))] {
            button.target = self
            button.action = action
            button.controlSize = .small
        }
        query.target = self
        query.action = #selector(find)
        addRow([query, archived, previous, next])
    }

    private let zoom = ControlZoom()
    private var scale: CGFloat = 1

    func restyle(_ scale: CGFloat) {
        self.scale = scale
        zoom.apply(scale, to: stack)
        zoom.apply(scale, to: recall)
    }

    private func addRow(_ views: [NSView]) {
        let row = NSStackView(views: views)
        zoom.apply(scale, to: row)
        row.spacing = 4
        stack.addArrangedSubview(row)
        row.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
    }

    func busy(_ running: Bool) {
        toggle.isEnabled = !running
        recall.isEnabled = !running
        for case let row as NSStackView in stack.arrangedSubviews {
            for case let field as NSControl in row.arrangedSubviews { field.isEnabled = !running }
        }
    }

    func show() {
        stack.isHidden.toggle()
        if !stack.isHidden { find() }
    }

    @objc private func find() { offset = 0; run("list") }
    @objc private func back() { offset = max(0, offset - 5); run("list") }
    @objc private func forward() { offset += 5; run("list") }
    @objc private func open(_ sender: NSButton) { run("open", sender.tag) }
    @objc private func archive(_ sender: NSButton) { run(archived.state == .on ? "restore" : "archive", sender.tag) }
    @objc private func deleteChat(_ sender: NSButton) {
        let alert = NSAlert()
        alert.messageText = "Permanently delete chat #\(sender.tag)?"
        alert.informativeText = "This removes its saved messages from this Mac. You can’t undo this."
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Delete").hasDestructiveAction = true
        if alert.runModal() == .alertSecondButtonReturn { run("delete", sender.tag) }
    }

    private func run(_ action: String, _ id: Int = 0) {
        request(["action": action, "id": id, "confirmed": action == "delete", "query": query.stringValue,
                 "archived": archived.state == .on, "offset": offset])
    }

    func display(_ rows: [[String: Any]], more: Bool, current: Int?) {
        for row in stack.arrangedSubviews.dropFirst() { row.removeFromSuperview() }
        previous.isHidden = offset == 0
        next.isHidden = !more
        if rows.isEmpty { addRow([NSTextField(labelWithString: "No chats on this page.")]) }
        for item in rows {
            guard let id = item["id"] as? Int, let title = item["title"] as? String else { continue }
            let prefix = id == current ? "● " : ""
            let button = NSButton(title: "\(prefix)#\(id)  \(title)", target: self, action: #selector(open))
            button.isBordered = false
            button.alignment = .left
            button.cell?.lineBreakMode = .byTruncatingTail
            button.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            button.setContentHuggingPriority(.defaultLow, for: .horizontal)
            let date = Date(timeIntervalSince1970: item["touched"] as? Double ?? 0)
            button.toolTip = "\(title)\n\(item["count"] as? Int ?? 0) turns · \(date.formatted())"
            let archive = NSButton(title: archived.state == .on ? "Restore" : "Archive", target: self, action: #selector(archive(_:)))
            let delete = NSButton(title: "Delete", target: self, action: #selector(deleteChat(_:)))
            delete.isHidden = item["eligible"] as? Bool != true
            for control in [button, archive, delete] { control.tag = id; control.controlSize = .small }
            addRow([button, NSView(), archive, delete])
        }
    }
}
