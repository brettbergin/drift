import AppKit

/// A line of text that goes somewhere when it is clicked: a row of the
/// console that would otherwise be a borderless button. Thousands of
/// buttons are more than a window can make (each is a little view graph
/// of its own on this macOS, and the graph has an end); text is not.
@MainActor
final class ClickLabel: NSTextField {
    /// What a click does.
    var onClick: (() -> Void)?

    convenience init(_ text: String, wraps: Bool = false, width: CGFloat = 0, _ onClick: @escaping () -> Void) {
        if wraps {
            self.init(wrappingLabelWithString: text)
            preferredMaxLayoutWidth = width
            isSelectable = false
        } else {
            self.init(labelWithString: text)
        }
        self.onClick = onClick
        textColor = .linkColor
        setAccessibilityRole(.button)
    }

    override var acceptsFirstResponder: Bool { menu != nil }

    override func keyDown(with event: NSEvent) {
        if let menu, event.keyCode == 109, event.modifierFlags.contains(.shift) {
            menu.popUp(positioning: nil, at: NSPoint(x: 8, y: bounds.midY), in: self)
        } else if event.specialKey == .enter || event.specialKey == .carriageReturn {
            onClick?()
        } else { super.keyDown(with: event) }
    }

    override func mouseDown(with _: NSEvent) {
        onClick?()
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: .pointingHand)
    }

    override func accessibilityPerformPress() -> Bool {
        onClick?()
        return onClick != nil
    }

    /// Does what a click does. For tests, and for the keyboard.
    func click() {
        onClick?()
    }
}
