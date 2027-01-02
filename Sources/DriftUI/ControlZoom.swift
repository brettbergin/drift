import AppKit

/// AppKit forms mix system, monospaced and emphasized control fonts. Record
/// each original font once so reusing a row and rebuilding it give the same
/// result. Weak keys let removed rows go away with their owning views.
@MainActor
final class ControlZoom {
    private let originals = NSMapTable<NSControl, NSFont>.weakToStrongObjects()
    private let textScales = NSMapTable<NSTextView, NSNumber>.weakToStrongObjects()

    /// Change only font runs. This preserves headings, monospace code, syntax
    /// colors, links, and the question and code block background markers.
    static func resizeFonts(in text: NSMutableAttributedString, from old: CGFloat, to new: CGFloat) {
        text.beginEditing()
        defer { text.endEditing() }
        text.enumerateAttribute(.font, in: NSRange(location: 0, length: text.length)) { value, range, _ in
            guard let font = value as? NSFont else { return }
            let scaled = NSFontManager.shared.convert(font, toSize: font.pointSize / old * new)
            text.addAttribute(.font, value: scaled, range: range)
        }
    }

    func apply(_ scale: CGFloat, to view: NSView) {
        if let control = view as? NSControl {
            guard !(control is NSTableView || control is NSImageView),
                  let current = control.font else { return }
            let base = originals.object(forKey: control) ?? current
            if scale != 1 { originals.setObject(base, forKey: control) }
            let font = scale == 1 ? base : NSFontManager.shared.convert(base, toSize: base.pointSize * scale)
            if current != font { control.font = font }
            return
        }
        if let scroll = view as? NSScrollView {
            if let document = scroll.documentView { apply(scale, to: document) }
            return
        }
        if let text = view as? NSTextView {
            // Also cover editable Flow queries and attributed excerpts without
            // replacing the document, selection or scroll position.
            let old = CGFloat(textScales.object(forKey: text)?.doubleValue ?? 1)
            guard scale != old, !text.isFieldEditor else { return }
            textScales.setObject(NSNumber(value: Double(scale)), forKey: text)
            if let storage = text.textStorage, storage.length > 0 {
                Self.resizeFonts(in: storage, from: old, to: scale)
            } else if let font = text.font {
                text.font = NSFontManager.shared.convert(font, toSize: font.pointSize / old * scale)
            }
            return
        }
        for child in view.subviews { apply(scale, to: child) }
    }
}
