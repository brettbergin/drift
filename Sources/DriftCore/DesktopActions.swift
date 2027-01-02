import Foundation

/// Native shells dispatch these identifiers through their usual command
/// handlers. A blank identifier separates sections after validation.
public struct DesktopActions: Decodable, Sendable {
    public let selection, document, tab, tree: [String]
    public let hints: [String: String]
    public let aliases: [String: [String]]

    public static let shared: DesktopActions = {
        let url = Bundle.main.url(forResource: "desktop-actions", withExtension: "json")
        #if DEBUG
        let file = url ?? URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources/desktop-actions.json")
        #else
        let file = url
        #endif
        func load(_ file: URL?) -> DesktopActions? {
            guard let file, let data = try? Data(contentsOf: file) else { return nil }
            return try? JSONDecoder().decode(DesktopActions.self, from: data)
        }
        return load(file) ?? DesktopActions(selection: [], document: [], tab: [], tree: [], hints: [:], aliases: [:])
    }()

    public static func sections(_ ids: [String], allowing: (String) -> Bool) -> [[String]] {
        ids.split(separator: "").map { $0.filter(allowing) }.filter { !$0.isEmpty }
    }
}
