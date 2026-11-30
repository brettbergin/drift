import AppKit
import DriftCore

/// The M0 window: frosted glass, and one line of text that came from the
/// Rust engine. It exists to prove the build, the link, and the look.
@MainActor
public final class MainWindowController: NSWindowController {
    /// The frosted glass behind everything, as in ghostgrid.
    public let glass = NSVisualEffectView()
    /// Shows the engine's version; `--smoke` reads it back.
    public let engineLabel = NSTextField(labelWithString: "")

    public init() {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 960, height: 600),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = "drift"
        window.titlebarAppearsTransparent = true
        window.tabbingMode = .disallowed
        window.isOpaque = false
        window.backgroundColor = .clear
        window.minSize = NSSize(width: 480, height: 320)
        window.isReleasedWhenClosed = false

        glass.material = .hudWindow
        glass.blendingMode = .behindWindow
        glass.state = .active
        window.contentView = glass

        let name = NSTextField(labelWithString: "drift")
        name.font = Rice.mono(44, weight: .medium)
        name.textColor = Rice.text

        engineLabel.stringValue = "engine \(Engine.version)"
        engineLabel.font = Rice.mono(14)
        engineLabel.textColor = Rice.subtext

        let stack = NSStackView(views: [name, engineLabel])
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        glass.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: glass.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: glass.centerYAnchor),
        ])

        super.init(window: window)
        window.center()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }
}
