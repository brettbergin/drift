import AppKit
import DriftCore

/// What flow found, drawn as a graph: a box for each function a path
/// goes through, the functions that hold a source along the top and
/// what they reach under them, and a line for each hop.
///
/// It is as large as what it draws, and is meant to sit in a scroll
/// view. Choosing a box goes to its function.
@MainActor
public final class FlowCanvasView: NSView {
    /// How large a box is, and the room between boxes and around them
    /// all.
    static let box = NSSize(width: 176, height: 42)
    private static let across: CGFloat = 22
    private static let down: CGFloat = 44
    private static let edge: CGFloat = 20

    /// What is drawn.
    public var graph = FlowGraph([]) {
        didSet {
            layers = graph.layers
            fit()
        }
    }

    /// The graph's nodes by layer: where each is drawn follows.
    private var layers: [[Int]] = []

    public var theme: EditorTheme {
        didSet { needsDisplay = true }
    }

    /// Go to a function.
    var onChoose: ((FlowGraph.Node) -> Void)?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }

    /// How large what it draws is.
    var wanted: NSSize {
        let widest = layers.map(\.count).max() ?? 0
        return NSSize(
            width: 2 * Self.edge + CGFloat(widest) * Self.box.width + CGFloat(max(0, widest - 1)) * Self.across,
            height: 2 * Self.edge + CGFloat(layers.count) * Self.box.height + CGFloat(max(0, layers.count - 1)) * Self.down
        )
    }

    /// Makes the view as large as what it draws, and at least as large
    /// as the scroll view it is in.
    private func fit() {
        let wanted = wanted
        let least = enclosingScrollView?.contentSize ?? .zero
        setFrameSize(NSSize(width: max(wanted.width, least.width), height: max(wanted.height, least.height)))
        needsDisplay = true
    }

    override public func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        fit()
    }

    // MARK: Where things are

    /// Where node number `index` is drawn: in the row of its layer, in
    /// the order its layer has it.
    func nodeFrame(_ index: Int) -> CGRect {
        guard graph.nodes.indices.contains(index) else { return .zero }
        let layer = graph.nodes[index].layer
        guard layers.indices.contains(layer), let place = layers[layer].firstIndex(of: index) else { return .zero }
        return CGRect(
            x: Self.edge + CGFloat(place) * (Self.box.width + Self.across),
            y: Self.edge + CGFloat(layer) * (Self.box.height + Self.down),
            width: Self.box.width, height: Self.box.height
        )
    }

    /// What a click at `point` does: on a box, goes to its function.
    func click(at point: CGPoint) {
        guard let index = graph.nodes.indices.first(where: { nodeFrame($0).contains(point) }) else { return }
        onChoose?(graph.nodes[index])
    }

    override public func mouseDown(with event: NSEvent) {
        click(at: convert(event.locationInWindow, from: nil))
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    // MARK: Drawing

    /// The line for a hop from the box at `from` to the box at `to`:
    /// straight down from under one to over the other where that is
    /// the way, and round by the side where it is not.
    private func line(from: CGRect, to: CGRect) -> NSBezierPath {
        let path = NSBezierPath()
        if to.minY > from.maxY {
            let (start, end) = (CGPoint(x: from.midX, y: from.maxY), CGPoint(x: to.midX, y: to.minY))
            path.move(to: start)
            let bend = (end.y - start.y) / 2
            path.curve(
                to: end, controlPoint1: CGPoint(x: start.x, y: start.y + bend),
                controlPoint2: CGPoint(x: end.x, y: end.y - bend)
            )
        } else {
            // Across, or back up: out of one side and into the same
            // side of the other.
            let (start, end) = (CGPoint(x: from.maxX, y: from.midY), CGPoint(x: to.maxX, y: to.midY + 6))
            path.move(to: start)
            let out = max(start.x, end.x) + 26
            path.curve(to: end, controlPoint1: CGPoint(x: out, y: start.y), controlPoint2: CGPoint(x: out, y: end.y))
        }
        return path
    }

    override public func draw(_ dirty: NSRect) {
        theme.background.setFill()
        dirty.fill()
        // The lines first, so that the boxes are over their ends.
        for edge in graph.edges {
            let (from, to) = (nodeFrame(edge.from), nodeFrame(edge.to))
            let path = line(from: from, to: to)
            path.lineWidth = edge.paths > 1 ? 1.8 : 1.1
            // What is handed back is dashed, and what is only written
            // inside is dotted: a call is the plain line.
            switch edge.kind {
            case .calls: break
            case .returns: path.setLineDash([5, 3], count: 2, phase: 0)
            case .encloses: path.setLineDash([1.5, 3], count: 2, phase: 0)
            }
            theme.statusText.withAlphaComponent(0.85).setStroke()
            path.stroke()
            // Its head, where it arrives.
            let tip = to.minY > from.maxY ? CGPoint(x: to.midX, y: to.minY) : CGPoint(x: to.maxX, y: to.midY + 6)
            let head = NSBezierPath()
            if to.minY > from.maxY {
                head.move(to: tip)
                head.line(to: CGPoint(x: tip.x - 4, y: tip.y - 6))
                head.line(to: CGPoint(x: tip.x + 4, y: tip.y - 6))
            } else {
                head.move(to: tip)
                head.line(to: CGPoint(x: tip.x + 6, y: tip.y - 4))
                head.line(to: CGPoint(x: tip.x + 6, y: tip.y + 4))
            }
            head.close()
            theme.statusText.withAlphaComponent(0.85).setFill()
            head.fill()
        }
        let cutAtItsEnd = NSMutableParagraphStyle()
        cutAtItsEnd.lineBreakMode = .byTruncatingTail
        let cutAtItsStart = NSMutableParagraphStyle()
        cutAtItsStart.lineBreakMode = .byTruncatingHead
        for (index, node) in graph.nodes.enumerated() {
            let frame = nodeFrame(index)
            guard frame.intersects(dirty) else { continue }
            let box = NSBezierPath(roundedRect: frame, xRadius: 7, yRadius: 7)
            theme.background.blended(withFraction: 0.1, of: theme.text)?.setFill()
            box.fill()
            theme.divider.setStroke()
            box.lineWidth = 1
            box.stroke()
            // A bar down the side of a function that holds a source,
            // and down the other side of one that holds a sink.
            if node.hasSource {
                FlowListView.color(for: .source, in: theme).setFill()
                NSBezierPath(roundedRect: CGRect(x: frame.minX + 3, y: frame.minY + 6, width: 3, height: frame.height - 12), xRadius: 1.5, yRadius: 1.5).fill()
            }
            if node.hasSink {
                FlowListView.color(for: .sink, in: theme).setFill()
                NSBezierPath(roundedRect: CGRect(x: frame.maxX - 6, y: frame.minY + 6, width: 3, height: frame.height - 12), xRadius: 1.5, yRadius: 1.5).fill()
            }
            let inside = frame.insetBy(dx: 12, dy: 5)
            let title = NSAttributedString(string: node.title, attributes: [
                .font: Rice.mono(12), .foregroundColor: theme.text.withAlphaComponent(0.92), .paragraphStyle: cutAtItsEnd,
            ])
            let place = node.at.map { "\(node.file):\($0.line + 1)" } ?? node.file
            let file = NSAttributedString(string: place, attributes: [
                .font: Rice.mono(10), .foregroundColor: theme.statusText, .paragraphStyle: cutAtItsStart,
            ])
            title.draw(in: CGRect(x: inside.minX, y: inside.minY, width: inside.width, height: 16))
            file.draw(in: CGRect(x: inside.minX, y: inside.minY + 17, width: inside.width, height: 14))
        }
    }
}
