import AppKit
import DriftCore

/// Transient lines over the document area. The underlying editor keeps
/// its document, selection, scroll position and undo stack throughout.
@MainActor
final class AgentWriting {
    weak var grid: NSView?
    private let view = NSView()
    private let caption = NSTextField(labelWithString: "")
    /// That the lines are a proposal, and what is still to happen.
    private let note = NSTextField(wrappingLabelWithString: "")
    private let code = NSTextView()
    private let scroll = NSScrollView()
    private var path = ""
    private var userScrolled = false
    private let marker = NSView()

    init() {
        caption.font = .systemFont(ofSize: 12, weight: .medium)
        caption.lineBreakMode = .byTruncatingMiddle
        note.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        note.isSelectable = false
        note.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let header = NSStackView(views: [caption, note])
        header.orientation = .vertical
        header.alignment = .leading
        header.spacing = 3
        header.edgeInsets = NSEdgeInsets(top: 8, left: 16, bottom: 8, right: 16)
        header.setHuggingPriority(.required, for: .vertical)
        caption.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.wantsLayer = true
        code.isEditable = false
        code.isSelectable = true
        code.isAutomaticLinkDetectionEnabled = false
        code.textContainerInset = NSSize(width: 14, height: 16)
        code.autoresizingMask = [.width]
        code.textContainer?.widthTracksTextView = true
        marker.wantsLayer = true
        marker.layer?.cornerRadius = 1.5
        marker.layer?.backgroundColor = NSColor.systemOrange.cgColor
        code.addSubview(marker)
        scroll.documentView = code
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        for child in [header, scroll] as [NSView] {
            child.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(child)
        }
        view.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            header.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            header.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            header.topAnchor.constraint(equalTo: view.topAnchor),
            scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            scroll.topAnchor.constraint(equalTo: header.bottomAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        NotificationCenter.default.addObserver(
            self, selector: #selector(manualScroll),
            name: NSScrollView.willStartLiveScrollNotification, object: scroll)
    }

    @objc private func manualScroll() { userScrolled = true }

    func clear() {
        view.removeFromSuperview()
        path = ""
        marker.isHidden = true
        code.string = ""
    }

    func restyle(_ theme: EditorTheme) {
        caption.font = .systemFont(ofSize: 12 * theme.scale, weight: .medium)
        note.font = .systemFont(ofSize: NSFont.smallSystemFontSize * theme.scale)
        code.font = theme.font
    }

    func render(_ frame: [String: Any], theme: EditorTheme, session: EngineSession?) {
        guard let grid, let parent = grid.superview, let name = frame["path"] as? String,
            let rows = frame["rows"] as? [[Any]], let kind = frame["kind"] as? String
        else { return }
        if view.superview == nil {
            parent.addSubview(view, positioned: .above, relativeTo: grid)
            NSLayoutConstraint.activate([
                view.leadingAnchor.constraint(equalTo: grid.leadingAnchor),
                view.trailingAnchor.constraint(equalTo: grid.trailingAnchor),
                view.topAnchor.constraint(equalTo: grid.topAnchor),
                view.bottomAnchor.constraint(equalTo: grid.bottomAnchor),
            ])
            parent.layoutSubtreeIfNeeded()
        }
        let moved = name != path
        if moved { userScrolled = false }
        path = name
        caption.stringValue = "\(kind)    /    \(name)"
        caption.textColor = theme.text
        note.stringValue = frame["note"] as? String ?? ""
        note.isHidden = note.stringValue.isEmpty
        note.textColor = theme.text
        // Cover the original document, including behind the preview header.
        let background = theme.background.withAlphaComponent(1)
        code.backgroundColor = background
        scroll.backgroundColor = background
        view.layer?.backgroundColor = background.cgColor
        let lines = NSMutableAttributedString()
        let style = NSMutableParagraphStyle()
        style.lineSpacing = 3
        style.headIndent = theme.font.maximumAdvancement.width * 9
        let focus = frame["focus"] as? Int
        var target = NSRange(location: 0, length: 0)
        var source = ""
        var mapping = [(NSRange, Int)]()
        var offset = 0
        for (index, row) in rows.enumerated() {
            guard row.count == 3, let number = row[0] as? Int,
                let sign = row[1] as? String, let text = row[2] as? String
            else { continue }
            let start = lines.length
            let color: NSColor = sign == "+" ? .systemGreen : sign == "-" ? .systemRed : theme.lineNumber
            let mark = String(format: "%5d  ", number) + sign + "  "
            lines.append(NSAttributedString(string: mark, attributes: [.foregroundColor: color]))
            let length = text.utf16.count
            mapping.append((NSRange(location: offset, length: length), lines.length - offset))
            source += text + "\n"
            offset += length + 1
            lines.append(NSAttributedString(string: text + "\n", attributes: [.foregroundColor: theme.text]))
            let span = NSRange(location: start, length: lines.length - start)
            if sign != " " {
                lines.addAttribute(
                    .backgroundColor, value: color.withAlphaComponent(focus == index ? 0.27 : 0.12), range: span
                )
            }
            if focus == index { target = span }
        }
        if let session, source.utf8.count <= 32768 {
            if let colors = try? session.syntaxRoles(of: source, like: name) {
                var line = 0
                for part in colors where theme.syntax.indices.contains(part.role.number) {
                    while line < mapping.count && NSMaxRange(mapping[line].0) < part.range.lowerBound {
                        line += 1
                    }
                    if line < mapping.count, part.range.lowerBound >= mapping[line].0.location,
                        part.range.upperBound <= NSMaxRange(mapping[line].0)
                    {
                        let range = NSRange(
                            location: part.range.lowerBound + mapping[line].1, length: part.range.count)
                        lines.addAttribute(
                            .foregroundColor, value: theme.syntax[part.role.number], range: range)
                    }
                }
            }
        }
        lines.addAttributes(
            [.font: theme.font, .paragraphStyle: style], range: NSRange(location: 0, length: lines.length))
        code.textStorage?.setAttributedString(lines)
        if !userScrolled { code.scrollRangeToVisible(target) }
        let animate = !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        // Follow actual text layout, including wrapped lines and variable font sizes.
        marker.isHidden = target.length == 0
        if target.length > 0, let layout = code.layoutManager, let container = code.textContainer {
            layout.ensureLayout(for: container)
            let end = NSMaxRange(target) - 1
            let glyph = layout.glyphIndexForCharacter(at: end)
            let rect = layout.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
            let frame = NSRect(x: 5, y: rect.minY + code.textContainerOrigin.y, width: 3, height: rect.height)
            if animate && !moved && !marker.frame.isEmpty {
                NSAnimationContext.runAnimationGroup { context in
                    context.duration = 0.08
                    marker.animator().frame = frame
                }
            } else {
                marker.frame = frame
            }
        }
        if animate, moved {
            let fade = CATransition()
            fade.type = .fade
            fade.duration = 0.14
            view.layer?.add(fade, forKey: "file")
        }
    }
}
