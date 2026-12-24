import AppKit
import DriftCore

// The breadcrumbs: the bar over the panes that says where the caret of
// the pane with the keyboard is. They follow the caret as it moves.
// Clicking a thing in the file goes to its name, as Go to Symbol does;
// clicking a folder or the file lists what is beside it in its folder,
// and choosing a file opens it and choosing a folder lists what is in
// that.
//
// The outline they come from is asked for again when the document in
// front changes, and, while it is being typed in, a moment after the
// typing stops: the caret moves on the outline it has.

/// What a window keeps for its breadcrumbs.
struct BreadcrumbState {
    /// Which document, at which revision and in which language, an
    /// outline is of.
    struct Source: Equatable {
        var document: DocumentID
        var revision: UInt64
        var language: String?
    }

    /// The outline the crumbs come from, and what it is of.
    var outline: [OutlineSymbol] = []
    var source: Source?
    /// Whether a parse was still owed when the outline was asked for:
    /// it is to be asked for again, though the text has not changed.
    var pending = false
    /// Asks for the outline again a moment after the last change.
    var timer: Timer?
    /// What clicking the last crumb on a path listed. Kept for a test to
    /// choose from.
    var choices: [PaletteItem] = []
    /// How tall the bar is: nothing while it is hidden.
    var height: NSLayoutConstraint?
}

extension EditorWindowController {
    /// How long after the last change the outline is asked for again.
    static let breadcrumbPause: TimeInterval = 0.2

    /// What clicking a crumb on a path last listed.
    var breadcrumbChoices: [PaletteItem] { crumbState.choices }

    /// What will ask for the outline again, while that is waiting.
    var breadcrumbTimer: Timer? { crumbState.timer }

    /// Puts the bar between the tabs and the panes, and has it tell the
    /// window which crumb was clicked.
    func wireBreadcrumbs() {
        let bar = breadcrumbBar
        let height = bar.heightAnchor.constraint(equalToConstant: 0)
        crumbState.height = height
        NSLayoutConstraint.activate([
            bar.topAnchor.constraint(equalTo: tabBar.bottomAnchor),
            bar.leadingAnchor.constraint(equalTo: tabBar.leadingAnchor),
            bar.trailingAnchor.constraint(equalTo: tabBar.trailingAnchor),
            height,
        ])
        bar.onChoose = { [weak self] index in self?.chooseCrumb(index) }
    }

    /// Gives the bar its height at the size the look draws it, or none
    /// while it is hidden.
    func layOutBreadcrumbs() {
        crumbState.height?.constant = breadcrumbBar.isHidden ? 0 : breadcrumbBar.barHeight
    }

    /// Brings the crumbs up to date with `info`, what the document in
    /// front says of itself. There are none, and no bar, for a document
    /// that is no file, and in a Quick Edit window.
    func updateBreadcrumbs(_ info: DocumentInfo) {
        guard !isQuickEdit, let path = info.path else {
            showBreadcrumbs(false)
            return
        }
        let source = BreadcrumbState.Source(document: info.id, revision: info.revision, language: info.language)
        if let had = crumbState.source, had.document == source.document, had.language == source.language {
            // The same document, typed in or still being parsed: asked
            // again when that settles.
            if had != source || crumbState.pending { askOutlineSoon() }
        } else {
            askOutline(source)
        }
        let relative = workspace?.relativePath(of: path)
        breadcrumbBar.crumbs = Breadcrumbs.crumbs(file: path, relative: relative, symbols: crumbState.outline, caret: info.caret)
        breadcrumbBar.outside = isOutsideFolders(path)
            ? workspace.map { Breadcrumbs.outside(file: path, of: $0.name, home: NSHomeDirectory()) } : nil
        showBreadcrumbs(true)
    }

    private func showBreadcrumbs(_ shows: Bool) {
        if !shows { breadcrumbBar.crumbs = [] }
        guard breadcrumbBar.isHidden == shows else { return }
        breadcrumbBar.isHidden = !shows
        layOutBreadcrumbs()
    }

    /// Asks for the document's outline now.
    private func askOutline(_ source: BreadcrumbState.Source) {
        crumbState.timer?.invalidate()
        crumbState.timer = nil
        let asked = try? editorDocument.outlineSoFar()
        crumbState.outline = asked?.symbols ?? []
        crumbState.pending = asked?.pending ?? false
        crumbState.source = source
    }

    /// Asks for the outline again a moment from now, unless that is
    /// already waiting; the crumbs then follow.
    private func askOutlineSoon() {
        guard crumbState.timer == nil else { return }
        crumbState.timer = Timer.scheduledTimer(withTimeInterval: Self.breadcrumbPause, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.crumbState.timer = nil
                guard let info = try? self.editorDocument.info() else { return }
                self.askOutline(BreadcrumbState.Source(document: info.id, revision: info.revision, language: info.language))
                self.updateBreadcrumbs(info)
            }
        }
    }

    /// What clicking crumb number `index` does.
    private func chooseCrumb(_ index: Int) {
        let crumbs = breadcrumbBar.crumbs
        guard crumbs.indices.contains(index) else { return }
        let crumb = crumbs[index]
        if let position = crumb.position {
            jump(to: position)
            window?.makeFirstResponder(editor)
        } else if let path = crumb.path {
            listBeside(path)
        }
    }

    /// Lists what is in the folder `path` is in, from the window's
    /// folder: choosing a file opens it, and choosing a folder lists
    /// what is in that.
    private func listBeside(_ path: String) {
        listFolder(Breadcrumbs.Crumb.folder(of: path))
    }

    private func listFolder(_ folder: String) {
        guard let workspace, let entries = try? workspace.children(of: folder) else { return }
        let items = entries.map { entry in
            switch entry.kind {
            case .folder:
                PaletteItem(title: entry.name, detail: "folder") { [weak self] in self?.listFolder(entry.path) }
            case .file:
                PaletteItem(title: entry.name, detail: folder) { [weak self] in self?.jump(toFile: entry.path) }
            }
        }
        crumbState.choices = items
        showList(items, placeholder: folder.isEmpty ? "In \(workspace.name)" : "In \(folder)", emptyMessage: "Nothing is in this folder")
    }
}
