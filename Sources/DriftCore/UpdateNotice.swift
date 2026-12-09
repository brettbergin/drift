import Foundation

/// What a window says about an update: the words on its button, and
/// the title, text, and one action of the sheet the button opens.
public struct UpdateNotice: Equatable, Sendable {
    public enum Action: Equatable, Sendable {
        case install
        case checkAgain

        public var title: String {
            switch self {
            case .install: "Install and Relaunch"
            case .checkAgain: "Check Again"
            }
        }
    }

    /// On the button in the status line.
    public var label: String
    public var title: String
    public var detail: String
    /// The release's notes, shown apart from `detail` in a box of their
    /// own that scrolls, so that long notes never push the buttons off
    /// the screen. Empty when there are none.
    public var notes: String
    /// Nil when there is nothing to do but read.
    public var action: Action?
    /// The bar under the button, while an update comes down. Nil when
    /// nothing is.
    public var progress: Progress?

    /// What pressing the button in the status line does.
    public enum Press: Equatable, Sendable {
        /// Starts the install at once: the button said a newer release
        /// is there, and pressing it is the answer.
        case install
        /// Puts the sheet up, to be read first.
        case show
    }

    public var press: Press {
        action == .install ? .install : .show
    }

    /// What the button says when the pointer rests on it. Nil when
    /// pressing it only shows the sheet.
    public var help: String? {
        press == .install ? "\(title). Click to install it and relaunch." : nil
    }

    /// What a progress bar shows.
    public enum Progress: Equatable, Sendable {
        /// This much of it has come, from 0 to 1.
        case fraction(Double)
        /// It is coming, and how much there is of it is not known.
        case indeterminate
    }

    public init(label: String, title: String, detail: String, notes: String = "", action: Action?, progress: Progress? = nil) {
        self.label = label
        self.title = title
        self.detail = detail
        self.notes = notes
        self.action = action
        self.progress = progress
    }

    /// Nil while there is nothing to say: no check made, one under way,
    /// or nothing newer.
    ///
    /// `download` is how much of the release being installed has come:
    /// the button counts it in percent, and the bar is that full.
    public init?(_ state: UpdateModel.State, installed: SemanticVersion, download: UpdateProgress? = nil) {
        switch state {
        case .idle, .checking, .upToDate:
            return nil
        case .available(let offer):
            let version = offer.manifest.version
            let notes = offer.manifest.notes.trimmingCharacters(in: .whitespacesAndNewlines)
            self.init(
                label: "New version \(version) available", title: "drift \(version) is available",
                detail: "You have \(installed).", notes: notes, action: .install
            )
        case .installing(let version):
            let percent = download?.percent.map { " \($0)%" } ?? ""
            self.init(
                label: "Installing \(version)...\(percent)", title: "Installing drift \(version)",
                detail: "drift will quit and start again when the update is ready.", action: nil,
                progress: download.map { $0.fraction.map(Progress.fraction) ?? .indeterminate }
            )
        case .failed(let why):
            self.init(label: "Update failed", title: "The update did not happen", detail: why, action: .checkAgain)
        }
    }

    /// The answer to Check for Updates when there is nothing newer.
    public static func upToDate(installed: SemanticVersion) -> UpdateNotice {
        UpdateNotice(label: "", title: "drift \(installed) is up to date", detail: "There is no newer release.", action: nil)
    }

    /// The answer to Check for Updates in a build with no feed or key.
    public static let notSetUp = UpdateNotice(
        label: "", title: "This build does not update itself",
        detail: "Only a release build carries the address and the key it needs. Build one with make release.", action: nil
    )
}
