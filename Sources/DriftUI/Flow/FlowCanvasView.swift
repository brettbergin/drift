import AppKit
import DriftCore

/// What flow found, drawn as a graph: a box for each function a path
/// goes through, the functions that hold a source along the top and
/// what they reach under them, and a line for each hop.
///
/// One path is picked out: the one the list is on. Its boxes and lines
/// are drawn strongly and the rest dimmed, and the step the list is at
/// is drawn in the caret's color: a box for a source or a sink, a line
/// for a hop.
///
/// It is as large as what it draws, and is meant to sit in a scroll
/// view. Choosing a box goes to its function, and choosing a line to
/// the hop that makes it. With the keyboard, the arrows step along the
/// path, and Escape gives the editor the keyboard.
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
        didSet { fit() }
    }

    /// The path that is picked out, and the step of it that is come
    /// to, if one is.
    struct Picked: Equatable {
        var path: Int
        var step: Int?
    }

    /// How strongly a box or a line is drawn.
    enum Emphasis: Equatable {
        /// No path is picked out: everything is drawn alike.
        case plain
        /// Of the path that is picked out.
        case lit
        /// Where the step that is come to is.
        case current
        /// Not of the path that is picked out.
        case dim
    }

    /// Which path is picked out. It is told from the others only as
    /// far as the graph has it: a number the graph has no path for
    /// picks nothing out.
    var picked: Picked? {
        didSet {
            guard picked != oldValue else { return }
            needsDisplay = true
            if let spot = currentSpot { scrollToVisible(frame(of: spot).insetBy(dx: -Self.edge, dy: -Self.edge)) }
        }
    }

    /// Go to a function.
    var onChoose: ((FlowGraph.Node) -> Void)?
    /// Go to a hop: hop number `hop` of path number `path`.
    var onChooseHop: ((_ path: Int, _ hop: Int) -> Void)?
    /// Step along the path: forward by one, or back.
    var onWalk: ((Int) -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?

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
            width: (2 * Self.edge + CGFloat(widest) * Self.box.width + CGFloat(max(0, widest - 1)) * Self.across) * theme.scale,
            height: (2 * Self.edge + CGFloat(layers.count) * Self.box.height + CGFloat(max(0, layers.count - 1)) * Self.down) * theme.scale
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
            x: (Self.edge + CGFloat(place) * (Self.box.width + Self.across)) * theme.scale,
            y: (Self.edge + CGFloat(layer) * (Self.box.height + Self.down)) * theme.scale,
            width: Self.box.width * theme.scale, height: Self.box.height * theme.scale
        )
    }

    /// The line of a hop as it is drawn: a curve from one point to
    /// another, bent toward two more.
    struct Curve {
        var start: CGPoint
        var end: CGPoint
        var first: CGPoint
        var second: CGPoint
        /// Whether it goes down from under one box to over another,
        /// and not round by the side.
        var down: Bool

        /// The point `along` it, from 0 at its start to 1 at its end.
        func point(_ along: CGFloat) -> CGPoint {
            let left = 1 - along
            let (a, b, c, d) = (left * left * left, 3 * left * left * along, 3 * left * along * along, along * along * along)
            return CGPoint(
                x: a * start.x + b * first.x + c * second.x + d * end.x,
                y: a * start.y + b * first.y + c * second.y + d * end.y
            )
        }

        /// How far `point` is from the nearest of it.
        func distance(to point: CGPoint) -> CGFloat {
            (0...32).map { step -> CGFloat in
                let on = self.point(CGFloat(step) / 32)
                return hypot(on.x - point.x, on.y - point.y)
            }.min() ?? .infinity
        }
    }

    /// The line for line number `index`: straight down from under one
    /// box to over the other where that is the way, and round by the
    /// side where it is not.
    func curve(_ index: Int) -> Curve? {
        guard graph.edges.indices.contains(index) else { return nil }
        let (from, to) = (nodeFrame(graph.edges[index].from), nodeFrame(graph.edges[index].to))
        if to.minY > from.maxY {
            let (start, end) = (CGPoint(x: from.midX, y: from.maxY), CGPoint(x: to.midX, y: to.minY))
            let bend = (end.y - start.y) / 2
            return Curve(
                start: start, end: end, first: CGPoint(x: start.x, y: start.y + bend),
                second: CGPoint(x: end.x, y: end.y - bend), down: true
            )
        }
        // Across, or back up: out of one side and into the same side
        // of the other.
        let (start, end) = (CGPoint(x: from.maxX, y: from.midY), CGPoint(x: to.maxX, y: to.midY + 6))
        let out = max(start.x, end.x) + 26
        return Curve(
            start: start, end: end, first: CGPoint(x: out, y: start.y), second: CGPoint(x: out, y: end.y), down: false
        )
    }

    /// The middle of line number `index`.
    func edgeMiddle(_ index: Int) -> CGPoint {
        curve(index)?.point(0.5) ?? .zero
    }

    /// How near a line a click has to be to be on it.
    private static let reach: CGFloat = 6

    /// The line at `point`, if one is near enough: the nearest, and of
    /// two as near, one of the path that is picked out.
    func edge(at point: CGPoint) -> Int? {
        let near = graph.edges.indices.compactMap { index -> (index: Int, far: CGFloat, dim: Bool)? in
            guard let far = curve(index)?.distance(to: point), far <= Self.reach else { return nil }
            return (index, far, emphasis(ofEdge: index) == .dim)
        }
        return near.min { ($0.dim ? 1 : 0, $0.far) < ($1.dim ? 1 : 0, $1.far) }?.index
    }

    /// Where something of the graph is drawn: a box, or the box round
    /// a line.
    private func frame(of spot: FlowGraph.Spot) -> CGRect {
        switch spot {
        case let .node(index):
            return nodeFrame(index)
        case let .edge(index):
            guard let curve = curve(index) else { return .zero }
            return CGRect(
                x: min(curve.start.x, curve.end.x), y: min(curve.start.y, curve.end.y),
                width: abs(curve.end.x - curve.start.x), height: abs(curve.end.y - curve.start.y)
            )
        }
    }

    // MARK: The path that is picked out

    /// The way through the graph of the path that is picked out.
    private var trail: FlowGraph.Trail? {
        picked.flatMap { graph.trail(of: $0.path) }
    }

    /// Where the step that is come to is.
    private var currentSpot: FlowGraph.Spot? {
        guard let step = picked?.step else { return nil }
        return trail?.spot(ofStep: step)
    }

    /// How strongly box number `index` is drawn.
    func emphasis(ofNode index: Int) -> Emphasis {
        guard let trail else { return .plain }
        if currentSpot == .node(index) { return .current }
        return trail.nodes.contains(index) ? .lit : .dim
    }

    /// How strongly line number `index` is drawn.
    func emphasis(ofEdge index: Int) -> Emphasis {
        guard let trail else { return .plain }
        if currentSpot == .edge(index) { return .current }
        return trail.edges.contains(index) ? .lit : .dim
    }

    // MARK: Acting

    /// What a click at `point` does: on a box, goes to its function;
    /// on a line, to the hop that makes it, of the path that is picked
    /// out if that path has one there and of the first that has if
    /// not.
    func click(at point: CGPoint) {
        if let index = graph.nodes.indices.first(where: { nodeFrame($0).contains(point) }) {
            onChoose?(graph.nodes[index])
        } else if let edge = edge(at: point), let made = graph.hop(of: edge, preferring: picked?.path) {
            onChooseHop?(made.path, made.hop)
        }
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        click(at: convert(event.locationInWindow, from: nil))
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public var acceptsFirstResponder: Bool { true }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .downArrow, .rightArrow: onWalk?(1)
        case .upArrow, .leftArrow: onWalk?(-1)
        default:
            if event.keyCode == 53 {
                onLeave?()
            } else {
                super.keyDown(with: event)
            }
        }
    }

    // MARK: Drawing

    /// How much of its color something drawn with `emphasis` keeps.
    private func strength(_ emphasis: Emphasis) -> CGFloat {
        emphasis == .dim ? 0.3 : 1
    }

    private func draw(edge index: Int, as emphasis: Emphasis) {
        guard let curve = curve(index) else { return }
        let edge = graph.edges[index]
        let path = NSBezierPath()
        path.move(to: curve.start)
        path.curve(to: curve.end, controlPoint1: curve.first, controlPoint2: curve.second)
        // What is handed back is dashed, and what is only written
        // inside is dotted: a call is the plain line.
        switch edge.kind {
        case .calls: break
        case .returns: path.setLineDash([5, 3], count: 2, phase: 0)
        case .encloses: path.setLineDash([1.5, 3], count: 2, phase: 0)
        }
        let color: NSColor
        switch emphasis {
        case .plain:
            path.lineWidth = edge.paths > 1 ? 1.8 : 1.1
            color = theme.statusText.withAlphaComponent(0.85)
        case .dim:
            path.lineWidth = edge.paths > 1 ? 1.8 : 1.1
            color = theme.statusText.withAlphaComponent(0.85 * strength(.dim))
        case .lit:
            path.lineWidth = 2
            color = theme.text.withAlphaComponent(0.92)
        case .current:
            path.lineWidth = 2.6
            color = theme.caret
        }
        color.setStroke()
        path.stroke()
        // Its head, where it arrives.
        let tip = curve.end
        let reach: CGFloat = emphasis == .lit || emphasis == .current ? 1.5 : 0
        let head = NSBezierPath()
        head.move(to: tip)
        if curve.down {
            head.line(to: CGPoint(x: tip.x - 4 - reach, y: tip.y - 6 - reach))
            head.line(to: CGPoint(x: tip.x + 4 + reach, y: tip.y - 6 - reach))
        } else {
            head.line(to: CGPoint(x: tip.x + 6 + reach, y: tip.y - 4 - reach))
            head.line(to: CGPoint(x: tip.x + 6 + reach, y: tip.y + 4 + reach))
        }
        head.close()
        color.setFill()
        head.fill()
    }

    override public func draw(_ dirty: NSRect) {
        theme.background.setFill()
        dirty.fill()
        // The lines first, so that the boxes are over their ends; and
        // of the lines, those of the path that is picked out last, so
        // that they are over the rest.
        let order: [Emphasis] = [.dim, .plain, .lit, .current]
        for emphasis in order {
            for index in graph.edges.indices where self.emphasis(ofEdge: index) == emphasis {
                draw(edge: index, as: emphasis)
            }
        }
        let cutAtItsEnd = NSMutableParagraphStyle()
        cutAtItsEnd.lineBreakMode = .byTruncatingTail
        let cutAtItsStart = NSMutableParagraphStyle()
        cutAtItsStart.lineBreakMode = .byTruncatingHead
        for (index, node) in graph.nodes.enumerated() {
            let frame = nodeFrame(index)
            guard frame.intersects(dirty) else { continue }
            let emphasis = emphasis(ofNode: index)
            let strength = strength(emphasis)
            let box = NSBezierPath(roundedRect: frame, xRadius: 7, yRadius: 7)
            theme.background.blended(withFraction: emphasis == .dim ? 0.04 : 0.1, of: theme.text)?.setFill()
            box.fill()
            switch emphasis {
            case .plain, .dim:
                theme.divider.withAlphaComponent(theme.divider.alphaComponent * strength).setStroke()
                box.lineWidth = 1
            case .lit:
                theme.text.withAlphaComponent(0.7).setStroke()
                box.lineWidth = 1.5
            case .current:
                theme.caret.setStroke()
                box.lineWidth = 2.5
            }
            box.stroke()
            // A bar down the side of a function that holds a source,
            // and down the other side of one that holds a sink.
            if node.hasSource {
                FlowListView.color(for: .source, in: theme).withAlphaComponent(strength).setFill()
                NSBezierPath(roundedRect: CGRect(x: frame.minX + 3, y: frame.minY + 6, width: 3, height: frame.height - 12), xRadius: 1.5, yRadius: 1.5).fill()
            }
            if node.hasSink {
                FlowListView.color(for: .sink, in: theme).withAlphaComponent(strength).setFill()
                NSBezierPath(roundedRect: CGRect(x: frame.maxX - 6, y: frame.minY + 6, width: 3, height: frame.height - 12), xRadius: 1.5, yRadius: 1.5).fill()
            }
            let inside = frame.insetBy(dx: 12 * theme.scale, dy: 5 * theme.scale)
            let title = NSAttributedString(string: node.title, attributes: [
                .font: theme.mono(12), .foregroundColor: theme.text.withAlphaComponent(0.92 * strength), .paragraphStyle: cutAtItsEnd,
            ])
            let place = node.at.map { "\(node.file):\($0.line + 1)" } ?? node.file
            let file = NSAttributedString(string: place, attributes: [
                .font: theme.mono(10), .foregroundColor: theme.statusText.withAlphaComponent(strength), .paragraphStyle: cutAtItsStart,
            ])
            title.draw(in: CGRect(x: inside.minX, y: inside.minY, width: inside.width, height: 16 * theme.scale))
            file.draw(in: CGRect(x: inside.minX, y: inside.minY + 17 * theme.scale, width: inside.width, height: 14 * theme.scale))
        }
    }
}
