/// The size the editor's text is drawn at: what the settings
/// say (`appearance.font_size`), until View > Increase or Decrease Font Size
/// chooses one, which then stays, whatever the config says later, until
/// Reset Font Size. It is for every window, and lasts as long as drift
/// runs: the size that lasts is the config's.
public struct FontSize: Equatable, Sendable {
    /// The smallest and largest sizes the keys go to, in points.
    public static let smallest: Double = 6
    public static let largest: Double = 72
    /// How far one press goes, in points.
    public static let step: Double = 1

    /// The size chosen with the keys; nil while the config's is used.
    public private(set) var chosen: Double?

    public init() {}

    /// The size to draw at, when the config says `config`.
    public func size(config: Double) -> Double {
        chosen ?? config
    }

    public func canIncrease(config: Double) -> Bool {
        size(config: config) + Self.step <= Self.largest
    }

    public func canDecrease(config: Double) -> Bool {
        size(config: config) - Self.step >= Self.smallest
    }

    /// Whether a size has been chosen, so that there is one to let go.
    public var canReset: Bool {
        chosen != nil
    }

    /// One step bigger than what is drawn now, unless that is past the
    /// largest.
    public mutating func increase(config: Double) {
        guard canIncrease(config: config) else { return }
        chosen = size(config: config) + Self.step
    }

    /// One step smaller, unless that is past the smallest.
    public mutating func decrease(config: Double) {
        guard canDecrease(config: config) else { return }
        chosen = size(config: config) - Self.step
    }

    /// Back to the config's size, and to following it.
    public mutating func reset() {
        chosen = nil
    }
}
