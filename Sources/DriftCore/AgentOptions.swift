/// Choices for one workspace chat. A read-only task has no checks, but
/// changing back to editing restores the user's selections.
public struct AgentOptions: Equatable {
    public enum Access: String, CaseIterable {
        case read, edit, manage

        public var title: String {
            switch self {
            case .read: "Read only"
            case .edit: "Create & edit"
            case .manage: "Create, edit, move & delete"
            }
        }

        public var explanation: String {
            switch self {
            case .read: "Request committed files and explain a plan. No file changes."
            case .edit: "Also propose new files, their folders and exact text replacements."
            case .manage: "Also propose moving, renaming or deleting files within scope."
            }
        }
    }

    public enum Target: String, CaseIterable {
        case none = ""
        case build, test, lint

        public var title: String { self == .none ? "No command" : "make \(rawValue)" }

        public var explanation: String {
            let purpose: String
            switch self {
            case .none: return "Only Drift checks the proposal. No project command runs."
            case .build: purpose = "build the project"
            case .test: purpose = "run tests"
            case .lint: purpose = "check code style and quality"
            }
            return "Ask to \(purpose). The root Makefile defines what runs. Run executes project code with your permissions in a temporary copy."
        }
    }

    public var access = Access.edit
    public var target = Target.none
    public var repair = true
    public init() {}

    public var checks: String {
        guard access != .read else { return "No changes to check" }
        let validation = target == .none ? "Drift rules" : "Drift + \(target.title)"
        return validation + (repair ? " · Offer revisions" : " · Stop on failure")
    }

    public var approval: String {
        if access == .read { return "You review each request before sharing." }
        return target == .none ? "You approve each send and disk write." :
            "You approve each send, command and disk write."
    }

    public var fields: [String: Any] {
        ["access": access.rawValue, "task": access == .read ? "" : target.rawValue,
         "repair": access != .read && repair]
    }

    /// The accepted paths and hunks stay visible in the locked review.
    public static func approvalNotice(_ action: String) -> String? {
        switch action {
        case "check": "Check the accepted changes against Drift rules?"
        case "run": "Runs project code in a temporary copy with your file and network access. Only run trusted code. Undo cannot reverse side effects."
        case "apply": "Write the accepted changes to disk? They stay unstaged and replace the previous Undo Task checkpoint."
        default: nil
        }
    }

    /// Display names never double as the helper's decision tokens.
    public static func decisionTitle(_ action: String, message: [String: Any]) -> String {
        switch action {
        case "send": return (message["repair_attempt"] as? Int ?? 0) > 0 ? "Send for revision" : "Send"
        case "check": return "Check"
        case "rerun": return "Rerun"
        case "run":
            guard let name = message["target"] as? String, let target = Target(rawValue: name),
                  target != .none else { return "Run" }
            return "Run \(target.title)"
        case "apply": return "Apply to Disk"
        case "restore": return "Restore"
        case "retire": return "Keep Recovery Copy"
        default: return "Stop"
        }
    }
}
