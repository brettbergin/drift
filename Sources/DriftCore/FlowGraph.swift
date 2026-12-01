/// What flow found, as a graph to draw: a node for each function a
/// path goes through, and a line for each hop between two of them.
///
/// Paths that go through the same function share its node. A node is
/// as far down (its `layer`) as the shortest way to it from a function
/// that holds a source, so sources are at the top and what they reach
/// is under them.
public struct FlowGraph: Equatable, Sendable {
    /// A function, or the top of a file.
    public struct Node: Equatable, Sendable {
        public var file: String
        /// The function's name: empty for one with no name, nil for
        /// the top of the file.
        public var function: String?
        /// Where the function is. Nil for the top of a file.
        public var at: Flow.Place?
        /// How many hops it is from the nearest source.
        public var layer: Int
        /// Whether a path starts in it, and whether one ends in it.
        public var hasSource: Bool
        public var hasSink: Bool

        /// What to call it.
        public var title: String {
            function == nil ? "the top of \(file)" : Flow.named(function)
        }

        /// Whether this is the function that is `function` of `file`,
        /// at `at`. A function is told from another by where it is:
        /// two may have one name, and some have none.
        fileprivate func isThe(_ function: String?, of file: String, at: Flow.Place?) -> Bool {
            self.file == file && self.function == function && self.at?.start == at?.start
        }
    }

    /// A hop that one path or more makes between two nodes, the way
    /// the data goes.
    public struct Edge: Equatable, Sendable {
        public var from: Int
        public var to: Int
        public var kind: Flow.HopKind
        /// How many paths make it.
        public var paths: Int
    }

    public private(set) var nodes: [Node] = []
    public private(set) var edges: [Edge] = []

    /// The node for a function, made if this is the first that is seen
    /// of it. The top of a file is nowhere in particular.
    private mutating func node(_ function: String?, of file: String, at: Flow.Place?) -> Int {
        let at = function == nil ? nil : at
        if let known = nodes.firstIndex(where: { $0.isThe(function, of: file, at: at) }) { return known }
        nodes.append(Node(file: file, function: function, at: at, layer: 0, hasSource: false, hasSink: false))
        return nodes.count - 1
    }

    public init(_ paths: [Flow.Path]) {
        for path in paths {
            var here = node(path.source.function, of: path.source.file, at: path.source.functionAt)
            nodes[here].hasSource = true
            for hop in path.hops {
                let next = node(hop.to, of: hop.toFile, at: hop.toAt)
                if let known = edges.firstIndex(where: { $0.from == here && $0.to == next && $0.kind == hop.kind }) {
                    edges[known].paths += 1
                } else {
                    edges.append(Edge(from: here, to: next, kind: hop.kind, paths: 1))
                }
                here = next
            }
            nodes[here].hasSink = true
        }
        // Each node as far down as the shortest way to it from a
        // source: the sources first, then what they reach, and so on.
        var layer: [Int?] = nodes.map { $0.hasSource ? 0 : nil }
        var reached = nodes.indices.filter { nodes[$0].hasSource }
        var depth = 0
        while !reached.isEmpty {
            depth += 1
            var next: [Int] = []
            for edge in edges where reached.contains(edge.from) && layer[edge.to] == nil {
                layer[edge.to] = depth
                next.append(edge.to)
            }
            reached = next
        }
        for index in nodes.indices { nodes[index].layer = layer[index] ?? 0 }
    }

    /// The nodes of each layer, the top layer first. The top layer is
    /// in the order its nodes were come to. Each layer under it is in
    /// the order of what reaches it from the layer above: a node goes
    /// under the middle of the nodes that have a line to it, so that
    /// lines cross as little as may be. What nothing above reaches
    /// comes last, and what is otherwise the same keeps the order it
    /// was come to in.
    public var layers: [[Int]] {
        guard let deepest = nodes.map(\.layer).max() else { return [] }
        var layers: [[Int]] = []
        for layer in 0...deepest {
            let members = nodes.indices.filter { nodes[$0].layer == layer }
            guard let above = layers.last else {
                layers.append(members)
                continue
            }
            // Where a node would sit: the middle of the places, in the
            // layer above, of what has a line to it.
            func under(_ node: Int) -> Double {
                let places = edges.filter { $0.to == node }.compactMap { above.firstIndex(of: $0.from) }
                return places.isEmpty ? .infinity : Double(places.reduce(0, +)) / Double(places.count)
            }
            let ordered = members.enumerated()
                .map { (node: $0.element, under: under($0.element), found: $0.offset) }
                .sorted { ($0.under, $0.found) < ($1.under, $1.found) }
            layers.append(ordered.map(\.node))
        }
        return layers
    }
}
