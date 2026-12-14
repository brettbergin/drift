import AppKit
import DriftCore

// The Flow Console's Capabilities section (docs/capabilities.md;
// docs/flow.md, "The census over capabilities"): how the folder does
// each common thing today, ranked by how far each has spread, the quiet
// ones folded away; a capability's ways a page at a time, each with why
// it is the capability; Make This the One Way, Add a Sanctioned Place
// and Stop Holding; the functions that look like a sanctioned way, to
// Confirm or Dismiss; the packages waiting for a person to confirm what
// drift read of them (only what a person confirmed blocks); and the
// packages the folder uses, with Confirm, Unconfirm and Record in the
// Lock (a package whose own files carry the constants of an algorithm or
// a wire protocol says them under it, as evidence that never blocks);
// and what the manifests list that the lock does not record (Not
// Recorded), each with Record as None (docs/flow.md, New packages). What it says is `CapabilitiesConsole`, in DriftCore, in the
// words drift for Linux uses; here it is drawn.

/// Why a way is its capability, once asked: its chains, or why they
/// cannot be said.
enum WhyFound: Equatable {
    case chains([CapabilitiesConsole.Reached])
    case failed(String)
}

/// What a dry run of writing the lock said: what Record in the Lock
/// would change.
struct LockPreview: Equatable {
    var heading: String
    var lines: [String]
    var differs: Bool
}

/// The Capabilities section's census, its read of the packages, and
/// what is open of them.
struct CapsState {
    var pendingStandard: RulePreview?
    /// The census under way or last asked for.
    var census: UInt64?
    /// How it is getting on, while it is.
    var working: CapabilitiesConsole.Census?
    /// What the last census that was done found, and its number.
    var found: CapabilitiesConsole.Census?
    var done: UInt64?
    var timer: Timer?
    /// How many times what is drawn of the census changed: what its
    /// parts are kept by.
    var changes = 0
    /// The read of the packages, and what it found.
    var packages: UInt64?
    var packagesFound: CapabilitiesConsole.Packages?
    var packagesTimer: Timer?
    var lockPreview: LockPreview?
    var packagesChanges = 0
    var packagesAsked = 0
    /// Why each way asked about is its capability, by
    /// `capability#way key`.
    var whys: [String: WhyFound] = [:]
    /// The capabilities open, by name, and whether the quiet ones show.
    var open: Set<String> = []
    var quietShown = false
    /// The packages waiting for a confirmation: the census's first page
    /// and those Show More had, and how many are left.
    var review: [CapabilitiesConsole.Unconfirmed] = []
    var reviewMore = 0
    /// What says how the census and the read are getting on, changed in
    /// place.
    weak var said: NSTextField?
    weak var packagesSaid: NSTextField?
}

extension FlowConsoleTab {
    // MARK: The census

    /// The section is shown: a census is taken the first time.
    func capabilitiesShown() {
        if caps.census == nil { takeCapabilities() }
    }

    /// Something the census counts was written elsewhere (Make This the
    /// Sanctioned Way...): it is taken again, if one was.
    func capabilitiesChanged() {
        if caps.census != nil { takeCapabilities() }
    }

    /// Takes a census over the folder's capabilities, in place of the
    /// one it had.
    func reviewStandard(_ preview: RulePreview) {
        takeCapabilities()
        if caps.census != nil { caps.pendingStandard = preview }
    }

    func takeCapabilities() {
        caps.pendingStandard = nil
        do {
            caps.census = try workspace.startCapabilities()
            caps.working = CapabilitiesConsole.Census(phase: "reading")
        } catch {
            caps.census = nil
            caps.working = nil
            say("The scan could not be run: \(error)")
            return
        }
        caps.changes += 1
        redrawCapabilities()
        if caps.timer == nil {
            caps.timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pollCapabilities() }
            }
        }
    }

    /// Draws the section again, if it is the one shown.
    private func redrawCapabilities() {
        if section == .capabilities { rebuild(keepScroll: true) }
    }

    /// Asks how the census is getting on, and says it in place; once
    /// done, draws it, and reads the packages.
    func pollCapabilities() {
        guard let id = caps.census else {
            stopCapabilitiesTimer()
            return
        }
        let polled: CapabilitiesConsole.Census
        do {
            polled = try workspace.pollCapabilities(CapabilitiesConsole.PollArguments(capabilities: id))
        } catch {
            stopCapabilitiesTimer()
            caps.working = nil
            caps.census = nil
            caps.changes += 1
            redrawCapabilities()
            return
        }
        if polled.working {
            if caps.working?.said != polled.said {
                caps.working = polled
                caps.said?.stringValue = polled.said
            }
            return
        }
        stopCapabilitiesTimer()
        for problem in polled.problems {
            DriftLog.problem("a scan over capabilities has a problem", detail: problem, category: "flow")
        }
        caps.working = nil
        if polled.done, !polled.cancelled {
            var found = polled
            found.firstPages()
            caps.found = found
            caps.done = id
            caps.whys = [:]
            caps.review = found.unconfirmed
            caps.reviewMore = found.unconfirmedMore
        }
        caps.changes += 1
        redrawCapabilities()
        if let pending = caps.pendingStandard {
            caps.pendingStandard = nil
            if pending.matches(polled) {
                chooseWay(pending.capability, place: pending.place, expected: pending)
            } else {
                say("The standard no longer matches this folder. Check the current scan.")
            }
        }
        readPackages()
    }

    private func stopCapabilitiesTimer() {
        caps.timer?.invalidate()
        caps.timer = nil
    }

    private func stopPackagesTimer() {
        caps.packagesTimer?.invalidate()
        caps.packagesTimer = nil
    }

    /// Lets go of the census and of the read of the packages: the tab
    /// is going.
    func stopCapabilities() {
        stopCapabilitiesTimer()
        stopPackagesTimer()
        if let census = caps.census { workspace.cancelCapabilities(census) }
        if let packages = caps.packages { workspace.cancelPackages(packages) }
        caps.census = nil
        caps.packages = nil
    }

    /// Show More: the next page of a capability's ways, from the engine.
    private func moreWays(_ name: String) {
        guard let id = caps.done, let capability = caps.found?.capability(name) else { return }
        do {
            let page = try workspace.pollCapabilities(capability.nextPage(census: id))
            caps.found?.mergePage(page)
        } catch {
            say("No more ways could be had: \(error)")
            return
        }
        caps.changes += 1
    }

    /// Why and Hide Why: the way's chains, asked for by the page it
    /// came in.
    private func toggleWhy(_ capability: String, _ way: CapabilitiesConsole.Way) {
        let key = "\(capability)#\(way.key)"
        if caps.whys.removeValue(forKey: key) == nil {
            caps.whys[key] = chains(of: capability, way)
        }
        caps.changes += 1
        rebuild(keepScroll: true)
    }

    private func chains(of capability: String, _ way: CapabilitiesConsole.Way) -> WhyFound {
        guard let id = caps.done else { return .failed("The scan is not done") }
        let asked = CapabilitiesConsole.PollArguments(
            capabilities: id, capability: capability, offset: way.page.offset, limit: max(way.page.limit, 1), chains: true
        )
        do {
            let page = try workspace.pollCapabilities(asked)
            guard let found = page.capability(capability)?.way(way.key) else {
                return .failed("The way is not in the scan now: scan again")
            }
            return .chains(found.chains)
        } catch {
            return .failed("\(error)")
        }
    }

    // MARK: The packages

    /// Reads the folder's packages, and once done, what Record in the
    /// Lock would change.
    private func readPackages() {
        do {
            caps.packages = try workspace.startPackages()
            caps.lockPreview = nil
        } catch {
            DriftLog.problem("the packages could not be read", detail: "\(error)", category: "flow")
            return
        }
        if caps.packagesTimer == nil {
            caps.packagesTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pollPackages() }
            }
        }
    }

    func pollPackages() {
        guard let id = caps.packages, let polled = try? workspace.pollPackages(id) else {
            caps.packages = nil
            stopPackagesTimer()
            return
        }
        if polled.working {
            let wasWorking = caps.packagesFound?.working ?? false
            caps.packagesFound = polled
            if wasWorking, let said = caps.packagesSaid {
                said.stringValue = polled.said
            } else {
                caps.packagesChanges += 1
                redrawCapabilities()
            }
            return
        }
        stopPackagesTimer()
        caps.packagesFound = polled
        if let answer = try? workspace.writeLock(packages: id, dryRun: true) {
            let said = CapabilitiesConsole.lockSaid(answer)
            caps.lockPreview = LockPreview(heading: said.heading, lines: said.lines, differs: answer["differs"]?.bool == true)
        }
        caps.packagesChanges += 1
        redrawCapabilities()
    }

    /// Record in the Lock: writes `.drift/effects.lock` from the read.
    private func recordLock() {
        guard let id = caps.packages else { return }
        let answer: JSONValue
        do {
            answer = try workspace.writeLock(packages: id, dryRun: false)
        } catch {
            tell("The lock was not written", "\(error)")
            return
        }
        var said = CapabilitiesConsole.lockSaid(answer)
        if !seal.seals {
            said.heading = said.heading.replacingOccurrences(of: ". It waits for sign-off, as any change to .drift does", with: "")
        }
        written(said.heading)
        if !said.lines.isEmpty { tell("What the lock records now", said.lines.joined(separator: "\n")) }
    }

    /// Record as None: a person's word in `.drift/effects.lock` that a
    /// dependency the manifests list, which drift cannot read, reaches
    /// nothing; says what came of it, and takes the census again.
    private func recordNone(_ one: CapabilitiesConsole.NotRecorded) {
        let answer: JSONValue
        do {
            answer = try workspace.recordNone(one)
        } catch {
            tell("It was not recorded", "\(error)")
            return
        }
        var said = CapabilitiesConsole.recordSaid(answer)
        if !seal.seals {
            said = said.replacingOccurrences(of: ". It waits for sign-off, as any change to .drift does", with: "")
        }
        written(said)
    }

    // MARK: Choosing, holding, letting go

    /// What is written was written: the folder's file is read again,
    /// the window checks again, and the census is taken again.
    private func written(_ said: String) {
        reload()
        onChanged()
        takeCapabilities()
        say(said)
    }

    /// Each helper is opt-in. Bound the list separately from the policy diff.
    static func legacyChoices(_ choices: [CapabilitiesConsole.Legacy], in alert: NSAlert) -> [NSButton] {
        guard !choices.isEmpty, let stack = alert.accessoryView as? NSStackView else { return [] }
        let rows = NSStackView()
        rows.orientation = .vertical
        rows.alignment = .leading
        rows.spacing = 4
        let buttons = choices.map { choice in
            let button = NSButton(checkboxWithTitle: choice.helper, target: nil, action: nil)
            button.state = .off
            button.toolTip = choice.helper
            let details = NSTextField(wrappingLabelWithString: choice.details)
            details.preferredMaxLayoutWidth = 564
            details.textColor = .secondaryLabelColor
            details.isSelectable = true
            button.widthAnchor.constraint(lessThanOrEqualToConstant: 575).isActive = true
            details.widthAnchor.constraint(equalToConstant: 564).isActive = true
            rows.addArrangedSubview(button)
            rows.addArrangedSubview(details)
            return button
        }
        rows.layoutSubtreeIfNeeded()
        rows.frame = NSRect(x: 0, y: 0, width: 578, height: rows.fittingSize.height)
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.documentView = rows
        scroll.widthAnchor.constraint(equalToConstant: 600).isActive = true
        scroll.heightAnchor.constraint(equalToConstant: min(140, rows.frame.height + 4)).isActive = true
        stack.addArrangedSubview(scroll)
        stack.layoutSubtreeIfNeeded()
        stack.setFrameSize(NSSize(width: 600, height: stack.fittingSize.height))
        return buttons
    }

    /// Make This the One Way, and Add a Sanctioned Place: shows what
    /// would be written and what it would break, and on the person's
    /// word writes it, accepting what breaks it today as debt.
    func chooseWay(_ capability: String, place: String, expected: RulePreview? = nil) {
        guard let id = caps.done else {
            say("The scan is not done yet")
            return
        }
        let proposal: CapabilitiesConsole.Proposal
        do {
            proposal = try workspace.proposeCapability(census: id, capability: capability, sanctioned: [place])
        } catch {
            tell("It cannot be made the standard way", "\(error)")
            return
        }
        if let expected, !expected.matches(proposal) {
            tell("The rule or findings changed", "Review the working folder and run the simulation again.")
            return
        }
        let preview = proposal.confirm().shown
        let freeze: [String]
        if let confirmProposal {
            guard confirmProposal(preview) else { return }
            freeze = []
        } else {
            let alert = Self.confirmAlert(preview)
            let buttons = Self.legacyChoices(proposal.legacy, in: alert)
            if expected != nil { alert.window.defaultButtonCell = alert.buttons.last?.cell as? NSButtonCell }
            guard alert.runModal() == .alertFirstButtonReturn else { return }
            freeze = buttons.filter { $0.state == .on }.map(\.title)
        }
        let answer: JSONValue
        do {
            answer = try workspace.promoteCapability(census: id, capability: capability, sanctioned: [place], by: who, freeze: freeze)
        } catch {
            tell("Not written", "\(error)")
            return
        }
        let said = CapabilitiesConsole.promotedSaid(answer)
        written(said)
        if CapabilitiesConsole.waitsForSeal(answer), askApprove(said) { sealNow(starting: false) }
    }

    /// Hold X to It... from Make This the Sanctioned Way...: chooses
    /// `place` the one way of `capability`, by `census` if this console
    /// has none done.
    func holdTo(census: UInt64, capability: String, place: String) {
        if caps.done == nil { caps.done = census }
        chooseWay(capability, place: place)
    }

    private func stopHolding(_ capability: CapabilitiesConsole.Capability) {
        guard confirmStopHolding(capability.called) else { return }
        do {
            let answer = try workspace.demoteCapability(capability.name)
            written(CapabilitiesConsole.demotedSaid(answer))
        } catch {
            tell("Not taken out", "\(error)")
        }
    }

    /// Confirm and Dismiss of a look-alike.
    private func decide(_ capability: CapabilitiesConsole.Capability, _ alike: CapabilitiesConsole.Lookalike, confirm: Bool) {
        let edit = confirm
            ? CapabilitiesConsole.confirmEdit(capability.name, place: alike.place)
            : CapabilitiesConsole.dismissEdit(capability.name, place: alike.place)
        do {
            try workspace.editFlowConfig([edit])
        } catch {
            tell("Not written", "\(error)")
            return
        }
        written(CapabilitiesConsole.decidedSaid(confirmed: confirm, lookalike: alike.name, capability: capability.called))
    }

    /// Claim of an unclaimed package for `capability`
    /// (`flow.capabilities_claim`), or with none, Dismiss it for each
    /// capability it was suggested for; then the census is taken again.
    private func decidePackage(_ one: CapabilitiesConsole.Unclaimed, capability: String?) {
        do {
            if let capability {
                guard let id = caps.done else {
                    say("The scan is not done yet")
                    return
                }
                _ = try workspace.claimPackage(census: id, package: one.package, capability: capability)
            } else {
                try workspace.editFlowConfig(CapabilitiesConsole.dismissPackageEdits(one))
            }
        } catch {
            tell("Not written", "\(error)")
            return
        }
        written(CapabilitiesConsole.packageDecidedSaid(claimed: capability, package: one.package))
    }

    /// Confirm and Unconfirm of what drift read of a package: every
    /// effect, or those named; says what came of it, and takes the
    /// census again.
    private func confirmPackage(_ package: String, language: String, effects: [String]? = nil, confirm: Bool) {
        let answer: JSONValue
        do {
            answer = try workspace.confirmPackage(package, language: language, effects: effects, confirm: confirm)
        } catch {
            tell(confirm ? "It was not confirmed" : "It was not taken back", "\(error)")
            return
        }
        var said = CapabilitiesConsole.confirmationSaid(answer, confirm: confirm)
        if !seal.seals {
            said = said.replacingOccurrences(of: ". It waits for sign-off, as any change to .drift does", with: "")
        }
        written(said)
    }

    /// Show More of the packages waiting for a confirmation.
    private func moreReview() {
        guard let id = caps.done else { return }
        do {
            let page = try workspace.reviewPackages(census: id, offset: caps.review.count)
            caps.review += page.unconfirmed
            caps.reviewMore = page.more
        } catch {
            say("No more could be had: \(error)")
            return
        }
        caps.changes += 1
        rebuild(keepScroll: true)
    }

    /// Show in Capabilities, from a requirement over one: the section,
    /// with the capability open.
    func showCapability(_ name: String) {
        caps.open.insert(name)
        caps.changes += 1
        show(.capabilities)
    }

    // MARK: Drawing

    func capabilities(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = []
        views += part("caps.head", key: caps.changes) { capabilitiesHead() }
        if let found = caps.found, !found.capabilities.isEmpty {
            let checked = checked()
            for capability in found.loud {
                views += capabilityPart(capability, config: config, checked: checked)
            }
            if !found.unclaimed.isEmpty {
                views += part("caps.unclaimed", key: caps.changes) { [card { unclaimedViews(found) }] }
            }
            if !caps.review.isEmpty {
                views += part("caps.review", key: caps.changes) { [card { reviewViews() }] }
            }
            if let quiet = found.quietSaid {
                let key: [AnyHashable] = [caps.changes, caps.quietShown]
                views += part("caps.quiet", key: key) { quietViews(quiet) }
                if caps.quietShown {
                    for capability in found.quiet {
                        views += capabilityPart(capability, config: config, checked: checked)
                    }
                }
            }
        } else if let found = caps.found {
            if !found.unclaimed.isEmpty {
                views += part("caps.unclaimed", key: caps.changes) { [card { unclaimedViews(found) }] }
            }
            if !caps.review.isEmpty {
                views += part("caps.review", key: caps.changes) { [card { reviewViews() }] }
            }
        }
        let packagesKey: [AnyHashable] = [caps.packagesChanges, caps.packagesAsked]
        views += part("caps.packages", key: packagesKey) {
            let views = card { packagesViews() }
            return caps.packagesFound == nil ? [] : [views]
        }
        return views
    }

    private func capabilitiesHead() -> [NSView] {
        var views: [NSView] = []
        let found = caps.found
        let intro = note(found.map {
            "\($0.said) Choose the standard way of a capability, and what is there already is allowed as an exception: the commit check then refuses only a new way."
        } ?? "How does this folder do each common thing today: call out over HTTP, read its configuration, run another program? Told by what the code does at the edge of the runtime, not by lists of libraries.")
        register(intro, "caps.said")
        views.append(intro)
        for (index, problem) in (found?.problems ?? []).enumerated() {
            let line = smallWrapping(problem)
            line.textColor = .systemOrange
            register(line, "caps.problem.\(index)")
            views.append(line)
        }
        let working = caps.working
        let take = button(found == nil ? "Scan" : "Scan Again", "caps.take") { [weak self] in self?.takeCapabilities() }
        take.isEnabled = working == nil
        var parts: [NSView] = [take]
        if let working {
            let spinner = NSProgressIndicator()
            spinner.style = .spinning
            spinner.controlSize = .small
            spinner.startAnimation(nil)
            let progress = small(working.said)
            register(progress, "caps.progress")
            caps.said = progress
            parts += [spinner, progress]
        }
        views.append(row(parts))
        return views
    }

    private func capabilityPart(_ capability: CapabilitiesConsole.Capability, config: FlowConfig, checked: ArchRules.Progress?) -> [NSView] {
        let held = CapabilitiesConsole.held(capability.name, config: config, checked: checked)
        let open = caps.open.contains(capability.name)
        let key: [AnyHashable] = [caps.changes, open, held]
        return part("caps.\(capability.name)", key: key) { [card { capabilityViews(capability, held: held, open: open) }] }
    }

    /// A capability: its heading, how sure, and whether it is held; and
    /// once open, its ways a page at a time and what looks like its
    /// sanctioned way.
    private func capabilityViews(_ capability: CapabilitiesConsole.Capability, held: CapabilitiesConsole.Held?, open: Bool) -> [NSView] {
        let key = "caps.\(capability.name)"
        let width = contentWidth - 200
        var views: [NSView] = []
        let title = button("\(open ? "\u{25BE}" : "\u{25B8}") \(capability.heading)", key) { [weak self] in
            guard let self else { return }
            if open { caps.open.remove(capability.name) } else { caps.open.insert(capability.name) }
            rebuild(keepScroll: true)
        }
        title.isBordered = false
        title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        if held != nil { title.toolTip = "Enforced as the standard by a rule" }
        title.setContentCompressionResistancePriority(.required, for: .horizontal)
        // One line: how sure and through what beside the heading, and at
        // its end whether it is enforced; each in full on hover.
        let counts = small(capability.summary)
        counts.toolTip = capability.counts
        shrinks(counts)
        register(counts, "\(key).counts")
        let enforced = small(CapabilitiesConsole.enforcedSaid(held))
        enforced.toolTip = held?.said ?? CapabilitiesConsole.notHeld
        if let held, held.checked, held.broken > 0 { enforced.textColor = .systemOrange }
        enforced.setContentCompressionResistancePriority(.required, for: .horizontal)
        register(enforced, "\(key).enforced")
        let marked = held.map { [icon($0.broken == 0 ? .good : .attention)] } ?? []
        views.append(spread(marked + [title, counts], [enforced], alignment: .firstBaseline))
        guard open else { return views }
        views.append(separator())
        if let held {
            let by = label("Enforced by \(held.requirement)")
            let said = smallWrapping("\(held.said)\nAlso Allow Here on a way below makes it one of the places too.", width: width)
            register(said, "\(key).held")
            views.append(row2(by, said, button("Stop Enforcing", "\(key).stop") { [weak self] in self?.stopHolding(capability) }))
        }
        if !capability.sanctionedMissing.isEmpty {
            views.append(smallWrapping("Standard, and no way today: \(capability.sanctionedMissing.joined(separator: ", "))", width: width))
        }
        if let shape = CapabilitiesConsole.shapeSaid(capability) {
            views.append(smallWrapping(shape, width: width))
        }
        var index = 0
        for group in capability.groups {
            let through = small(group.heading)
            through.font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
            // A little room above each group, more than between its ways.
            let spaced = NSStackView(views: [through])
            spaced.edgeInsets = NSEdgeInsets(top: 6, left: 0, bottom: 0, right: 0)
            views.append(spaced)
            for way in group.ways {
                views += wayViews(capability, way, held: held != nil, key: "\(key).way.\(index)")
                index += 1
            }
        }
        if let shownMore = capability.moreSaid {
            views.append(more(shownMore, "\(key).more") { [weak self] in self?.moreWays(capability.name) })
        }
        if let looks = CapabilitiesConsole.looksLike(capability) {
            let heading = small(looks.heading)
            heading.font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
            views.append(heading)
            views.append(smallWrapping(looks.note, width: width))
            for (number, alike) in looks.lookalikes.enumerated() {
                let alikeKey = "\(key).alike.\(number)"
                let go = ClickLabel(Assertions.soft("\(alike.name)  (looks like)"), wraps: true, width: width) { [weak self] in
                    self?.onGo(alike.file, Int(alike.at.line))
                }
                go.toolTip = "A suggestion: not a way, never counted"
                register(go, alikeKey)
                let detail = smallWrapping(Assertions.soft(alike.detail), width: width)
                let evidence = smallWrapping(alike.evidenceSaid, width: width)
                let confirm = button("Confirm", "\(alikeKey).confirm") { [weak self] in self?.decide(capability, alike, confirm: true) }
                confirm.toolTip = "Make it a way of this capability, pointed at"
                let dismiss = button("Dismiss", "\(alikeKey).dismiss") { [weak self] in self?.decide(capability, alike, confirm: false) }
                dismiss.toolTip = "Not a way of this capability: never suggested again"
                views.append(row([column([go, detail, evidence]), confirm, dismiss]))
            }
        }
        return views
    }

    /// Unclaimed Packages: after the capabilities and apart from them,
    /// the packages the census suggests claiming, each with what drift
    /// knows of it, a capability to pick, Claim and Dismiss. Choosing
    /// one goes to where it is first called.
    private func unclaimedViews(_ found: CapabilitiesConsole.Census) -> [NSView] {
        let width = contentWidth - 320
        var views: [NSView] = []
        let heading = small(CapabilitiesConsole.unclaimedHeading(found.unclaimed.count, more: found.unclaimedMore))
        heading.font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
        register(heading, "caps.unclaimed")
        views.append(heading)
        views.append(smallWrapping(CapabilitiesConsole.unclaimedSuggestionsOnly, width: contentWidth - 200))
        for (number, one) in found.unclaimed.enumerated() {
            let key = "caps.unclaimed.\(number)"
            let go = ClickLabel(Assertions.soft("\(one.title)  (unclaimed)"), wraps: true, width: width) { [weak self] in
                if let first = one.first { self?.onGo(first.file, Int(first.at.line)) }
            }
            go.toolTip = "A suggestion: not a way, never counted"
            register(go, key)
            let detail = smallWrapping(Assertions.soft(one.detail), width: width)
            register(detail, "\(key).detail")
            let could = smallWrapping(one.couldSaid, width: width)
            // The constants its files carry: evidence, never a block.
            let evidence = one.evidence.map { smallWrapping($0, width: width) }
            let pick = NSPopUpButton(frame: .zero, pullsDown: false)
            pick.addItems(withTitles: one.could.map(\.said))
            pick.controlSize = .small
            pick.toolTip = "The capability to claim it for"
            register(pick, "\(key).pick")
            let claim = button("Claim", "\(key).claim") { [weak self, weak pick] in
                guard let at = pick?.indexOfSelectedItem, one.could.indices.contains(at) else { return }
                self?.decidePackage(one, capability: one.could[at].capability)
            }
            claim.toolTip = "Write it among the capability's packages in .drift/flow.toml: its calls carry the capability, and a rule holds them"
            claim.isEnabled = !one.could.isEmpty
            let dismiss = button("Dismiss", "\(key).dismiss") { [weak self] in self?.decidePackage(one, capability: nil) }
            dismiss.toolTip = "Not any of these capabilities': never suggested for them again"
            views.append(row([column([go, detail, could] + evidence), pick, claim, dismiss]))
        }
        return views
    }

    /// Review: the packages drift read to reach what a requirement
    /// holds that no person confirmed, each with what it reaches, Confirm
    /// for each effect and Confirm All. Choosing one goes to where it is
    /// first called.
    private func reviewViews() -> [NSView] {
        let width = contentWidth - 320
        var views: [NSView] = []
        let heading = small(CapabilitiesConsole.reviewHeading(caps.review.count, more: caps.reviewMore))
        heading.font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
        register(heading, "caps.review")
        views.append(heading)
        views.append(smallWrapping(CapabilitiesConsole.reviewNote, width: contentWidth - 200))
        for (number, one) in caps.review.enumerated() {
            let key = "caps.review.\(number)"
            let go = ClickLabel(Assertions.soft("\(one.title)  (not confirmed)"), wraps: true, width: width) { [weak self] in
                if let first = one.first { self?.onGo(first.file, Int(first.at.line)) }
            }
            go.toolTip = "Its calls are said, and do not block, until a person confirms it"
            register(go, key)
            let detail = smallWrapping(Assertions.soft(one.detail), width: width)
            register(detail, "\(key).detail")
            var lines: [NSView] = [go, detail] + one.evidence.map { smallWrapping($0, width: width) }
            if !one.canConfirm {
                lines.append(smallWrapping("Not in the lock as it is yet: run \(one.command)", width: width))
            }
            let all = button("Confirm All", "\(key).confirm") { [weak self] in
                self?.confirmPackage(one.package, language: one.language, effects: one.effects.map(\.effect), confirm: true)
            }
            all.toolTip = "Vouch in .drift/effects.lock that \(one.package) reaches \(one.effects.map(\.effect).joined(separator: ", ")): calls of it that do block from then on where they violate a rule. It waits for sign-off like any change to .drift."
            all.isEnabled = one.canConfirm
            views.append(row([column(lines), all]))
            for (index, effect) in one.effects.enumerated() {
                let said = smallWrapping(effect.said, width: width)
                register(said, "\(key).effect.\(index)")
                let confirm = button("Confirm \(effect.effect)", "\(key).effect.\(index).confirm") { [weak self] in
                    self?.confirmPackage(one.package, language: one.language, effects: [effect.effect], confirm: true)
                }
                confirm.toolTip = "Vouch that \(one.package) reaches \(effect.effect), and only that"
                confirm.isEnabled = one.canConfirm
                views.append(row([said, confirm]))
            }
        }
        if caps.reviewMore > 0 {
            let left = small("\(caps.reviewMore) more")
            register(left, "caps.review.more.said")
            views.append(row([left, button("Show More", "caps.review.more") { [weak self] in self?.moreReview() }]))
        }
        return views
    }

    /// How wide the column of a way's buttons is: the same on every row,
    /// so that they line up.
    static let wayActionsWidth: CGFloat = 200

    /// A way: its name, a line of where it is and who calls it, its first
    /// sites, each one line cut short with the whole of it on hover; and
    /// at the end of the row, in a column as wide on every row, Why and
    /// Make Standard.
    private func wayViews(
        _ capability: CapabilitiesConsole.Capability, _ way: CapabilitiesConsole.Way, held: Bool, key: String
    ) -> [NSView] {
        // The card's whole width: the text, then the buttons at its end.
        let textWidth = contentWidth - Self.wayActionsWidth - 12
        let name = way.sanctioned ? "\(way.name)  (standard)" : way.name
        let go = ClickLabel(Assertions.soft(name)) { [weak self] in
            if let at = way.jump { self?.onGo(way.file, Int(at.line)) }
        }
        go.toolTip = "Go to \(way.name)"
        shrinks(go)
        // A long name keeps its start and its function's own name.
        go.cell?.lineBreakMode = .byTruncatingMiddle
        register(go, key)
        var lines: [NSView] = [go]
        let detail = small(Assertions.soft(way.summary))
        detail.toolTip = [way.detail, way.notSureSaid].compactMap(\.self).joined(separator: "\n")
        shrinks(detail)
        register(detail, "\(key).detail")
        lines.append(detail)
        let sites = way.siteLines
        for (number, site) in sites.sites.enumerated() {
            let line = ClickLabel(site.line) { [weak self] in self?.onGo(way.file, Int(site.at.line)) }
            line.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            line.toolTip = site.line
            shrinks(line)
            register(line, "\(key).site.\(number)")
            lines.append(line)
        }
        if let left = sites.more { lines.append(small(left)) }
        let text = column(lines)
        text.spacing = 3
        for line in lines { line.widthAnchor.constraint(lessThanOrEqualToConstant: textWidth).isActive = true }
        text.widthAnchor.constraint(equalToConstant: textWidth).isActive = true

        let found = caps.whys["\(capability.name)#\(way.key)"]
        let why = button(found == nil ? "Why" : "Hide Why", "\(key).why") { [weak self] in self?.toggleWhy(capability.name, way) }
        why.toolTip = "Why this is a way to \(capability.does): the calls from it to the edge of the runtime"
        // Why last, at the end of the card, where it is on every row.
        var actions: [NSView] = [why]
        if !way.sanctioned, !way.pointed {
            let choose = button(CapabilitiesConsole.chooseLabel(held: held), "\(key).choose") { [weak self] in
                self?.chooseWay(capability.name, place: way.place)
            }
            choose.toolTip = CapabilitiesConsole.chooseTip(does: capability.does, held: held)
            actions.insert(choose, at: 0)
        }
        for case let action as NSButton in actions { action.controlSize = .small }
        let buttons = row(actions)
        buttons.alignment = .centerY
        buttons.spacing = 6
        let side = NSStackView(views: [buttons])
        side.orientation = .vertical
        side.alignment = .trailing
        side.widthAnchor.constraint(equalToConstant: Self.wayActionsWidth).isActive = true

        let across = NSStackView(views: [text, side])
        across.orientation = .horizontal
        across.alignment = .top
        across.spacing = 12
        var views: [NSView] = [across]
        if let found { views += whyViews(found, key: "\(key).chain", width: textWidth) }
        return views
    }

    /// Why a way is its capability: each chain, its lines going where
    /// they are.
    private func whyViews(_ found: WhyFound, key: String, width: CGFloat) -> [NSView] {
        switch found {
        case let .failed(why):
            return [smallWrapping("Why cannot be said: \(why)", width: width)]
        case let .chains(chains) where chains.isEmpty:
            return [smallWrapping("Its sites are its own calls of the doors: there is no chain to follow", width: width)]
        case let .chains(chains):
            var views: [NSView] = []
            let font = NSFont.monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            for (number, reached) in chains.enumerated() {
                let heading = small("Why: \(reached.heading)")
                register(heading, "\(key).\(number)")
                views.append(heading)
                for (index, step) in reached.steps.enumerated() {
                    if let file = step.file, let line = step.line, FileManager.default.fileExists(atPath: workspace.path(of: file)) {
                        let go = ClickLabel(step.text, wraps: true, width: width) { [weak self] in self?.onGo(file, Int(line)) }
                        go.font = font
                        go.toolTip = "Go to this line"
                        register(go, "\(key).\(number).\(index)")
                        views.append(go)
                    } else {
                        let text = smallWrapping(step.text, width: width)
                        text.font = font
                        views.append(text)
                    }
                }
            }
            return views
        }
    }

    /// The fold of what a program does everywhere by its nature.
    private func quietViews(_ said: String) -> [NSView] {
        let prefix = "Everywhere by nature: "
        let names = said.hasPrefix(prefix) ? String(said.dropFirst(prefix.count)) : said
        let toggle = button(caps.quietShown ? "Hide" : "Show", "caps.quiet") { [weak self] in
            guard let self else { return }
            caps.quietShown.toggle()
            rebuild(keepScroll: true)
        }
        let text = note("\(names). What a program does everywhere by its nature: counted like the rest, and seldom what to standardize.")
        register(text, "caps.quiet.said")
        return [row([heading("Everywhere by Nature", size: 14), toggle]), text]
    }

    /// The packages the folder uses, what the lock would change, and
    /// what wants doing.
    private func packagesViews() -> [NSView] {
        guard let packages = caps.packagesFound else { return [] }
        let preview = caps.lockPreview
        var views: [NSView] = []
        let record = button("Record in the Lock", "caps.packages.record") { [weak self] in self?.recordLock() }
        record.isEnabled = !packages.working && preview?.differs == true
        record.toolTip = "Write .drift/effects.lock: what each package the folder calls does, the same on every machine. It waits for sign-off like any change to .drift."
        views.append(row([heading("Packages", size: 14), record]))
        let said = note(packages.said)
        register(said, "caps.packages.said")
        views.append(said)
        if packages.working {
            caps.packagesSaid = said
            return views
        }
        if let preview, preview.differs {
            let heading = small(preview.heading)
            heading.font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
            register(heading, "caps.packages.preview")
            views.append(heading)
            for line in preview.lines.prefix(12) { views.append(smallWrapping(line)) }
        }
        let used = packages.used
        let paged = Assertions.paged(used.count, asked: caps.packagesAsked, less: nil)
        for (index, one) in used.prefix(paged.shown).enumerated() {
            let title = label(one.title)
            register(title, "caps.package.\(index)")
            let detail = smallWrapping(one.detail)
            register(detail, "caps.package.\(index).detail")
            // Next to what drift read: the constants its files carry, for
            // the person who confirms it. Evidence never blocks.
            var parts: [NSView] = [column([title, detail] + one.evidence.map { smallWrapping($0) })]
            if one.canConfirm {
                let confirm = button("Confirm", "caps.package.\(index).confirm") { [weak self] in
                    self?.confirmPackage(one.name, language: one.language, confirm: true)
                }
                confirm.toolTip = "Vouch in .drift/effects.lock that \(one.name) reaches \(one.unconfirmed.joined(separator: ", ")): calls of it that do block from then on where they violate a rule. It waits for sign-off like any change to .drift."
                parts.append(confirm)
            }
            if one.canUnconfirm {
                let unconfirm = button("Unconfirm", "caps.package.\(index).unconfirm") { [weak self] in
                    self?.confirmPackage(one.name, language: one.language, confirm: false)
                }
                unconfirm.toolTip = "Take back what was confirmed of \(one.name) (\(one.confirmed.joined(separator: ", "))): calls of it are said, and do not block."
                parts.append(unconfirm)
            }
            views.append(parts.count == 1 ? parts[0] : row(parts))
        }
        if let shownMore = paged.more {
            views.append(more(shownMore, "caps.packages.more") { [weak self] in
                guard let self else { return }
                caps.packagesAsked += 1
            })
        }
        if !packages.notRecorded.isEmpty {
            let title = label("Not Recorded (\(packages.notRecorded.count))")
            title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            register(title, "caps.packages.unrecorded")
            views.append(column([title, smallWrapping(CapabilitiesConsole.notRecordedNote)]))
            for (index, one) in packages.notRecorded.prefix(50).enumerated() {
                let key = "caps.packages.unrecorded.\(index)"
                let go = ClickLabel(one.title) { [weak self] in self?.onGo(one.file, Int(one.at.line)) }
                go.toolTip = "Go to where the manifest lists it"
                register(go, key)
                let record = button("Record as None", "\(key).none") { [weak self] in self?.recordNone(one) }
                record.toolTip = "Record in .drift/effects.lock that \(one.name) reaches nothing: a person's word, for a package drift cannot read. It waits for sign-off like any change to .drift."
                views.append(row([column([go, smallWrapping(one.detail)]), record]))
            }
            if packages.notRecorded.count > 50 {
                views.append(small("and \(packages.notRecorded.count - 50) more: drift capabilities sync lists them all"))
            }
        }
        for (index, list) in packages.lists.enumerated() {
            let shown = list.items.prefix(20)
            var items = shown.joined(separator: ", ")
            if list.items.count > shown.count { items += ", and \(list.items.count - shown.count) more" }
            let title = label("\(list.title) (\(list.items.count))")
            title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            register(title, "caps.packages.list.\(index)")
            views.append(column([title, smallWrapping(list.meaning), smallWrapping(items)]))
        }
        return views
    }

    // MARK: Asking, in the app

    static func approveAlert(_ said: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = "Written: It Waits for Sign-Off"
        let before = said.components(separatedBy: ". It waits for sign-off").first ?? said
        alert.informativeText = "\(before).\n\nThe folder's rules are signed off, so the change counts at a commit only once an owner signs it off. Sign Off signs it now with your key."
        alert.addButton(withTitle: "Sign Off")
        alert.addButton(withTitle: "Later")
        return alert.runModal() == .alertFirstButtonReturn
    }

    static func stopHoldingAlert(_ called: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = "Stop Enforcing \(called)?"
        alert.informativeText = "The rule over it is taken out of .drift/flow.toml: another way is no longer refused. The capability and its standard ways stay. What was allowed as its exceptions stays in .drift/accepted.toml, orphaned, to take out."
        alert.addButton(withTitle: "Stop Enforcing").hasDestructiveAction = true
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }
}
