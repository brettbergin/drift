import AppKit
@testable import DriftCore
import Testing
@testable import DriftUI

/// View > Increase and Decrease Font Size make the side of a window, its
/// tabs, and its status line bigger and smaller with the editor's text,
/// by as much: the tree and every panel that takes its place, the tab
/// bar, the breadcrumbs, and the status line's words, update button,
/// and pins. The find bar and the palette follow the same scale.
@MainActor
@Suite("The side, the tabs, and the status line grow with the text")
struct ScaledChromeTests {
    /// A look at 14 points, and the same look at 21: half again as big.
    private let plain = EditorTheme(appearance: Appearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true)
    private var big: EditorTheme { plain.withFontSize(21) }

    private func middle(_ rect: CGRect) -> CGPoint {
        CGPoint(x: rect.midX, y: rect.midY)
    }

    private func controller(width: CGFloat = 900) throws -> (EditorWindowController, EngineSession) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), theme: plain, contentSize: NSSize(width: width, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        return (controller, session)
    }

    private func window(on folder: TestFolder) throws -> EditorWindowController {
        let (controller, session) = try controller()
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func font(in pane: ChatSheet, at word: String) throws -> NSFont {
        let range = (pane.transcript.string as NSString).range(of: word)
        try #require(range.location != NSNotFound)
        return try #require(pane.transcript.textStorage?.attribute(.font, at: range.location, effectiveRange: nil) as? NSFont)
    }

    @Test("Zoom resizes old messages, Markdown and the draft without changing the conversation or selection")
    func chatZoom() throws {
        let folder = try TestFolder(["one.py": "value = 1\n"])
        let host = try window(on: folder)
        host.showChat(nil)
        let pane = try #require(host.chat)
        defer { host.discardChat() }
        pane.setModels(["demo"])
        pane.model.selectItem(at: 1)
        pane.prompt.string = "Explain this"
        pane.receive(["preview": "private", "path": ""])
        pane.send()
        pane.receive(["event": ["text": "## Summary\n\nUse `example` and **bold**.\n\n```py\nprint(1)\n```"]])
        pane.receive(["event": "done"])
        let words = ["You", "Explain this", "Summary", "Use", "example", "bold", "print(1)"]
        let fonts = try words.map { try font(in: pane, at: $0) }
        let rendered = pane.transcript.string
        pane.prompt.string = "New draft\nSecond line"
        let selection = NSRange(location: 4, length: 5)
        pane.prompt.setSelectedRange(selection)
        let oldHeight = pane.composer.height
        for look in [big, plain.withFontSize(11), plain.withFontSize(15), plain] {
            host.theme = look
            host.window?.layoutIfNeeded()
            let prompt = try #require(pane.prompt.font)
            #expect(abs(prompt.pointSize - 13 * look.scale) < 0.01)
            #expect(pane.placeholder.font == prompt)
            #expect(pane.prompt.selectedRange() == selection)
            #expect(pane.prompt.string == "New draft\nSecond line")
            #expect(pane.transcript.string == rendered)
            if look.scale > 1 {
                #expect(pane.composer.height > oldHeight, "\(prompt.pointSize) pt: \(pane.composer.height) vs \(oldHeight)")
            }
            for (word, original) in zip(words, fonts) {
                let current = try font(in: pane, at: word)
                #expect(abs(current.pointSize - original.pointSize * look.scale) < 0.01, "\(word)")
                #expect(current.isFixedPitch == original.isFixedPitch)
                #expect(current.fontDescriptor.symbolicTraits.contains(.bold) == original.fontDescriptor.symbolicTraits.contains(.bold))
            }
        }
    }

    @Test("A sidebar opened after zoom uses the current size, including streaming text, Activity and hidden chats")
    func chatZoomWhileStreaming() throws {
        let folder = try TestFolder(["one.py": "value = 1\n"])
        let host = try window(on: folder)
        host.theme = big
        host.showChat(nil)
        let pane = try #require(host.chat)
        defer { host.discardChat() }
        #expect(pane.welcome.font?.pointSize == 19.5)
        #expect(pane.prompt.font?.pointSize == 19.5)
        #expect(pane.details.font?.pointSize == 16.5)
        #expect(pane.status.font?.pointSize == 18)
        pane.setModels(["demo"])
        pane.model.selectItem(at: 1)
        pane.prompt.string = "Question"
        pane.receive(["preview": "local preview", "path": ""])
        pane.send()
        pane.receive(["event": ["text": "First words"]])
        #expect(try font(in: pane, at: "Question").pointSize == 19.5)
        #expect(try font(in: pane, at: "First words").pointSize == 19.5)
        host.theme = plain.withFontSize(10)
        #expect(pane.activity.list.rowHeight == host.theme.scaled(25))
        pane.receive(["event": ["text": " and `code`"]])
        pane.receive(["event": "done"])
        #expect(abs(try font(in: pane, at: "First words").pointSize - 13 * host.theme.scale) < 0.01)
        #expect(abs(try font(in: pane, at: "code").pointSize - 12 * host.theme.scale) < 0.01)
        host.showChat(nil)
        host.theme = plain
        host.showChat(nil)
        #expect(host.chat === pane)
        #expect(try font(in: pane, at: "First words").pointSize == 13)
        #expect(try font(in: pane, at: "code").pointSize == 12)
    }

    @Test("A look at a bigger font size draws the side and the tabs bigger by as much")
    func scale() {
        #expect(plain.scale == 1)
        #expect(EditorTheme.standard.scale == 1)
        #expect(big.scale == 1.5)
        #expect(plain.withFontSize(7).scale == 0.5)
        #expect(big.withFontSize(14).scale == 1, "back to the config's size is back to as it was")
        #expect(big.withFontSize(28).scale == 2, "a size is from the config's, whatever the look was at")

        #expect(plain.mono(12).pointSize == 12)
        #expect(big.mono(12).pointSize == 18)
        #expect(big.mono(11, weight: .medium).pointSize == 16.5)
        #expect(plain.scaled(22) == 22)
        #expect(big.scaled(22) == 33)
        #expect(big.scaled(15) == 23, "a length is a whole number of points: 22.5 is drawn as 23")

        // For what does not grow: the editor's text is as it was.
        let still = big.unscaled
        #expect(still.scale == 1)
        #expect(still.font.pointSize == 21)
        #expect(still.mono(12).pointSize == 12)
    }

    @Test("The side, the tabs and the status line are drawn in the font the settings name, as the text is")
    func oneFont() {
        let menlo = EditorTheme(appearance: Appearance(fontFamilies: ["No Such Font 123", "Menlo"], fontSize: 14), dark: true)
        #expect(menlo.font.familyName == "Menlo")
        #expect(menlo.mono(12).familyName == "Menlo")
        #expect(menlo.mono(12).pointSize == 12)
        #expect(menlo.mono(11, weight: .bold).familyName == "Menlo")
        #expect(NSFontManager.shared.traits(of: menlo.mono(11, weight: .bold)).contains(.boldFontMask))
        #expect(!NSFontManager.shared.traits(of: menlo.mono(11)).contains(.boldFontMask))
        // A bigger size keeps the font.
        #expect(menlo.withFontSize(21).mono(12).familyName == "Menlo")
        #expect(menlo.withFontSize(21).mono(12).pointSize == 18)
        // With none of the fonts installed, the Mac's own fixed-width one.
        let none = EditorTheme(appearance: Appearance(fontFamilies: ["No Such Font 123"], fontSize: 14), dark: true)
        #expect(none.mono(12).isFixedPitch)
        #expect(none.mono(12).pointSize == 12)
        // What has no look of its own to ask (the palette) follows too.
        let before = Rice.families
        defer { Rice.families = before }
        Rice.families = ["Courier New"]
        #expect(Rice.mono(13).familyName == "Courier New")
    }

    @Test("The tree is wider, its rows taller and its names bigger, and a click finds the row drawn there")
    func tree() throws {
        let folder = try TestFolder([
            "docs/notes.md": "# notes\n", "src/main.rs": "fn main() {}\n", "src/lib.rs": "pub fn lib() {}\n", "Makefile": "all:\n",
        ])
        let controller = try window(on: folder)
        #expect(controller.sidebar.frame.width == 240)
        #expect(controller.fileTree.rowFrame(1).height == 22)
        #expect(controller.fileTree.nameFont.pointSize == 12)

        controller.theme = big
        controller.window?.layoutIfNeeded()
        let tree = controller.fileTree
        #expect(controller.sidebar.frame.width == 360)
        #expect(controller.grid.frame.minX >= 360, "the panes give the side its room")
        #expect(tree.rowFrame(0) == CGRect(x: 0, y: 9, width: tree.bounds.width, height: 33))
        #expect(tree.rowFrame(2).minY == CGFloat(9 + 66))
        #expect(tree.nameFont.pointSize == 18)
        #expect(tree.frame.height >= CGFloat(tree.tree.rows.count) * 33)

        // Where "src" is drawn now, which at the usual size is where the
        // row after it was: a file, which a click would open.
        #expect(tree.tree.rows.map(\.entry.name) == ["docs", "src", "Makefile"])
        tree.click(at: middle(tree.rowFrame(1)))
        #expect(tree.tree.rows.map(\.entry.name) == ["docs", "src", "lib.rs", "main.rs", "Makefile"])
        #expect(controller.tabs.count == 1, "no file was opened")

        controller.theme = plain
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebar.frame.width == 240)
        #expect(tree.rowFrame(1).height == 22)
        #expect(tree.nameFont.pointSize == 12)
    }

    @Test("The tab bar is taller, its tabs wider, their names and close marks bigger, and the panes give it the room")
    func tabs() throws {
        let (controller, session) = try controller(width: 900)
        controller.open(try EditorDocument.untitled(in: session))
        let window = try #require(controller.window)
        window.layoutIfNeeded()
        // Where the tab bar starts, at the top: the panes start under it.
        let top = controller.grid.frame.maxY + controller.tabBar.frame.height

        controller.theme = big
        window.layoutIfNeeded()
        let bar = controller.tabBar
        #expect(bar.barHeight == 42)
        #expect(bar.frame.height == 42)
        #expect(controller.grid.frame.maxY == top - 42)
        let frames = bar.tabFrames()
        try #require(frames.count == 2)
        #expect(frames.allSatisfy { $0.width == 270 }, "\(frames)")
        #expect(frames[0].minX == 12)
        #expect(bar.closeFrame(0).size == CGSize(width: 24, height: 24))
        #expect(bar.titleFont(for: bar.items[0]).pointSize == 17.25)
        // A click on the first tab, where it is now drawn, shows it.
        bar.click(at: CGPoint(x: frames[0].minX + 30, y: frames[0].midY))
        #expect(controller.editorDocument.id == controller.tabs[0].id)

        controller.theme = plain
        window.layoutIfNeeded()
        #expect(bar.frame.height == 28)
        #expect(controller.grid.frame.maxY == top - 28)
        #expect(bar.tabFrames().allSatisfy { $0.width == 180 })
        #expect(bar.titleFont(for: bar.items[0]).pointSize == 11.5)
    }

    @Test("The breadcrumbs grow: taller, their words bigger, and a click finds the crumb drawn there")
    func breadcrumbs() throws {
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let folder = try TestFolder(["src/greet.py": "class Greeter:\n    def greet(self):\n        pass\n"])
        let (controller, session) = try controller()
        try session.configureSyntax(
            packs: root.appendingPathComponent("packs"), grammars: root.appendingPathComponent("build/grammars")
        )
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.openFile("src/greet.py")
        try controller.editorDocument.finishParsing()
        controller.goTo(TextPosition(line: 2, column: 8))
        let window = try #require(controller.window)
        window.layoutIfNeeded()
        let bar = controller.breadcrumbBar
        #expect(bar.crumbs.map(\.title) == ["src", "greet.py", "Greeter", "greet"])
        // The one file has its tab, over the breadcrumbs.
        #expect(!controller.tabBar.isHidden)
        let top = controller.grid.frame.maxY + bar.frame.height + controller.tabBar.frame.height
        #expect(bar.frame.height == 22)
        #expect(bar.titleFont.pointSize == 11)
        let before = bar.crumbFrames()

        controller.theme = big
        window.layoutIfNeeded()
        #expect(bar.barHeight == 33)
        #expect(bar.frame.height == 33)
        #expect(controller.tabBar.frame.height == 42)
        #expect(controller.grid.frame.maxY == top - 33 - 42, "the panes give them the room")
        #expect(bar.titleFont.pointSize == 16.5)
        let frames = bar.crumbFrames()
        try #require(frames.count == 4)
        #expect(frames[0].minX == before[0].minX * 1.5, "\(frames[0]) \(before[0])")
        #expect(frames[2].width > before[2].width * 1.4, "wider with its words: \(frames[2]) \(before[2])")
        // Where Greeter is drawn now.
        bar.click(at: middle(frames[2]))
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 6))

        controller.theme = plain
        window.layoutIfNeeded()
        #expect(bar.frame.height == 22)
        #expect(bar.titleFont.pointSize == 11)
    }

    @Test("The search panel grows: wider, its fields, buttons, words, and rows")
    func search() throws {
        let folder = try TestFolder(["a.txt": "one\n"])
        let controller = try window(on: folder)
        controller.theme = big
        controller.showFindInFiles(nil)
        controller.window?.layoutIfNeeded()
        let panel = controller.searchPanel
        #expect(panel.frame.width == 510)
        #expect(controller.grid.frame.minX >= 510)
        #expect(panel.field.font?.pointSize == 18)
        #expect(panel.filesField.font?.pointSize == 18)
        #expect(panel.caseButton.intrinsicContentSize.height == 30)
        #expect(panel.summaryLabel.font?.pointSize == 16.5)
        #expect(panel.list.rowFrame(1) == CGRect(x: 0, y: 6 + 30, width: panel.list.bounds.width, height: 30))
    }

    @Test("The changes panel grows: its field, button, words, and lines")
    func changes() {
        let panel = ChangesPanelView(theme: plain)
        panel.theme = big
        #expect(panel.messageField.font?.pointSize == 18)
        #expect(panel.commitButton.intrinsicContentSize.height == 30)
        #expect(panel.summaryLabel.font?.pointSize == 16.5)
        #expect(panel.list.lineFrame(1) == CGRect(x: 0, y: 6 + 33, width: panel.list.bounds.width, height: 33))
    }

    @Test("The flow panel grows: its words and rows")
    func flows() {
        let panel = FlowPanelView(theme: plain)
        panel.theme = big
        #expect(panel.summaryLabel.font?.pointSize == 16.5)
        #expect(panel.list.pathRowHeight == 60)
        #expect(panel.list.stepRowHeight == 81)
    }

    @Test("A feature's panel grows: its title and rows")
    func feature() {
        let panel = FeaturePanelView(theme: plain)
        panel.show(Features.Panel(
            id: "todo.list", title: "Todo", feature: "todo", kind: .list,
            items: [Features.Item(id: "a", title: "A", detail: ""), Features.Item(id: "b", title: "B", detail: "")]
        ))
        panel.theme = big
        #expect(panel.titleLabel.font?.pointSize == 16.5)
        #expect(panel.list.lineFrame(1) == CGRect(x: 0, y: 6 + 36, width: panel.list.bounds.width, height: 36))
    }

    @Test("The status line grows: its words, the update button, the pins, and the room around them")
    func statusLine() throws {
        let folder = try TestFolder(["a.txt": "one\n"])
        let controller = try window(on: folder)
        let window = try #require(controller.window)
        let glass = try #require(window.contentView)
        controller.updateLabel = "Update to 1.2"
        controller.pinBar.pins = [Pin(slot: 1, query: SearchQuery(pattern: "alpha"))]
        window.layoutIfNeeded()

        func font(_ title: NSAttributedString) -> NSFont? {
            title.length > 0 ? title.attribute(.font, at: 0, effectiveRange: nil) as? NSFont : nil
        }
        // A text field is laid out by its text, and keeps two points
        // clear at each end of it, outside where it is laid out.
        let clear: CGFloat = 2

        // At the config's size, as it has always been.
        let before = controller.statusFrame
        #expect(controller.statusFont?.pointSize == 11)
        #expect(before.minY == 6)
        #expect(glass.bounds.maxX - before.maxX == 12 - clear)
        // The foot of the side is its row of symbols, under the tree.
        #expect(controller.sideSwitcher.frame.minY - before.maxY == 4)
        #expect(controller.sidebar.frame.minY == controller.sideSwitcher.frame.maxY)
        #expect(controller.sideSwitcher.frame.height == 26)
        #expect(controller.grid.frame.minY - before.maxY == 4)
        #expect(font(controller.updateButton.attributedTitle)?.pointSize == 11)
        #expect(controller.updateButton.frame.minX == 12)
        let chip = try #require(controller.pinBar.chips.first)
        #expect(chip.intrinsicContentSize.height == 16)
        #expect(font(chip.attributedTitle)?.pointSize == 10.5)
        #expect(controller.pinBar.frame.height == 16)
        #expect(controller.pinBar.frame.width == chip.intrinsicContentSize.width)
        #expect(controller.pinBar.frame.minX - controller.updateButton.frame.maxX == 12)
        #expect(before.minX - controller.pinBar.frame.maxX == 12 - clear)

        controller.theme = big
        window.layoutIfNeeded()
        let status = controller.statusFrame
        #expect(controller.statusFont?.pointSize == 16.5)
        #expect(status.height > before.height, "taller with its words: \(status.height)")
        #expect(status.minY == 9)
        #expect(glass.bounds.maxX - status.maxX == 18 - clear)
        #expect(controller.sideSwitcher.frame.minY - status.maxY == 6, "the side ends as much further above it")
        #expect(controller.sideSwitcher.frame.height == 39, "its row of symbols as much taller")
        #expect(controller.grid.frame.minY - status.maxY == 6, "and so do the panes")
        #expect(font(controller.updateButton.attributedTitle)?.pointSize == 16.5)
        #expect(controller.updateButton.frame.minX == 18)
        let bigChip = try #require(controller.pinBar.chips.first)
        #expect(bigChip.intrinsicContentSize.height == 24)
        #expect(font(bigChip.attributedTitle)?.pointSize == 15.75)
        #expect(bigChip.layer?.cornerRadius == 6)
        #expect(controller.pinBar.frame.height == 24)
        #expect(controller.pinBar.frame.width == bigChip.intrinsicContentSize.width)
        #expect(controller.pinBar.frame.minX - controller.updateButton.frame.maxX == 18)
        #expect(status.minX - controller.pinBar.frame.maxX == 18 - clear)

        controller.theme = plain
        window.layoutIfNeeded()
        #expect(controller.statusFrame == before)
        #expect(controller.statusFont?.pointSize == 11)
        #expect(controller.pinBar.frame.height == 16)
        #expect(font(controller.updateButton.attributedTitle)?.pointSize == 11)
    }

    @Test("A window opened while the text is bigger has its status line that big from the start")
    func statusLineFromTheStart() throws {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), theme: big, contentSize: NSSize(width: 900, height: 500)
        )
        controller.pinBar.pins = [Pin(slot: 1, query: SearchQuery(pattern: "alpha"))]
        let window = try #require(controller.window)
        window.layoutIfNeeded()
        #expect(controller.statusFont?.pointSize == 16.5)
        #expect(controller.statusFrame.minY == 9)
        #expect(controller.grid.frame.minY - controller.statusFrame.maxY == 6)
        #expect(controller.pinBar.frame.height == 24)
        #expect(controller.updateButton.frame.minX == 18)
        #expect(controller.pinBar.frame.minX - controller.updateButton.frame.maxX == 18)
    }

    @Test("Beside something long said, the pins stay whole as the words grow and the window narrows: what was said is cut")
    func pinsStayWhole() throws {
        let (controller, _) = try controller(width: 900)
        let window = try #require(controller.window)
        controller.pinBar.pins = [Pin(slot: 1, query: SearchQuery(pattern: "Notes"))]
        window.layoutIfNeeded()
        controller.say(String(repeating: "something long that was said ", count: 8))
        window.layoutIfNeeded()
        let bar = controller.pinBar
        #expect(bar.frame.width == bar.intrinsicContentSize.width, "at the config's size: \(bar.frame)")

        controller.theme = big
        window.layoutIfNeeded()
        #expect(bar.frame.width == bar.intrinsicContentSize.width, "bigger: \(bar.frame) \(bar.intrinsicContentSize)")
        #expect(controller.statusShown.count < controller.statusText.count, "what was said is cut")

        controller.theme = plain
        window.layoutIfNeeded()
        #expect(bar.frame.width == bar.intrinsicContentSize.width, "back: \(bar.frame)")

        window.setContentSize(NSSize(width: 600, height: 500))
        window.layoutIfNeeded()
        #expect(bar.frame.width == bar.intrinsicContentSize.width, "narrower: \(bar.frame)")
        #expect(controller.statusShown.hasPrefix("something long"), "\(controller.statusShown)")
    }

    @Test("Something long said is fitted again to the status line when its words grow and shrink")
    func statusFits() throws {
        let (controller, _) = try controller(width: 900)
        let window = try #require(controller.window)
        controller.say(String(repeating: "something long that was said ", count: 8))
        window.layoutIfNeeded()
        /// How many characters fit in the status text's room, in `font`.
        func columns(_ font: NSFont) -> Int {
            let advance = ("0" as NSString).size(withAttributes: [.font: font]).width
            return Int(((controller.statusFrame.width - 4) / advance).rounded(.down))
        }
        let shown = controller.statusShown
        #expect(shown.count < controller.statusText.count, "what was said is cut to fit")
        #expect(shown.count <= columns(plain.mono(11)))

        controller.theme = big
        window.layoutIfNeeded()
        // Bigger letters in about the same room: fewer of them.
        #expect(controller.statusShown.count < shown.count, "\(controller.statusShown)")
        #expect(controller.statusShown.count <= columns(big.mono(11)), "\(controller.statusShown)")

        controller.theme = plain
        window.layoutIfNeeded()
        #expect(controller.statusShown == shown)
    }

    @Test("A narrow status line offers whole pins or a menu and keeps both actions")
    func crowdedStatus() throws {
        let (host, _) = try controller()
        let window = try #require(host.window)
        host.theme = big
        host.versionLabel = "v0.1.100"
        host.updateLabel = "Get update"
        let bar = host.pinBar
        bar.pins = (1...4).map { Pin(slot: $0, query: SearchQuery(pattern: "Long pinned search number \($0)")) }
        window.setContentSize(NSSize(width: 440, height: 300))
        window.layoutIfNeeded()
        let buttons = try #require(window.contentView).subviews.compactMap { $0 as? NSButton }
        let actions = buttons.filter { $0.title == "Activity" || $0.title == "More" }
        #expect(actions.count == 2)
        for action in actions {
            #expect(!action.isHidden && action.frame.maxX <= window.frame.width)
        }
        for chip in bar.chips where !chip.isHidden {
            #expect(bar.bounds.contains(chip.frame))
        }
        #expect(bar.subviews.contains { !($0 is PinChip) && !$0.isHidden && bar.bounds.contains($0.frame) })
    }

    @Test("Find in Files leaves space to type beside zoomed options and keeps results reachable")
    func compactSearch() throws {
        let host = try window(on: TestFolder(["example.py": ""]))
        let window = try #require(host.window)
        host.theme = big
        host.showFindInFiles(nil)
        window.setContentSize(NSSize(width: 430, height: 265))
        host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
        window.layoutIfNeeded()
        let panel = host.searchPanel
        #expect(panel.field.frame.width >= 80)
        #expect(panel.replaceField.frame.width >= 80)
        let files = try #require(panel.list.enclosingScrollView)
        #expect(files.frame.height >= 32)
    }

    @Test("A narrow workspace leaves room to type in both fields and restores the preferred sidebar")
    func narrowWorkspace() throws {
        let host = try window(on: TestFolder(["example.py": "print(42)"]))
        let window = try #require(host.window)
        host.theme = big
        host.showReplace(nil)
        let find = host.findBar
        find.field.stringValue = "Keep this query"
        find.countLabel.stringValue = "10000 of 100000"
        for width: CGFloat in [460, 780, 450, 1200] {
            window.setContentSize(NSSize(width: width, height: 390))
            host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
            window.layoutIfNeeded()
            #expect(find.bounds.width >= 200)
            if width == 450 {
                #expect(!find.moreButton.isHidden)
                let menu = find.overflowMenu()
                let match = try #require(menu.item(withTitle: "Match Case"))
                #expect(menu.item(withTitle: "Replace All") != nil)
                #expect(!find.caseButton.isOn)
                menu.performActionForItem(at: menu.index(of: match))
                #expect(find.caseButton.isOn)
            }
            #expect(find.field.frame.width >= 80)
            #expect(find.replaceField.frame.width >= 80)
            #expect(find.field.stringValue == "Keep this query")
            for chip in find.subviews.compactMap({ $0 as? ChipButton }) where !chip.isHidden {
                #expect(find.bounds.contains(chip.frame), "\(chip.toolTip ?? "") at \(width)")
            }
        }
        #expect(host.sidebar.frame.width == 360)
        #expect(!find.caseButton.isHidden && !find.replaceAllButton.isHidden)
        #expect(find.caseButton.isOn && find.moreButton.isHidden)
    }

    @Test("Zoomed chat in a short window keeps a draft, transcript and actions in reach")
    func compactChat() throws {
        let host = try window(on: TestFolder(["test.py": ""]))
        host.showChat(nil)
        defer { host.discardChat() }
        let pane = try #require(host.chat)
        let window = try #require(host.window)
        pane.setModels(["model"])
        pane.model.selectItem(at: 1)
        host.theme = big
        pane.prompt.string = String(repeating: "A long draft\n", count: 12)
        pane.textDidChange(Notification(name: NSText.didChangeNotification, object: pane.prompt))
        for height: CGFloat in [265, 350, 580] {
            window.setContentSize(NSSize(width: 525, height: height))
            host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
            window.layoutIfNeeded()
            let actions = try #require(pane.sendButton.superview)
            for button in actions.subviews.compactMap({ $0 as? NSButton }) + [pane.reload] where !button.isHiddenOrHasHiddenAncestor {
                let frame = button.convert(button.bounds, to: host.chatDock)
                #expect(frame.width >= button.intrinsicContentSize.width - 1, "\(button.title) at \(height)")
                #expect(frame.minX >= 0 && frame.maxX <= host.chatDock.bounds.width)
            }
            #expect(pane.chatScroll.frame.height >= 48)
            #expect(pane.composer.frame.height >= 35)
        }
    }

    @Test("A zoomed command palette fits a narrow window")
    func narrowPalette() throws {
        let (host, _) = try controller(width: 450)
        let window = try #require(host.window)
        let palette = PaletteController(model: PaletteModel(items: []), theme: big)
        palette.show(over: window)
        defer { palette.close() }
        let sheet = try #require(window.childWindows?.last)
        #expect(sheet.frame.width < window.frame.width)
        #expect(sheet.frame.width >= 360)
    }

    @Test("Short Git Changes keeps a scrollable file list above the draft")
    func shortChanges() throws {
        let host = try window(on: TestFolder(["example.py": ""]))
        host.theme = big
        let window = try #require(host.window)
        window.setContentSize(NSSize(width: 790, height: 260))
        let panel = host.changesPanel
        panel.messageField.stringValue = String(repeating: "commit message ", count: 12)
        window.layoutIfNeeded()
        let files = try #require(panel.list.enclosingScrollView)
        #expect(files.frame.height >= 32)
        #expect(files.frame.maxY < panel.messageField.frame.minY)
        #expect(panel.search.frame.maxY <= files.frame.minY)
        #expect(panel.messageField.frame.maxY <= panel.commitButton.frame.minY)
    }

    @Test("Find, Replace, the window header, Git metadata and preview titles track zoom and reset")
    func workspaceZoom() throws {
        let (controller, session) = try controller()
        controller.showFind(nil)
        controller.window?.layoutIfNeeded()
        let find = controller.findBar
        let height = find.frame.height
        let git = GitHistoryBrowser(theme: plain)
        let preview = FilePreviewView(session: session, theme: plain)
        let graph = FlowCanvasView(theme: plain)
        let initial = graph.wanted
        find.field.stringValue = "Keep my query"
        for look in [big, plain.withFontSize(11), plain] {
            controller.theme = look
            controller.window?.layoutIfNeeded()
            git.restyle(look)
            preview.theme = look
            graph.theme = look
            #expect(controller.editor.theme.font.pointSize == look.font.pointSize)
            #expect(find.theme.scale == look.scale)
            #expect(find.frame.height == look.scaled(height))
            #expect(find.field.font == look.mono(12))
            #expect(find.countLabel.font == look.mono(11))
            #expect(find.field.stringValue == "Keep my query")
            #expect(controller.header.font == look.mono(11))
            #expect(git.path.font == look.mono(11))
            #expect(git.hashButton.font == look.mono(11))
            #expect(preview.title.font == look.mono(12, weight: .medium))
            #expect(graph.wanted.width == initial.width * look.scale)
        }
        controller.showReplace(nil)
        controller.theme = big
        controller.window?.layoutIfNeeded()
        #expect(find.frame.height == big.scaled(FindBarView.heightWithReplace))
        #expect(find.replaceField.font == big.mono(12))
        #expect(find.replaceButton.frame.maxY <= find.bounds.height)
        #expect(find.replaceButton.frame.maxY < find.caseButton.frame.minY || find.replaceButton.frame.minY > find.caseButton.frame.maxY)
    }

    @Test("Flow forms, new controls, prose and code in hover help follow the window zoom once")
    func panelZoom() throws {
        let (host, _) = try controller()
        let console = FlowConsoleView(theme: plain)
        let label = NSTextField(labelWithString: "Step")
        let original = try #require(label.font).pointSize
        console.show([label], keepScroll: false)
        for look in [big, big, plain.withFontSize(11), plain] {
            host.theme = look
            console.theme = look
            #expect(console.sidebar.rowHeight == look.scaled(24))
            #expect(abs(try #require(label.font).pointSize - original * look.scale) < 0.01)
            let fresh = NSTextField(labelWithString: "Path")
            console.show([label, fresh], keepScroll: true)
            #expect(abs(try #require(fresh.font).pointSize - original * look.scale) < 0.01)
            let help = [host.drawn("Message", markdown: true), TipStyle.prose("Warning", theme: look),
                        TipStyle.code("signature", emphasis: NSRange(location: 0, length: 2), theme: look)]
            for text in help {
                let font = try #require(text.attribute(.font, at: 0, effectiveRange: nil) as? NSFont)
                #expect(abs(font.pointSize - TipStyle.size * look.scale) < 0.01)
            }
        }
    }

    @Test("A palette row scales both the result and shortcut")
    func paletteZoom() throws {
        let item = PaletteItem(title: "Open File", detail: "Cmd+O") {}
        let model = PaletteModel(items: [item])
        let result = try #require(model.results.first)
        let row = PaletteRow(result: result, selected: true, theme: big)
        let labels = row.subviews.compactMap { $0 as? NSTextField }
        #expect(labels.count == 2)
        #expect(labels.contains { $0.font == big.mono(11) })
        #expect(labels.contains { ($0.attributedStringValue.attribute(.font, at: 0, effectiveRange: nil) as? NSFont)?.pointSize == 19.5 })
    }
}
