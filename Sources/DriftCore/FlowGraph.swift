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

    /// The nodes of each layer, the top layer first, each in the order
    /// its nodes were come to.
    public var layers: [[Int]] {
        guard let deepest = nodes.map(\.layer).max() else { return [] }
        return (0...deepest).map { layer in nodes.indices.filter { nodes[$0].layer == layer } }
    }
}
