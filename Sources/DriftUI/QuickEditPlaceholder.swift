import AppKit

/// M0 spike (docs/spikes/quick-look.md): where the Quick Edit window will
/// be. It only shows which file was handed over, to prove the hand-off from
/// the Quick Look extension arrives. M6 replaces it with a real editor.
@MainActor
public final class QuickEditPlaceholder: NSWindowController {
    public init(path: String) {
        let window = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 640, height: 200),
            styleMask: [.titled, .closable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = "Quick Edit"
        window.titlebarAppearsTransparent = true
        window.isOpaque = false
        window.backgroundColor = .clear
        window.isReleasedWhenClosed = false
        window.level = .floating

        let glass = NSVisualEffectView()
        glass.material = .hudWindow
        glass.blendingMode = .behindWindow
        glass.state = .active
        window.contentView = glass

        let name = NSTextField(labelWithString: (path as NSString).lastPathComponent)
        name.font = Rice.mono(20, weight: .medium)
        name.textColor = Rice.text
        let detail = NSTextField(labelWithString: "Handed over from Quick Look. The editor arrives in M6.")
        detail.font = Rice.mono(12)
        detail.textColor = Rice.subtext
        let location = NSTextField(labelWithString: path)
        location.font = Rice.mono(11)
        location.textColor = Rice.subtext
        location.lineBreakMode = .byTruncatingMiddle

        let stack = NSStackView(views: [name, detail, location])
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        glass.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: glass.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: glass.centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: glass.leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: glass.trailingAnchor, constant: -24),
        ])

        super.init(window: window)
        window.center()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }
}
