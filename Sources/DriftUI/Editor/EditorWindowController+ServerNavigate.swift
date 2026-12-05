import AppKit
import DriftCore

// Getting around by what a language server knows: where a name is
// defined, implemented, and used, and who calls what.
//
// A server is asked and not waited for. While it is being asked the
// window goes on as it was; the answer, when it comes, is acted on only
// if the caret is still where it was asked from. For Go to Definition
// the folder's own index of names has an answer at once, so a server
// that has nothing to say, says no, or takes longer than a person
// would wait is passed over for it.

extension EditorWindowController {
    /// How long Go to Definition gives a server before it goes by the
    /// folder's index instead, in seconds.
    static let navigationPatience: TimeInterval = 0.6

    /// Forgets what the server was last asked for this window: its
    /// answer, if it comes, is not for anyone.
    private func forgetNavigation() {
        navigationTimer?.invalidate()
        navigationTimer = nil
        pendingNavigation = nil
        navigationFallback = nil
        navigationToken += 1
    }

    /// Stops waiting for the server: calls off what it was asked, and
    /// does what would have been done had there been no server.
    func giveUpOnNavigation() {
        guard let pending = pendingNavigation else { return }
        let fallback = navigationFallback
        servers.cancel(pending)
        forgetNavigation()
        fallback?()
    }

    /// Asks the document's server for the places of the name at the
    /// caret, and has `then` called with them if there are any and the
    /// caret has not moved; `otherwise` is called if the server has
    /// none, refuses, or (given `patience`) takes too long. False,
    /// with nothing asked, if there is no server that can say.
    private func askServer(
        for kind: LanguageServers.Place, patience: TimeInterval?, then: @escaping ([LanguageServers.Location]) -> Void,
        otherwise: @escaping () -> Void
    ) -> Bool {
        let document = editorDocument
        guard servers.isServing(document), servers.can(kind.capability, for: document), let here = currentPlace() else {
            return false
        }
        giveUpOnNavigation()
        let token = navigationToken
        let asked = try? servers.places(kind, in: document, at: nil) { [weak self] result in
            MainActor.assumeIsolated {
                self?.placesAnswered(result, asking: token, from: here, then: then, otherwise: otherwise)
            }
        }
        guard let asked else { return false }
        pendingNavigation = asked
        navigationFallback = otherwise
        if let patience {
            navigationTimer = Timer.scheduledTimer(withTimeInterval: patience, repeats: false) { [weak self] _ in
                MainActor.assumeIsolated { self?.giveUpOnNavigation() }
            }
        }
        return true
    }

    /// The server has said where a name is, or that it cannot.
    private func placesAnswered(
        _ result: Result<[LanguageServers.Location], LanguageServers.Failure>, asking token: Int, from here: JumpPlace,
        then: ([LanguageServers.Location]) -> Void, otherwise: () -> Void
    ) {
        guard token == navigationToken else { return }
        forgetNavigation()
        // Asked from somewhere the caret no longer is: nobody is
        // waiting for this.
        guard currentPlace() == here else { return }
        if case let .success(places) = result, !places.isEmpty {
            then(places)
        } else {
            otherwise()
        }
    }

    /// A path as a list shows it: from the folder's root, for a file of
    /// the folder.
    private func shown(_ path: String) -> String {
        workspace?.relativePath(of: path) ?? path
    }

    /// `places` as rows of a list: each its line of text, with its file
    /// and line beside it. Choosing one goes to it.
    func placeItems(_ places: [LanguageServers.Location]) -> [PaletteItem] {
        places.map { place in
            let line = place.text?.trimmingCharacters(in: .whitespaces) ?? ""
            return PaletteItem(
                title: line.isEmpty ? (place.path as NSString).lastPathComponent : line,
                detail: "\(shown(place.path)):\(place.line + 1)"
            ) { [weak self] in self?.jump(toPath: place.path, at: place.position) }
        }
    }

    /// Goes to the one of `places`, or puts up a list of them.
    private func go(to places: [LanguageServers.Location], titled title: String) {
        if places.count == 1 {
            jump(toPath: places[0].path, at: places[0].position)
        } else {
            lastPlaces = places
            showList(placeItems(places), placeholder: title, emptyMessage: nil)
        }
    }

    // MARK: Definition, implementation, type

    /// Goes to where the name at the caret is defined: where its
    /// language's server says, if there is one and it says in time;
    /// and otherwise where the folder's index of names says.
    @objc public func goToDefinition(_: Any?) {
        guard let asked = definitionChoice() else {
            say("No name at the caret")
            return
        }
        let byIndex = { [weak self] in
            guard let self else { return }
            goToDefinition(byIndex: asked)
        }
        let asking = askServer(for: .definition, patience: Self.navigationPatience, then: { [weak self] places in
            self?.go(to: places, titled: "Definitions of \(asked.name)")
        }, otherwise: byIndex)
        if !asking { byIndex() }
    }

    /// Goes where only a server can say: where the name at the caret
    /// is implemented, or where its type is defined.
    private func goTo(_ kind: LanguageServers.Place, called what: String) {
        guard let name = (try? editorDocument.wordAtCaret()) ?? nil else {
            say("No name at the caret")
            return
        }
        guard let server = servers.server(for: editorDocument) else {
            say("No language server is serving this file")
            return
        }
        let asking = askServer(for: kind, patience: nil, then: { [weak self] places in
            self?.go(to: places, titled: "\(what.prefix(1).uppercased() + what.dropFirst())s of \(name)")
        }, otherwise: { [weak self] in
            self?.say("\(server.name) knows of no \(what) of \(name)")
        })
        if !asking { say("\(server.name) cannot say where names are \(kind == .implementation ? "implemented" : "typed")") }
    }

    @objc public func goToImplementation(_: Any?) {
        goTo(.implementation, called: "implementation")
    }

    @objc public func goToTypeDefinition(_: Any?) {
        goTo(.typeDefinition, called: "type definition")
    }

    // MARK: References

    /// Lists where the name at the caret is used: where its language's
    /// server says, if there is one; and otherwise every place in the
    /// folder the name is written, whole and as it is.
    @objc public func findReferences(_: Any?) {
        guard workspace != nil else { return }
        guard let name = (try? editorDocument.wordAtCaret()) ?? nil else {
            say("No name at the caret")
            return
        }
        let server = servers.server(for: editorDocument)?.name ?? ""
        let asking = askServer(for: .references, patience: nil, then: { [weak self] places in
            guard let self else { return }
            search.show(places: places, of: name, by: server)
            restoreHighlight(preferringSearch: true)
            window?.makeFirstResponder(searchPanel.list)
        }, otherwise: { [weak self] in
            self?.searchForReferences(name)
        })
        guard asking else {
            searchForReferences(name)
            return
        }
        // The panel, saying who is being asked, while they are.
        setSearchPanel(for: name)
        showSide(.search)
        search.showAsking(server)
    }

    // MARK: Who calls what

    /// One call as a row: the other function, what it is, where the
    /// row goes, and how many calls there are if more than one.
    func callItems(_ calls: [LanguageServers.Call], direction: LanguageServers.CallDirection) -> [PaletteItem] {
        calls.map { call in
            // A caller is gone to where it calls; a callee to where it
            // is defined.
            let goes = direction == .incoming ? call.sites.first?.start ?? call.item.position : call.item.position
            var detail = "\(call.item.kind)   \(shown(call.item.path)):\(goes.line + 1)"
            if call.sites.count > 1 { detail += "   \(call.sites.count) calls" }
            return PaletteItem(title: call.item.name, detail: detail) { [weak self] in
                self?.jump(toPath: call.item.path, at: goes)
            }
        }
    }

    private func showCalls(_ direction: LanguageServers.CallDirection) {
        let document = editorDocument
        guard let server = servers.server(for: document) else {
            say("No language server is serving this file")
            return
        }
        guard servers.can(.callHierarchy, for: document), let here = currentPlace() else {
            say("\(server.name) cannot say who calls what")
            return
        }
        giveUpOnNavigation()
        let token = navigationToken
        let name = server.name
        pendingNavigation = try? servers.callHierarchy(in: document, at: nil) { [weak self] started in
            MainActor.assumeIsolated {
                self?.hierarchyStarted(started, asking: token, from: here, direction: direction, by: name)
            }
        }
    }

    /// The server has said which function is at the caret, or that
    /// none is: it is asked who calls that one, or whom it calls.
    private func hierarchyStarted(
        _ started: Result<[LanguageServers.CallItem], LanguageServers.Failure>, asking token: Int, from here: JumpPlace,
        direction: LanguageServers.CallDirection, by server: String
    ) {
        guard token == navigationToken else { return }
        forgetNavigation()
        guard currentPlace() == here else { return }
        guard case let .success(items) = started, let item = items.first else {
            say("No function at the caret, as far as \(server) knows")
            return
        }
        let token = navigationToken
        pendingNavigation = try? servers.calls(direction, of: item) { [weak self] answer in
            MainActor.assumeIsolated {
                self?.callsAnswered(answer, asking: token, of: item, direction: direction)
            }
        }
    }

    private func callsAnswered(
        _ answer: Result<[LanguageServers.Call], LanguageServers.Failure>, asking token: Int,
        of item: LanguageServers.CallItem, direction: LanguageServers.CallDirection
    ) {
        guard token == navigationToken else { return }
        forgetNavigation()
        switch answer {
        case let .failure(why):
            say(why.message)
        case let .success(calls) where calls.isEmpty:
            say(direction == .incoming ? "Nothing calls \(item.name)" : "\(item.name) calls nothing")
        case let .success(calls):
            lastCalls = calls
            showList(
                callItems(calls, direction: direction),
                placeholder: direction == .incoming ? "Callers of \(item.name)" : "Called by \(item.name)",
                emptyMessage: nil
            )
        }
    }

    /// Lists who calls the function at the caret; choosing one goes to
    /// where it does.
    @objc public func showCallers(_: Any?) {
        showCalls(.incoming)
    }

    /// Lists whom the function at the caret calls; choosing one goes
    /// to it.
    @objc public func showCallees(_: Any?) {
        showCalls(.outgoing)
    }
}
