import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The folder tree shows a picture beside each name (docs/icons.md):
/// which one is `FileIcons`'s to say, and drawing it is the tree's.
/// The pictures are the ones in `icons/`; no window is shown.
@MainActor
@Suite("File icons in the tree")
struct FileIconImagesTests {
    private static let folder = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("icons")

    private func images() throws -> FileIconImages {
        try FileIconImages(folder: Self.folder)
    }

    private static func file(_ path: String, language: String? = nil) -> Workspace.Entry {
        Workspace.Entry(
            name: String(path.split(separator: "/").last ?? ""), path: path, kind: .file, ignored: false, language: language
        )
    }

    private static func folder(_ path: String) -> Workspace.Entry {
        Workspace.Entry(name: String(path.split(separator: "/").last ?? ""), path: path, kind: .folder, ignored: false)
    }

    /// A tree of `src` (with `main.py` in it), `Cargo.toml`, and a
    /// script, in a view of its own with these pictures, or none.
    private func tree(icons: FileIconImages?, theme: EditorTheme = .standard) -> FileTreeView {
        let view = FileTreeView(theme: theme)
        view.icons = icons
        view.frame = NSRect(x: 0, y: 0, width: 240, height: 200)
        view.tree = FileTree { folder in
            switch folder {
            case "": [Self.folder("src"), Self.file("Cargo.toml", language: "toml"), Self.file("deploy", language: "python")]
            case "src": [Self.file("src/main.py", language: "python")]
            default: []
            }
        }
        return view
    }

    /// How many pixels of `area` of `view`, drawn, are plainly some
    /// color: not the grey of text and marks.
    private func colored(_ view: NSView, in area: CGRect) throws -> Int {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
        var count = 0
        for y in Int(area.minY * scale) ..< Int(area.maxY * scale) {
            for x in Int(area.minX * scale) ..< Int(area.maxX * scale) {
                guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.sRGB), color.alphaComponent > 0.5 else { continue }
                let parts = [color.redComponent, color.greenComponent, color.blueComponent]
                if (parts.max() ?? 0) - (parts.min() ?? 0) > 0.25 { count += 1 }
            }
        }
        return count
    }

    @Test("Every picture can be drawn, and has something in it")
    func everyPictureDraws() throws {
        let images = try images()
        #expect(images.icons.pictures.count > 500)
        var empty: [String] = []
        for picture in images.icons.pictures.sorted() {
            guard let image = images.image(named: picture, side: 16, scale: 2) else {
                empty.append(picture)
                continue
            }
            #expect(image.width == 32 && image.height == 32, "\(picture) is \(image.width) by \(image.height)")
            let data = try #require(image.dataProvider?.data as Data?)
            // Something of it is there: a pixel that is not clear.
            let alpha = stride(from: 3, to: data.count, by: 4).contains { data[$0] > 32 }
            if !alpha { empty.append(picture) }
        }
        #expect(empty == [])
    }

    @Test("A picture is made once for a size")
    func madeOnce() throws {
        let images = try images()
        let first = try #require(images.image(named: "python", side: 16, scale: 2))
        let again = try #require(images.image(named: "python", side: 16, scale: 2))
        #expect(first === again)
        #expect(images.image(named: "no-such-picture", side: 16, scale: 2) == nil)
    }

    @Test("Each row has the picture its name, its folder being open, and its language call for")
    func rowsHaveTheirPictures() throws {
        let view = try tree(icons: images())
        #expect(view.tree.rows.map(\.entry.name) == ["src", "Cargo.toml", "deploy"])
        #expect(view.picture(ofRow: 0) == "folder-src")
        #expect(view.picture(ofRow: 1) == "rust")
        // No extension: the language its #! line gave it.
        #expect(view.picture(ofRow: 2) == "python")
        view.tree.toggle(0)
        #expect(view.picture(ofRow: 0) == "folder-src-open")
        #expect(view.picture(ofRow: 1) == "python")
        #expect(view.picture(ofRow: 99) == nil)
    }

    @Test("On a light background a row has the picture drawn for one")
    func lightBackground() throws {
        var light = EditorTheme.standard
        light.background = .white
        let view = try tree(icons: images(), theme: light)
        view.tree = FileTree { $0.isEmpty ? [Self.file("drift.toml"), Self.file("main.py")] : [] }
        #expect(view.picture(ofRow: 0) == "toml_light")
        #expect(view.picture(ofRow: 1) == "python")
        view.theme = .standard
        #expect(view.picture(ofRow: 0) == "toml")
    }

    @Test("A name starts after its row's picture, and where it did with none")
    func namesMakeRoom() throws {
        let with = try tree(icons: images())
        let without = tree(icons: nil)
        #expect(without.picture(ofRow: 0) == nil)
        #expect(without.iconFrame(ofRow: 0) == nil)
        #expect(without.nameStart(depth: 0) == 26)
        let frame = try #require(with.iconFrame(ofRow: 1))
        #expect(frame.width == 16 && frame.height == 16)
        #expect(with.rowFrame(1).contains(frame))
        // After the folder's arrow, before the name.
        #expect(frame.minX >= 26)
        #expect(with.nameStart(depth: 0) >= frame.maxX + 4)
        // A level in is as much further in as it was.
        #expect(with.nameStart(depth: 1) - with.nameStart(depth: 0) == without.nameStart(depth: 1) - without.nameStart(depth: 0))
    }

    @Test("At a bigger size the picture is as much bigger as the row")
    func scaled() throws {
        var big = EditorTheme.standard
        big.scale = 1.5
        let view = try tree(icons: images(), theme: big)
        let frame = try #require(view.iconFrame(ofRow: 1))
        #expect(frame.width == 24)
        #expect(view.rowFrame(1).contains(frame))
    }

    @Test("The picture is drawn in its row, in color")
    func drawn() throws {
        let with = try tree(icons: images())
        let without = tree(icons: nil)
        let frame = try #require(with.iconFrame(ofRow: 0))
        #expect(try colored(with, in: frame) > 20)
        #expect(try colored(without, in: frame) == 0)
        // And nowhere it should not be: under the last row is empty.
        let below = CGRect(x: 0, y: with.rowFrame(2).maxY + 2, width: 100, height: 20)
        #expect(try colored(with, in: below) == 0)
    }
}
