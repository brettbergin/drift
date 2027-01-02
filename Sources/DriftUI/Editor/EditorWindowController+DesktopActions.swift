import AppKit
import DriftCore

/// The payload stays with the native menu item, never a row number that
/// may refer to a different document by the time tracking finishes.
@MainActor
final class DesktopMenuItem: NSMenuItem {
    private var run: (() -> Void)?

    init(_ title: String, id: String? = nil, run: @escaping () -> Void) {
        self.run = run
        super.init(title: title, action: #selector(invoke), keyEquivalent: "")
        target = self
        identifier = id.map { NSUserInterfaceItemIdentifier($0) }
    }

    required init(coder: NSCoder) { super.init(coder: coder) }

    static func copyText(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    @objc private func invoke() { run?() }
}

extension EditorWindowController {
    func validateDesktopAction(_ item: NSMenuItem) -> Bool? {
        switch item.action {
        case #selector(askAboutSelection(_:)):
            return workspace != nil && (try? editorDocument.selectedText().contains { !$0.isEmpty }) == true
        case #selector(editCurrentFile(_:)):
            return currentTab.path.flatMap { workspace?.file(absolute: $0) } != nil
        case #selector(copyTreePaths(_:)), #selector(copyTreeRelative(_:)):
            return !fileTree.tree.selectedEntries.isEmpty
        case #selector(treeSide(_:)):
            let selected = fileTree.tree.selectedEntries
            return selected.count == 1 && selected.first?.kind == .file
        case #selector(pinTab(_:)):
            item.title = pinTitle(currentItem)
            return true
        case #selector(copyFilePath(_:)), #selector(revealTab(_:)):
            return currentItem.path != nil
        case #selector(copyRelativePath(_:)):
            return relative(currentItem) != nil
        case #selector(closeOtherSavedTabs(_:)), #selector(closeSavedTabs(_:)):
            return strip.count > 1 && !closable(except: item.action == #selector(closeOtherSavedTabs(_:)) ? currentItem : nil).isEmpty
        default: return nil
        }
    }

    @objc public func showContextMenu(_ sender: Any?) {
        if let label = window?.firstResponder as? ClickLabel, let menu = label.menu {
            menu.popUp(positioning: nil, at: NSPoint(x: 8, y: label.bounds.midY), in: label)
            return
        }
        if let list = window?.firstResponder as? FlowListView {
            list.onMenu?(list.flows.selection)?.popUp(positioning: nil,
                at: NSPoint(x: 20, y: list.visibleRect.midY), in: list)
            return
        }
        if let list = window?.firstResponder as? SearchResultsView, let index = list.results.selection {
            list.actions(at: index)?.popUp(positioning: nil, at: NSPoint(x: 24, y: list.rowFrame(index).midY), in: list)
            return
        }
        if let list = window?.firstResponder as? ChangesListView, let index = list.changes.selection,
           let line = list.outline.line(for: index) {
            list.actions(at: line)?.popUp(positioning: nil, at: NSPoint(x: 24, y: list.lineFrame(line).midY), in: list)
            return
        }
        if let rows = window?.firstResponder as? GitRowsView {
            let selected = (rows as? GitReviewRows)?.selection
            let index = selected ?? (rows as? DiffView).flatMap { view in
                view.sheet.rows.firstIndex { $0.hunk != nil && $0.hunk == view.sheet.selected }
            }
            if let index {
                let menu: NSMenu? = switch rows {
                case let log as GitLogView: log.actions(at: index)
                case let files as CommitFilesView: files.actions(at: index)
                case let diff as DiffView: diff.actions(at: index)
                case let activity as ActivityRows: activity.actions(at: index)
                case let review as ReviewFiles: review.actions(at: index)
                default: nil
                }
                menu?.popUp(positioning: nil, at: NSPoint(x: 24, y: rows.rowFrame(index).midY), in: rows)
                return
            }
        }
        if window?.firstResponder === fileTree, let row = fileTree.tree.selection {
            let frame = fileTree.rowFrame(row)
            let at = NSPoint(x: frame.midX, y: frame.midY)
            fileTree.actions(at: at).popUp(positioning: nil, at: at, in: fileTree)
        } else if window?.firstResponder === editor || sender is NSButton {
            let caret = editor.caretRect()
            editorMenu(for: editor)?.popUp(positioning: nil, at: NSPoint(x: caret.minX, y: caret.maxY), in: editor)
        }
    }

    @objc public func askAboutSelection(_: Any?) { prepareAssistant(edit: false) }
    @objc public func editCurrentFile(_: Any?) { prepareAssistant(edit: true) }

    private func prepareAssistant(edit: Bool) {
        if chatDock.isHidden { showChat(nil) }
        guard let chat, chat.root == workspace?.root else { return }
        chat.prepareFromEditor(edit: edit)
    }

    private func copyPaths(_ paths: [String]) {
        guard !paths.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(paths.joined(separator: "\n"), forType: .string)
        say(paths.count == 1 ? "Path copied." : "\(paths.count) paths copied.")
    }

    @objc public func copyTreePaths(_: Any?) {
        copyPaths(fileTree.tree.selectedEntries.compactMap { wholePath(ofTreePath: $0.path) })
    }

    @objc public func copyTreeRelative(_: Any?) {
        copyPaths(fileTree.tree.selectedEntries.compactMap { treeSpot($0.path)?.relative }.map { $0.isEmpty ? "." : $0 })
    }

    @objc public func treeSide(_: Any?) {
        let files = fileTree.tree.selectedEntries
        guard files.count == 1, let file = files.first, file.kind == .file,
              let path = wholePath(ofTreePath: file.path) else { return }
        do {
            let doc = try EditorDocument.open(path: path, in: editorDocument.session)
            guard split(toward: .right) != nil else { return }
            openInPlaceOfBlank(doc)
        } catch { show(error, doing: "open file in") }
    }

    private func relative(_ tab: any PaneTab) -> String? {
        guard let path = tab.path else { return nil }
        return folder(of: path)?.relativePath(of: path)
    }

    private func pinTitle(_ tab: any PaneTab) -> String {
        pinnedTabs.contains(tab.id) ? "Unpin Tab" : "Pin Tab"
    }

    private func closable(except keep: (any PaneTab)?) -> [WindowTab] {
        tabs.filter { tab in
            tab !== keep && !pinnedTabs.contains(tab.id) && !tab.isScratch && !tab.isDirty &&
                tab.path != nil
        }
    }

    @objc public func pinTab(_: Any?) { tabAction("tab.pin", currentItem) }
    @objc public func showOpenTabs(_: Any?) {
        let items = strip.map { tab in
            let label = (pinnedTabs.contains(tab.id) ? "◆ " : "") + tab.title + (tab.isDirty ? " •" : "")
            return PaletteItem(title: label, detail: tab.path ?? "Unsaved") { [weak self, weak tab] in
                guard let self, let tab, strip.contains(where: { $0 === tab }) else { return }
                select(tab)
            }
        }
        showList(items, placeholder: "Search open tabs", emptyMessage: "No open tabs")
    }
    @objc public func copyFilePath(_: Any?) { tabAction("tab.copy_path", currentItem) }
    @objc public func copyRelativePath(_: Any?) { tabAction("tab.copy_relative", currentItem) }
    @objc public func revealTab(_: Any?) { tabAction("tab.reveal", currentItem) }
    @objc public func closeSavedTabs(_: Any?) { tabAction("tab.close_saved", currentItem) }
    @objc public func closeOtherSavedTabs(_: Any?) { tabAction("tab.close_others", currentItem) }

    private func tabAction(_ id: String, _ tab: any PaneTab) {
        guard strip.contains(where: { $0 === tab }) else { return }
        switch id {
        case "tab.pin":
            if !pinnedTabs.insert(tab.id).inserted { pinnedTabs.remove(tab.id) }
            (tab as? WindowTab)?.isPreview = false
            refresh()
        case "tab.list": showOpenTabs(nil)
        case "tab.copy_path": if let path = tab.path { copyPaths([path]) }
        case "tab.copy_relative": if let path = relative(tab) { copyPaths([path]) }
        case "tab.reveal":
            if let path = tab.path { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)]) }
        case "tab.close_others", "tab.close_saved":
            for other in closable(except: id == "tab.close_others" ? tab : nil).reversed() {
                guard strip.count > 1, strip.contains(where: { $0 === other }), !other.isDirty,
                      (try? other.document.info().dirty) == false else { continue }
                if !close(other) { break }
            }
        default: break
        }
    }

    func tabActions(_ tab: any PaneTab, in menu: NSMenu) {
        let saved = closable(except: nil)
        let groups = DesktopActions.sections(DesktopActions.shared.tab) { id in
            switch id {
            case "tab.copy_path", "tab.reveal": tab.path != nil
            case "tab.copy_relative": relative(tab) != nil
            case "tab.close_others": saved.contains { $0 !== tab }
            case "tab.close_saved": strip.count > 1 && !saved.isEmpty
            default: true
            }
        }
        for group in groups {
            if menu.numberOfItems > 0 { menu.addItem(.separator()) }
            for id in group {
                guard let command = MainMenu.command(id) else { continue }
                let title = id == "tab.pin" ? pinTitle(tab) : command.title
                menu.addItem(DesktopMenuItem(title, id: id) { [weak self, weak tab] in
                    if let tab { self?.tabAction(id, tab) }
                })
            }
        }
    }
}
