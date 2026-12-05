import AppKit
import Testing
@testable import DriftUI

@MainActor
@Suite("Palette")
struct PaletteTests {
    /// Records which items were run.
    private final class Log {
        var ran: [String] = []
        var lines: [UInt64] = []
    }

    private func model(_ titles: [String], log: Log) -> PaletteModel {
        let model = PaletteModel(items: titles.map { title in
            PaletteItem(title: title, detail: "") { log.ran.append(title) }
        })
        model.onGoToLine = { log.lines.append($0) }
        return model
    }

    private let commands = ["New", "Open...", "Save", "Save As...", "Select All", "Undo", "Command Palette..."]

    @Test("With nothing typed, everything is listed in its own order")
    func unfiltered() {
        let model = model(commands, log: Log())
        #expect(model.results.map(\.item.title) == commands)
        #expect(model.selected == 0)
    }

    @Test("A list can be given other items while it is up: what is typed still narrows them, and what was selected stays")
    func replacing() {
        let log = Log()
        let model = model(["clangd", "pyright", "gopls"], log: log)
        model.moveSelection(by: 1)
        #expect(model.results[model.selected].item.title == "pyright")
        model.replace(items: ["gopls", "pyright", "rust-analyzer"].map { title in
            PaletteItem(title: title, detail: "running") { log.ran.append("new " + title) }
        })
        #expect(model.results.map(\.item.title) == ["gopls", "pyright", "rust-analyzer"])
        #expect(model.results.map(\.item.detail) == ["running", "running", "running"])
        #expect(model.results[model.selected].item.title == "pyright", "what was selected is, where it now is")
        model.activate()
        #expect(log.ran == ["new pyright"])
        // What has been typed still narrows.
        model.query = "ru"
        model.replace(items: ["rust-analyzer", "ruff", "gopls"].map { PaletteItem(title: $0, detail: "") {} })
        #expect(Set(model.results.map(\.item.title)) == ["rust-analyzer", "ruff"])
        // What was selected has gone: the first is.
        model.query = ""
        model.replace(items: [PaletteItem(title: "only", detail: "") {}])
        #expect(model.selected == 0)
    }

    @Test("Typing narrows and ranks the list")
    func filtering() {
        let model = model(commands, log: Log())
        model.query = "sa"
        #expect(model.results.map(\.item.title) == ["Save", "Save As...", "Select All"])
        #expect(model.results[2].positions == [0, 7])
        model.query = "cp"
        #expect(model.results.first?.item.title == "Command Palette...")
        model.query = "zzz"
        #expect(model.results.isEmpty)
        model.query = ""
        #expect(model.results.count == commands.count)
    }

    @Test("The selection moves, stops at the ends, and resets when the list changes")
    func selection() {
        let model = model(commands, log: Log())
        model.moveSelection(by: 1)
        model.moveSelection(by: 1)
        #expect(model.selected == 2)
        model.moveSelection(by: -5)
        #expect(model.selected == 0)
        model.moveSelection(by: 99)
        #expect(model.selected == commands.count - 1)
        model.query = "s"
        #expect(model.selected == 0)
    }

    @Test("Return runs the selected item")
    func activation() {
        let log = Log()
        let model = model(commands, log: log)
        model.query = "sa"
        model.moveSelection(by: 1)
        #expect(model.activate())
        #expect(log.ran == ["Save As..."])
    }

    @Test("Return with nothing listed does nothing")
    func activationOfNothing() {
        let log = Log()
        let model = model(commands, log: log)
        model.query = "zzz"
        #expect(!model.activate())
        #expect(log.ran.isEmpty)
    }

    @Test("A colon and a number goes to that line")
    func goToLine() {
        let log = Log()
        let model = model(commands, log: log)
        model.query = ":42"
        #expect(model.results.map(\.item.title) == ["Go to line 42"])
        #expect(model.activate())
        #expect(log.lines == [41], "line numbers are shown from 1 and counted from 0")
        #expect(log.ran.isEmpty)
    }

    @Test("A colon without a usable number offers nothing to run", arguments: [":", ":abc", ":0", ":-3", ":4x", ":99999999999999999999999"])
    func goToLineNeedsANumber(query: String) {
        let log = Log()
        let model = model(commands, log: log)
        model.query = query
        #expect(model.results.count == 1)
        #expect(model.results.first?.item.title == "Type a line number")
        #expect(!model.activate())
        #expect(log.lines.isEmpty)
    }

    // MARK: Items from the menu bar

    private final class Receiver: NSObject {
        var received: [String] = []

        @objc func save(_ sender: Any?) { received.append("save") }
        @objc func rename(_ sender: Any?) { received.append("rename") }
    }

    @Test("Every menu item that does something becomes a palette item")
    func itemsFromMenus() {
        let receiver = Receiver()
        let main = NSMenu()
        let file = NSMenu(title: "File")
        let save = NSMenuItem(title: "Save", action: #selector(Receiver.save(_:)), keyEquivalent: "s")
        save.target = receiver
        let saveAs = NSMenuItem(title: "Save As...", action: #selector(Receiver.save(_:)), keyEquivalent: "s")
        saveAs.keyEquivalentModifierMask = [.command, .shift]
        saveAs.target = receiver
        file.addItem(save)
        file.addItem(.separator())
        file.addItem(saveAs)
        file.addItem(NSMenuItem(title: "No Action", action: nil, keyEquivalent: ""))
        let recent = NSMenuItem(title: "Recent", action: nil, keyEquivalent: "")
        recent.submenu = NSMenu(title: "Recent")
        let rename = NSMenuItem(title: "Rename", action: #selector(Receiver.rename(_:)), keyEquivalent: "")
        rename.target = receiver
        recent.submenu?.addItem(rename)
        file.addItem(recent)
        let holder = NSMenuItem()
        holder.submenu = file
        main.addItem(holder)

        let items = PaletteItem.items(from: main)
        #expect(items.map(\.title) == ["Save", "Save As...", "Rename"])
        #expect(items.map(\.detail) == ["File  \u{2318}S", "File  \u{21E7}\u{2318}S", "File > Recent"])
        items[2].run()
        items[0].run()
        #expect(receiver.received == ["rename", "save"])
    }

    @Test("Items the menu has disabled are left out, and so is anything named to be skipped")
    func disabledAndSkipped() {
        let receiver = Receiver()
        let file = NSMenu(title: "File")
        file.autoenablesItems = false
        let save = NSMenuItem(title: "Save", action: #selector(Receiver.save(_:)), keyEquivalent: "")
        save.target = receiver
        let off = NSMenuItem(title: "Off", action: #selector(Receiver.save(_:)), keyEquivalent: "")
        off.target = receiver
        off.isEnabled = false
        let palette = NSMenuItem(title: "Command Palette...", action: #selector(Receiver.rename(_:)), keyEquivalent: "")
        palette.target = receiver
        for item in [save, off, palette] { file.addItem(item) }
        let main = NSMenu()
        let holder = NSMenuItem()
        holder.submenu = file
        main.addItem(holder)
        #expect(PaletteItem.items(from: main, skipping: [#selector(Receiver.rename(_:))]).map(\.title) == ["Save"])
    }
}
