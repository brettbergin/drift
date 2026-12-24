import AppKit

/// An actionable item in a custom-drawn list. Keep its identity across redraws
/// so accessibility focus follows the item as its screen frame changes.
@MainActor
final class AccessibleItem: NSAccessibilityElement {
    // AppKit declares the press selector nonisolated. Only the main actor
    // configures the handler and accesses the view hierarchy.
    nonisolated(unsafe) var press: (@MainActor () -> Bool)?

    nonisolated override func accessibilityPerformPress() -> Bool {
        guard Thread.isMainThread, let action = press else { return false }
        return MainActor.assumeIsolated { action() }
    }

    func configure(in view: NSView, frame: CGRect, label: String, role: NSAccessibility.Role, selected: Bool) {
        setAccessibilityParent(view)
        setAccessibilityRole(role)
        setAccessibilityLabel(label)
        setAccessibilitySelected(selected)
        setAccessibilityEnabled(true)
        setAccessibilityFrameInParentSpace(frame)
    }
}
