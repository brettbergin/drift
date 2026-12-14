import Foundation

/// What the Settings window shows: its categories down the side, and in
/// each the settings of `Settings.all` that belong to it, each with the
/// kind of control that changes it. A test holds this to `Settings.all`:
/// every setting is in one category, once.
///
/// A category may show more than its fields (the keys, the colors of
/// syntax roles, a folder's own files): that is the window's to draw
/// (`SettingsWindowController`), from the same files.
public struct SettingsCategory: Equatable, Sendable {
    public enum ID: String, CaseIterable, Sendable {
        case general, editor, appearance, syntax, keys, git, ai, languages, extensions, updates, project, flow
    }

    public let id: ID
    public let title: String
    /// The name of the system symbol beside the title.
    public let symbol: String
    /// What it is for, in a line under its title.
    public let summary: String
    public let fields: [SettingsField]
}

/// One setting as the window shows it.
public struct SettingsField: Equatable, Sendable {
    public struct Choice: Equatable, Sendable {
        /// What the file says.
        public let value: String
        /// What the window says.
        public let title: String
    }

    public enum Kind: Equatable, Sendable {
        /// On or off: a checkbox.
        case toggle
        /// A number between two bounds, a step apart; `whole` is one
        /// the file writes without a point.
        case number(min: Double, max: Double, step: Double, whole: Bool)
        /// One of a few, by name.
        case choice([Choice])
        /// A font's family, from the ones installed.
        case font
        /// A theme, from `Themes.all`.
        case theme
        /// A color, or none (`""`), which leaves it to drift.
        case color
    }

    /// The setting's name in `Settings.all`: `editor.soft_wrap`.
    public let setting: String
    public let title: String
    /// A line under the control saying what it does.
    public let help: String
    public let kind: Kind
}

public enum SettingsCatalog {
    private static func field(_ setting: String, _ title: String, _ kind: SettingsField.Kind, _ help: String) -> SettingsField {
        SettingsField(setting: setting, title: title, help: help, kind: kind)
    }

    public static let categories: [SettingsCategory] = [
        SettingsCategory(
            id: .general, title: "General", symbol: "gearshape",
            summary: "Where drift keeps its settings.", fields: []
        ),
        SettingsCategory(id: .editor, title: "Editor", symbol: "text.alignleft", summary: "How a window shows text.", fields: [
            field(
                "editor.soft_wrap", "Wrap long lines", .toggle,
                "A window you open starts this way. View > Soft Wrap still switches one window alone."
            ),
        ]),
        SettingsCategory(id: .appearance, title: "Appearance", symbol: "paintbrush", summary: "Theme, font, spacing, and the cursor.", fields: [
            field("appearance.theme_dark", "Theme in dark mode", .theme, "The colors drift has while the Mac is in dark mode."),
            field("appearance.theme_light", "Theme in light mode", .theme, "The colors drift has while the Mac is in light mode."),
            field("appearance.font_family", "Font", .font, "For the text, the side, the tabs and the status line. If it is not installed, the system's monospaced font is used."),
            field(
                "appearance.font_size", "Font size", .number(min: FontSize.smallest, max: FontSize.largest, step: 1, whole: false),
                "In points. View > Increase and Decrease Font Size change it until drift quits."
            ),
            field(
                "appearance.line_height", "Line height", .number(min: -50, max: 300, step: 5, whole: false),
                "Percent added to the font's own line height."
            ),
            field("appearance.padding_x", "Padding, left and right", .number(min: 0, max: 200, step: 1, whole: true), "Points between a pane's edge and its text."),
            field("appearance.padding_y", "Padding, top and bottom", .number(min: 0, max: 200, step: 1, whole: true), "Points above and below a pane's text."),
            field(
                "appearance.background_opacity", "Background opacity", .number(min: 0, max: 1, step: 0.01, whole: false),
                "From 0, clear, to 1, opaque."
            ),
            field("appearance.cursor", "Cursor", .choice([
                .init(value: "bar", title: "Bar"),
                .init(value: "block", title: "Block"),
                .init(value: "underline", title: "Underline"),
                .init(value: "block_hollow", title: "Hollow block"),
            ]), "The cursor's shape."),
            field(
                "appearance.unfocused_pane_opacity", "Unfocused pane opacity", .number(min: 0.15, max: 1, step: 0.05, whole: false),
                "How opaque a pane without the keyboard is in a split window; 1 does not fade it."
            ),
            field("appearance.divider_color", "Pane divider", .color, "The line between panes. With none, one that suits the theme."),
        ]),
        SettingsCategory(
            id: .syntax, title: "Syntax Colors", symbol: "paintpalette",
            summary: "The color of each kind of source text, over the theme's.", fields: []
        ),
        SettingsCategory(id: .keys, title: "Keys", symbol: "keyboard", summary: "Which key each command has.", fields: []),
        SettingsCategory(id: .git, title: "Git", symbol: "arrow.triangle.branch", summary: "Whether drift uses git.", fields: [
            field(
                "git.enabled", "Use git", .toggle,
                "Shows where the checkout is, marks what has changed, and offers the Git menu. Off, drift asks git nothing."
            ),
        ]),
        SettingsCategory(id: .ai, title: "AI", symbol: "bubble.left.and.bubble.right", summary: "Choose the provider for Ask Drift. Load models and pick one in chat.", fields: [
            field("ai.provider", "Provider", .choice(Settings.AIProvider.allCases.map { .init(value: $0.rawValue, title: $0.title) }),
                  "Copilot uses your GitHub sign-in. Anthropic and OpenAI use Keychain. Changing the provider or active port clears drafts and resets chat in all windows. Saved sessions stay in History."),
            field("ai.local_port", "Local server port", .number(min: 1, max: 65535, step: 1, whole: true),
                  "Only used by Local on 127.0.0.1. LM Studio usually uses 1234 and Ollama uses 11434."),
        ]),
        SettingsCategory(id: .languages, title: "Languages", symbol: "chevron.left.forwardslash.chevron.right", summary: "Language servers, and what each is told.", fields: [
            field(
                "languages.servers", "Start language servers", .toggle,
                "The servers the language packs name, for the files of a folder a window is on."
            ),
            field(
                "languages.get_servers", "Get missing servers", .toggle,
                "When a file's server is not installed and drift ships with it, drift gets it, once, into its own folder."
            ),
        ]),
        SettingsCategory(id: .extensions, title: "Extensions", symbol: "puzzlepiece.extension", summary: "Programs that drive drift and add to it.", fields: [
            field("control.socket", "Listen for programs", .toggle, "drift ctl and features reach drift by its socket, which only you can open."),
            field(
                "control.require_token", "Require a token", .toggle,
                "A program must give a token before anything else it sends is done."
            ),
        ]),
        SettingsCategory(id: .updates, title: "Updates", symbol: "arrow.down.circle", summary: "When drift asks for a newer release.", fields: [
            field("updates.check", "Check for updates automatically", .toggle, "When drift starts, and then as often as below."),
            field(
                "updates.interval_minutes", "Minutes between checks",
                .number(
                    min: Double(Settings.updateIntervals.lowerBound), max: Double(Settings.updateIntervals.upperBound), step: 5,
                    whole: true
                ),
                "How long drift waits before it asks again."
            ),
        ]),
        SettingsCategory(
            id: .project, title: "Project", symbol: "folder",
            summary: "The settings a folder keeps for itself, in its .drift folder.", fields: []
        ),
        SettingsCategory(id: .flow, title: "Flow", symbol: "arrow.triangle.branch", summary: "How Flow looks, in every folder.", fields: [
            field(
                "flow.auto_look", "Look again when the folder changes", .toggle,
                "A look that has been made is made again by itself when the folder's files or its rules change."
            ),
            field(
                "flow.group_by", "Group the list of flows by", .choice(FlowGrouping.allCases.map { SettingsField.Choice(value: $0.rawValue, title: $0.name) }),
                "How a window's list of flows is grouped when it opens. The list's own Group By still changes one window."
            ),
        ]),
    ]

    public static func category(_ id: SettingsCategory.ID) -> SettingsCategory {
        // Every id has a category: a test holds the two together.
        categories.first { $0.id == id } ?? categories[0]
    }
}
