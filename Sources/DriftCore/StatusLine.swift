/// How a status line is fitted to the room it has.
///
/// A status line is something just said (that a fetch is done, who
/// last changed a line), then what is always there: where the caret
/// is, what the file is, where the checkout is. A line longer than its
/// room has to lose something, and it is what was said that is cut
/// short, at its end: how a message begins is what tells it from
/// another.
public enum StatusLine {
    /// What goes between the parts of a line.
    public static let between = "   "

    /// The fewest characters something said is cut to while there is
    /// anything else to give way, and the fewest of the rest worth
    /// showing.
    private static let leastSaid = 16
    private static let leastRest = 4

    /// The line: `said`, then `rest`, in `columns` characters.
    ///
    /// What fits is all there. Otherwise what was said is cut at its
    /// end to what the rest leaves it. If that is too little to say
    /// anything in, what was said has six tenths of the line (all of
    /// itself, if it is short), and the rest gives up its start; and
    /// if there is no room for any of the rest worth showing, what was
    /// said has the line.
    ///
    /// With nothing said the line is whole, whatever its room: the
    /// field that shows it cuts its start. So too when `columns` is
    /// not above nothing, which is a room not known yet.
    public static func fitted(said: String?, rest: [String], columns: Int) -> String {
        let rest = rest.joined(separator: between)
        guard let said, !said.isEmpty else { return rest }
        guard !rest.isEmpty else { return columns > 0 ? cut(said, to: columns) : said }
        let whole = said + between + rest
        guard columns > 0, whole.count > columns else { return whole }
        let left = columns - rest.count - between.count
        if left >= leastSaid { return cut(said, to: left) + between + rest }
        let shown = cut(said, to: max(leastSaid, columns * 6 / 10))
        let remaining = columns - shown.count - between.count
        guard remaining >= leastRest else { return cut(said, to: columns) }
        return shown + between + "\u{2026}" + String(rest.suffix(remaining - 1))
    }

    /// `text` in `count` characters: itself, or its start and a mark
    /// that there was more.
    private static func cut(_ text: String, to count: Int) -> String {
        text.count <= count ? text : String(text.prefix(max(0, count - 1))) + "\u{2026}"
    }
}
