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
    /// Nil when there is nothing to do but read.
    public var action: Action?

    public init(label: String, title: String, detail: String, action: Action?) {
        self.label = label
        self.title = title
        self.detail = detail
        self.action = action
    }

    /// Nil while there is nothing to say: no check made, one under way,
    /// or nothing newer.
    public init?(_ state: UpdateModel.State, installed: SemanticVersion) {
        switch state {
        case .idle, .checking, .upToDate:
            return nil
        case .available(let offer):
            let version = offer.manifest.version
            let notes = offer.manifest.notes.trimmingCharacters(in: .whitespacesAndNewlines)
            self.init(
                label: "Update to \(version)", title: "drift \(version) is available",
                detail: notes.isEmpty ? "You have \(installed)." : "You have \(installed).\n\n\(notes)", action: .install
            )
        case .installing(let version):
            self.init(
                label: "Installing \(version)...", title: "Installing drift \(version)",
                detail: "drift will quit and start again when the update is ready.", action: nil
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
