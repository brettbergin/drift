import AppKit
import DriftCore

/// The pictures the folder tree shows beside its names: which one a
/// name gets (`FileIcons`), and each one drawn ready, once, at the
/// size it is asked for.
///
/// The pictures are SVG files in a folder with their table,
/// `icons.json`: in the app, `Contents/Resources/icons`, where
/// `Scripts/bundle.sh` puts the repository's `icons/` (docs/icons.md).
@MainActor
public final class FileIconImages {
    /// The app's own, or none in a program that has no such folder (a
    /// test): the tree then shows names alone, as it did.
    public static let standard: FileIconImages? = {
        guard let folder = Bundle.main.resourceURL?.appendingPathComponent("icons"),
              FileManager.default.fileExists(atPath: folder.appendingPathComponent("icons.json").path)
        else { return nil }
        do {
            return try FileIconImages(folder: folder)
        } catch {
            DriftLog.problem("the file icons could not be read", detail: "\(error)", category: "icons")
            return nil
        }
    }()

    /// Which picture a name gets.
    public let icons: FileIcons
    private let folder: URL

    private struct Key: Hashable {
        var picture: String
        var pixels: Int
    }

    /// What has been asked for so far; nil for a picture that is not
    /// there or cannot be drawn, so that it is not tried again.
    private var made: [Key: CGImage?] = [:]

    /// The pictures in `folder`'s `svg`, by the table beside it.
    public init(folder: URL) throws {
        icons = try FileIcons(folder: folder)
        self.folder = folder.appendingPathComponent("svg")
    }

    /// The picture called `picture`, `side` points square on a screen
    /// of `scale` pixels to a point. Nil if there is no such picture.
    public func image(named picture: String, side: CGFloat, scale: CGFloat) -> CGImage? {
        let pixels = max(1, Int((side * scale).rounded()))
        let key = Key(picture: picture, pixels: pixels)
        if let known = made[key] { return known }
        let image = draw(picture, pixels: pixels)
        made[key] = .some(image)
        return image
    }

    private func draw(_ picture: String, pixels: Int) -> CGImage? {
        // A name is a file's name and nothing more.
        guard !picture.contains("/"), !picture.hasPrefix("."),
              let source = NSImage(contentsOf: folder.appendingPathComponent(picture + ".svg")),
              source.size.width > 0, source.size.height > 0,
              let context = CGContext(
                  data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
                  space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
              )
        else { return nil }
        context.interpolationQuality = .high
        let before = NSGraphicsContext.current
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
        source.draw(
            in: NSRect(x: 0, y: 0, width: pixels, height: pixels), from: .zero, operation: .sourceOver, fraction: 1
        )
        NSGraphicsContext.current = before
        return context.makeImage()
    }
}
