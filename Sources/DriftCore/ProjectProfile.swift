import Foundation

/// What kind of project a folder is, as the engine found it: the
/// projects in the folder and its files counted by language.
public struct ProjectProfile: Decodable, Equatable, Sendable {
    /// Something a project can run.
    public struct Task: Decodable, Equatable, Sendable {
        /// What it is called: `test`, or a script's own name.
        public var name: String
        /// The command line, to be run in the project's folder.
        public var command: String

        public init(name: String, command: String) {
            self.name = name
            self.command = command
        }
    }

    /// One project in the folder. A folder that is several things at
    /// once is a project of each kind.
    public struct Project: Decodable, Equatable, Sendable {
        /// Where it is from the workspace's root; empty for the root.
        public var path: String
        /// `python`, `node`, `rust`, `go`, `swift`, `make`, `docker`.
        public var kind: String
        public var name: String?
        /// What manages its packages: `uv`, `npm`, `cargo`.
        public var manager: String?
        /// The interpreter or toolchain it asks for, as it says it.
        public var runtime: String?
        /// Its own environment, if it has one in its folder: `.venv`.
        public var environment: String?
        /// Whether it says other projects in the folder are its members.
        public var workspace: Bool
        public var frameworks: [String]
        public var tools: [String]
        public var tasks: [Task]

        public init(
            path: String, kind: String, name: String?, manager: String?, runtime: String?, environment: String?,
            workspace: Bool, frameworks: [String], tools: [String], tasks: [Task]
        ) {
            self.path = path
            self.kind = kind
            self.name = name
            self.manager = manager
            self.runtime = runtime
            self.environment = environment
            self.workspace = workspace
            self.frameworks = frameworks
            self.tools = tools
            self.tasks = tasks
        }
    }

    /// How many of the folder's files are in one language.
    public struct Language: Decodable, Equatable, Sendable {
        /// The language pack's name.
        public var name: String
        public var title: String
        public var files: Int
        /// Of the files some pack knows, from 0 to 1.
        public var share: Double
    }

    /// A task as a list offers it.
    public struct RunnableTask: Equatable, Sendable {
        /// The command line: what is shown, and what typing narrows by.
        public var command: String
        public var name: String
        /// The project's folder, from the workspace's root.
        public var folder: String

        public init(command: String, name: String, folder: String) {
            self.command = command
            self.name = name
            self.folder = folder
        }

        /// The task's name, and where it runs when that is not the root.
        public var detail: String {
            folder.isEmpty ? name : "\(name) in \(folder)"
        }
    }

    /// The root's own projects first, then those in folders under it.
    public var projects: [Project]
    /// The most files first.
    public var languages: [Language]
    /// Whether the folder's files were still being gathered, so that
    /// more may be known shortly.
    public var indexing: Bool

    public init(projects: [Project], languages: [Language], indexing: Bool) {
        self.projects = projects
        self.languages = languages
        self.indexing = indexing
    }

    /// What a person calls a kind of project.
    private static let kinds = [
        "python": "Python", "node": "Node", "rust": "Rust", "go": "Go", "swift": "Swift", "make": "Make",
        "docker": "Docker", "cmake": "CMake",
    ]

    /// What a person calls a framework. One not here is shown as it is
    /// written.
    private static let frameworks = [
        "angular": "Angular", "astro": "Astro", "chi": "chi", "django": "Django", "echo": "Echo",
        "electron": "Electron", "express": "Express", "fastapi": "FastAPI", "fastify": "Fastify", "fiber": "Fiber",
        "flask": "Flask", "gin": "Gin", "nest": "NestJS", "next": "Next.js", "nuxt": "Nuxt", "react": "React",
        "remix": "Remix", "svelte": "Svelte", "vue": "Vue",
    ]

    /// One line saying what the folder is: each kind of project its
    /// root is, with what manages its packages where there is a choice
    /// and the frameworks it uses, then how many folders under it are
    /// projects of their own. Empty for a folder that is no project.
    public var summary: String {
        var parts: [String] = []
        for project in projects where project.path.isEmpty {
            var title = Self.kinds[project.kind] ?? project.kind
            if project.kind == "node", project.tools.contains("typescript") { title = "TypeScript" }
            var details: [String] = []
            // Where a language has several, which one is worth saying.
            if let manager = project.manager, ["python", "node"].contains(project.kind) { details.append(manager) }
            details += project.frameworks.map { Self.frameworks[$0] ?? $0 }
            parts.append(details.isEmpty ? title : "\(title) (\(details.joined(separator: ", ")))")
        }
        let inside = Set(projects.filter { !$0.path.isEmpty }.map(\.path)).count
        if inside > 0 { parts.append("\(inside) project\(inside == 1 ? "" : "s") inside") }
        return parts.joined(separator: ", ")
    }

    /// Every task of every project, in the projects' order, with the
    /// folder to run it in.
    public var runnableTasks: [RunnableTask] {
        projects.flatMap { project in
            project.tasks.map { RunnableTask(command: $0.command, name: $0.name, folder: project.path) }
        }
    }
}

extension Workspace {
    private struct Named: Encodable {
        var workspace: UInt64
    }

    /// What kind of project the folder is, as far as the files gathered
    /// so far say.
    public func profile() throws(EngineError) -> ProjectProfile {
        try session.run(.workspaceProfile, Named(workspace: id))
    }
}
