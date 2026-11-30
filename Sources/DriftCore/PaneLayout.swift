import CoreGraphics
import Foundation

/// How a window is divided into panes: a tree of splits with a pane at
/// each leaf.
///
/// Every split divides its space in two, side by side or one above the
/// other, at a ratio you can move. Splitting a pane puts a split where it
/// was; closing one gives its space back to what it was split from.
/// Nothing rebalances by itself.
///
/// Rectangles have their origin at the top left with y running down, as
/// in a flipped view. A pane is known by a number that is never given to
/// another pane of the same layout.
public struct PaneLayout: Sendable {
    public typealias Pane = Int

    /// How a split divides its space.
    public enum Axis: String, Codable, Sendable {
        /// Side by side: the first part on the left.
        case horizontal
        /// One above the other: the first part on top.
        case vertical
    }

    public enum Direction: String, Sendable, CaseIterable {
        case left
        case right
        case up
        case down

        /// The kind of split whose divider lies across this direction.
        var axis: Axis { self == .left || self == .right ? .horizontal : .vertical }
        /// Toward the second part of such a split.
        var isForward: Bool { self == .right || self == .down }
    }

    /// The line between the two parts of a split.
    public struct Divider: Equatable, Sendable {
        /// Which split it belongs to: from the outermost split, 0 for
        /// its first part and 1 for its second, down to the split.
        public let path: [Int]
        public let axis: Axis
        public let frame: CGRect

        public init(path: [Int], axis: Axis, frame: CGRect) {
            self.path = path
            self.axis = axis
            self.frame = frame
        }
    }

    /// A divider stops when a pane would get narrower or shorter than
    /// this (or than half of what there is to share, if that is less).
    public static let minimumPaneSize: CGFloat = 80
    /// How many panes a window can be split into.
    public static let maximumPanes = 32

    fileprivate indirect enum Node: Equatable, Sendable {
        case pane(Pane)
        case split(axis: Axis, ratio: CGFloat, first: Node, second: Node)
    }

    private var root = Node.pane(0)
    private var nextPane = 1
    /// The pane that has the whole window for now, if one is zoomed.
    public private(set) var zoomed: Pane?

    /// One pane, numbered 0.
    public init() {}

    /// The panes in reading order: left before right, top before bottom.
    public var panes: [Pane] { root.panes }

    public func contains(_ pane: Pane) -> Bool {
        root.contains(pane)
    }

    // MARK: Splitting and closing

    /// Splits `pane` in two, half each, with a new pane on the side
    /// `direction` names. Returns the new pane, or nil if there is no
    /// such pane or the window is full.
    @discardableResult
    public mutating func split(_ pane: Pane, toward direction: Direction) -> Pane? {
        guard contains(pane), panes.count < Self.maximumPanes else { return nil }
        let new = nextPane
        nextPane += 1
        root = root.replacing(pane) { old in
            direction.isForward
                ? .split(axis: direction.axis, ratio: 0.5, first: old, second: .pane(new))
                : .split(axis: direction.axis, ratio: 0.5, first: .pane(new), second: old)
        }
        zoomed = nil
        return new
    }

    /// Removes `pane`; what it was split from takes its space. Returns
    /// the pane that should take over the keyboard, the nearest one on
    /// that side, or nil if there is no such pane or it is the only one.
    @discardableResult
    public mutating func close(_ pane: Pane) -> Pane? {
        guard contains(pane), panes.count > 1 else { return nil }
        var heir: Pane?
        root = root.removing(pane, heir: &heir)
        zoomed = nil
        return heir
    }

    /// Gives `pane` the whole window, or gives it back. Zooming another
    /// pane moves the zoom. Nothing for a pane that is not there, or when
    /// there is only one.
    public mutating func toggleZoom(_ pane: Pane) {
        guard contains(pane), panes.count > 1 else { return }
        zoomed = zoomed == pane ? nil : pane
    }

    // MARK: Geometry

    /// Where each pane is in `bounds`, with `gap` points left between
    /// panes for the divider. A zoomed pane is alone and has everything.
    public func frames(in bounds: CGRect, gap: CGFloat = 1) -> [Pane: CGRect] {
        if let zoomed { return [zoomed: bounds] }
        var frames: [Pane: CGRect] = [:]
        root.place(in: bounds, gap: gap, whole: true, path: []) { pane, frame in frames[pane] = frame } divider: { _ in }
        return frames
    }

    /// The divider of every split, outermost first. None while zoomed.
    public func dividers(in bounds: CGRect, gap: CGFloat = 1) -> [Divider] {
        guard zoomed == nil else { return [] }
        var dividers: [Divider] = []
        root.place(in: bounds, gap: gap, whole: true, path: []) { _, _ in } divider: { dividers.append($0) }
        return dividers
    }

    /// The pane across `pane`'s edge in `direction`: of those that share
    /// the edge, the one that shares most of it, and the first in reading
    /// order when they share it equally. Nil at the edge of the window.
    public func neighbor(of pane: Pane, toward direction: Direction) -> Pane? {
        // In the unit square, with no gaps and no rounding, panes that
        // touch have edges that are equal.
        var unit: [Pane: CGRect] = [:]
        let square = CGRect(x: 0, y: 0, width: 1, height: 1)
        root.place(in: square, gap: 0, whole: false, path: []) { pane, frame in unit[pane] = frame } divider: { _ in }
        guard let from = unit[pane] else { return nil }
        let close: CGFloat = 1e-9
        var best: (pane: Pane, shared: CGFloat)?
        for candidate in panes where candidate != pane {
            guard let to = unit[candidate] else { continue }
            let (gap, shared): (CGFloat, CGFloat)
            switch direction {
            case .left: (gap, shared) = (from.minX - to.maxX, min(from.maxY, to.maxY) - max(from.minY, to.minY))
            case .right: (gap, shared) = (to.minX - from.maxX, min(from.maxY, to.maxY) - max(from.minY, to.minY))
            case .up: (gap, shared) = (from.minY - to.maxY, min(from.maxX, to.maxX) - max(from.minX, to.minX))
            case .down: (gap, shared) = (to.minY - from.maxY, min(from.maxX, to.maxX) - max(from.minX, to.minX))
            }
            if abs(gap) < close, shared > close, shared > (best?.shared ?? 0) + close {
                best = (candidate, shared)
            }
        }
        return best?.pane
    }

    // MARK: Moving dividers

    /// Moves the nearest divider that lies across `direction` by
    /// `points` in that direction: the divider of the innermost split
    /// of that kind that `pane` is in, whichever side of it the pane is
    /// on. False if there is no such pane or no such divider.
    @discardableResult
    public mutating func resize(
        _ pane: Pane, toward direction: Direction, by points: CGFloat, in bounds: CGRect, gap: CGFloat = 1
    ) -> Bool {
        guard let path = root.path(to: pane) else { return false }
        for depth in stride(from: path.count - 1, through: 0, by: -1) {
            let split = Array(path[..<depth])
            guard case let .split(axis, ratio, _, _)? = root.node(at: split), axis == direction.axis,
                  let frame = root.frame(of: split, in: bounds, gap: gap)
            else { continue }
            let usable = max(0, (axis == .horizontal ? frame.width : frame.height) - gap)
            let lead = (usable * ratio).rounded() + (direction.isForward ? points : -points)
            root = root.settingLead(lead, of: split, usable: usable)
            return true
        }
        return false
    }

    /// Puts the divider of the split at `path` at `position`, a
    /// coordinate in `bounds` along the split (x for side by side, y for
    /// one above the other). Nothing if there is no such split.
    public mutating func moveDivider(_ path: [Int], to position: CGFloat, in bounds: CGRect, gap: CGFloat = 1) {
        guard case let .split(axis, _, _, _)? = root.node(at: path),
              let frame = root.frame(of: path, in: bounds, gap: gap)
        else { return }
        let usable = max(0, (axis == .horizontal ? frame.width : frame.height) - gap)
        let lead = position - (axis == .horizontal ? frame.minX : frame.minY)
        root = root.settingLead(lead, of: path, usable: usable)
    }

    /// Gives panes that sit in a row, or in a column, the same share of
    /// it. A column inside a row counts as one pane of the row.
    public mutating func equalize() {
        root = root.equalized()
    }
}

// MARK: The tree

extension PaneLayout.Node {
    fileprivate typealias Pane = PaneLayout.Pane
    fileprivate typealias Axis = PaneLayout.Axis

    fileprivate var panes: [Pane] {
        switch self {
        case let .pane(pane): [pane]
        case let .split(_, _, first, second): first.panes + second.panes
        }
    }

    fileprivate func contains(_ pane: Pane) -> Bool {
        switch self {
        case let .pane(own): own == pane
        case let .split(_, _, first, second): first.contains(pane) || second.contains(pane)
        }
    }

    /// This tree with the leaf for `pane` replaced by what `change` makes of it.
    fileprivate func replacing(_ pane: Pane, with change: (Self) -> Self) -> Self {
        switch self {
        case let .pane(own):
            own == pane ? change(self) : self
        case let .split(axis, ratio, first, second):
            .split(axis: axis, ratio: ratio, first: first.replacing(pane, with: change), second: second.replacing(pane, with: change))
        }
    }

    /// This tree without `pane`: the other part of its split takes the
    /// split's place. `heir` is the pane of that part nearest to where
    /// `pane` was.
    fileprivate func removing(_ pane: Pane, heir: inout Pane?) -> Self {
        guard case let .split(axis, ratio, first, second) = self else { return self }
        if first == .pane(pane) {
            heir = second.panes.first
            return second
        }
        if second == .pane(pane) {
            heir = first.panes.last
            return first
        }
        return .split(axis: axis, ratio: ratio, first: first.removing(pane, heir: &heir), second: second.removing(pane, heir: &heir))
    }

    /// From here to the leaf for `pane`: 0 for a first part, 1 for a second.
    fileprivate func path(to pane: Pane) -> [Int]? {
        switch self {
        case let .pane(own):
            return own == pane ? [] : nil
        case let .split(_, _, first, second):
            if let rest = first.path(to: pane) { return [0] + rest }
            if let rest = second.path(to: pane) { return [1] + rest }
            return nil
        }
    }

    fileprivate func node(at path: some Collection<Int>) -> Self? {
        guard let step = path.first else { return self }
        guard case let .split(_, _, first, second) = self, step == 0 || step == 1 else { return nil }
        return (step == 0 ? first : second).node(at: path.dropFirst())
    }

    /// The first part, the divider, and the second part of a split of
    /// `frame`. `whole` rounds to whole points, for drawing.
    fileprivate static func parts(
        of frame: CGRect, axis: Axis, ratio: CGFloat, gap: CGFloat, whole: Bool
    ) -> (first: CGRect, divider: CGRect, second: CGRect) {
        let extent = max(0, axis == .horizontal ? frame.width : frame.height)
        let thickness = min(max(0, gap), extent)
        let usable = extent - thickness
        let lead = whole ? (usable * ratio).rounded() : usable * ratio
        func slice(from start: CGFloat, length: CGFloat) -> CGRect {
            axis == .horizontal
                ? CGRect(x: frame.minX + start, y: frame.minY, width: length, height: max(0, frame.height))
                : CGRect(x: frame.minX, y: frame.minY + start, width: max(0, frame.width), height: length)
        }
        return (slice(from: 0, length: lead), slice(from: lead, length: thickness), slice(from: lead + thickness, length: usable - lead))
    }

    /// Walks the tree laid out in `frame`, reporting every pane's frame
    /// and every split's divider, outermost first.
    fileprivate func place(
        in frame: CGRect, gap: CGFloat, whole: Bool, path: [Int],
        pane report: (Pane, CGRect) -> Void, divider: (PaneLayout.Divider) -> Void
    ) {
        switch self {
        case let .pane(pane):
            report(pane, frame)
        case let .split(axis, ratio, first, second):
            let parts = Self.parts(of: frame, axis: axis, ratio: ratio, gap: gap, whole: whole)
            divider(PaneLayout.Divider(path: path, axis: axis, frame: parts.divider))
            first.place(in: parts.first, gap: gap, whole: whole, path: path + [0], pane: report, divider: divider)
            second.place(in: parts.second, gap: gap, whole: whole, path: path + [1], pane: report, divider: divider)
        }
    }

    /// The frame of the node at `path` when this tree is laid out in `frame`.
    fileprivate func frame(of path: some Collection<Int>, in frame: CGRect, gap: CGFloat) -> CGRect? {
        guard let step = path.first else { return frame }
        guard case let .split(axis, ratio, first, second) = self, step == 0 || step == 1 else { return nil }
        let parts = Self.parts(of: frame, axis: axis, ratio: ratio, gap: gap, whole: true)
        return step == 0
            ? first.frame(of: path.dropFirst(), in: parts.first, gap: gap)
            : second.frame(of: path.dropFirst(), in: parts.second, gap: gap)
    }

    /// This tree with the split at `path` giving its first part `lead`
    /// points of the `usable` it has to share, as near as it may.
    fileprivate func settingLead(_ lead: CGFloat, of path: some Collection<Int>, usable: CGFloat) -> Self {
        guard case let .split(axis, ratio, first, second) = self else { return self }
        guard let step = path.first else {
            guard usable > 0 else { return self }
            let least = min(PaneLayout.minimumPaneSize, usable / 2)
            let clamped = min(max(lead, least), usable - least)
            return .split(axis: axis, ratio: clamped / usable, first: first, second: second)
        }
        return .split(
            axis: axis, ratio: ratio,
            first: step == 0 ? first.settingLead(lead, of: path.dropFirst(), usable: usable) : first,
            second: step == 1 ? second.settingLead(lead, of: path.dropFirst(), usable: usable) : second
        )
    }

    /// How many panes wide (or tall) this is when it sits in a row (or
    /// column) along `axis`.
    private func weight(along axis: Axis) -> Int {
        switch self {
        case .pane:
            1
        case let .split(own, _, first, second):
            own == axis ? first.weight(along: axis) + second.weight(along: axis) : 1
        }
    }

    fileprivate func equalized() -> Self {
        guard case let .split(axis, _, first, second) = self else { return self }
        let (lead, rest) = (first.weight(along: axis), second.weight(along: axis))
        return .split(axis: axis, ratio: CGFloat(lead) / CGFloat(lead + rest), first: first.equalized(), second: second.equalized())
    }
}

// MARK: Comparing and saving

extension PaneLayout: Equatable {
    /// The same panes in the same places, and the same one zoomed.
    public static func == (first: PaneLayout, second: PaneLayout) -> Bool {
        first.root == second.root && first.zoomed == second.zoomed
    }
}

/// Saved as the tree alone: a pane is `{"pane": 3}` and a split is
/// `{"axis": "horizontal", "ratio": 0.5, "first": ..., "second": ...}`.
/// Zoom is not saved. A saved layout is outside input: one that could not
/// have been made here (a pane twice, a ratio that leaves a part nothing,
/// more panes than a window holds) is refused when read.
extension PaneLayout: Codable {
    public init(from decoder: any Decoder) throws {
        let root = try Node(from: decoder)
        let panes = root.panes
        guard Set(panes).count == panes.count, panes.count <= Self.maximumPanes else {
            throw DecodingError.dataCorrupted(DecodingError.Context(
                codingPath: decoder.codingPath, debugDescription: "a pane appears twice, or there are too many panes"
            ))
        }
        self.root = root
        nextPane = (panes.max() ?? 0) + 1
    }

    public func encode(to encoder: any Encoder) throws {
        try root.encode(to: encoder)
    }
}

extension PaneLayout.Node: Codable {
    private enum Key: String, CodingKey {
        case pane
        case axis
        case ratio
        case first
        case second
    }

    fileprivate init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Key.self)
        if container.contains(.pane) {
            let pane = try container.decode(Int.self, forKey: .pane)
            guard pane >= 0 else {
                throw DecodingError.dataCorruptedError(forKey: .pane, in: container, debugDescription: "a pane's number is not negative")
            }
            self = .pane(pane)
            return
        }
        let ratio = try container.decode(Double.self, forKey: .ratio)
        guard ratio.isFinite, ratio > 0, ratio < 1 else {
            throw DecodingError.dataCorruptedError(forKey: .ratio, in: container, debugDescription: "a ratio is between 0 and 1")
        }
        self = try .split(
            axis: container.decode(PaneLayout.Axis.self, forKey: .axis),
            ratio: CGFloat(ratio),
            first: container.decode(Self.self, forKey: .first),
            second: container.decode(Self.self, forKey: .second)
        )
    }

    fileprivate func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: Key.self)
        switch self {
        case let .pane(pane):
            try container.encode(pane, forKey: .pane)
        case let .split(axis, ratio, first, second):
            try container.encode(axis, forKey: .axis)
            try container.encode(Double(ratio), forKey: .ratio)
            try container.encode(first, forKey: .first)
            try container.encode(second, forKey: .second)
        }
    }
}
