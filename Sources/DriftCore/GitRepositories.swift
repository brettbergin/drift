/// A repository that one or more of a window's folders are in, as the
/// changes panel of a window of several folders shows it: one section
/// to a repository (docs/workspaces.md, phase 3).
public struct FolderRepository: Equatable, Sendable {
    /// The repository's top folder.
    public var root: String { status.root }
    /// What its section is called: the name of its top folder, with the
    /// folder that is in when two are called the same.
    public var title: String
    /// How it stands.
    public var status: Git.Status
    /// The places of the window's folders that are in it, in order.
    public var folders: [Int]

    public init(title: String, status: Git.Status, folders: [Int]) {
        self.title = title
        self.status = status
        self.folders = folders
    }
}

/// Which repositories a window's folders are in.
public enum GitRepositories {
    /// The repositories of the folders whose statuses are `statuses`,
    /// a folder's place to its status (nil while git has not said).
    public static func of(_ statuses: [Git.Status?]) -> [FolderRepository] {
        var found: [(status: Git.Status, folders: [Int])] = []
        for (place, status) in statuses.enumerated() {
            guard let status, status.repository else { continue }
            if let index = found.firstIndex(where: { $0.status.root == status.root }) {
                found[index].folders.append(place)
            } else {
                found.append((status, [place]))
            }
        }
        let labels = WindowFolders.labels(for: found.map(\.status.root))
        return found.indices.map { FolderRepository(title: labels[$0].text, status: found[$0].status, folders: found[$0].folders) }
    }
}
