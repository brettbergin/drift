import Foundation
import Testing
@testable import DriftCore

/// What kind of project a folder is, as the shell reads it: the
/// engine's profile, one line saying what the folder is, and its tasks
/// as a list offers them.
@Suite("ProjectProfile")
struct ProjectProfileTests {
    private func project(
        _ kind: String, path: String = "", manager: String? = nil, frameworks: [String] = [], tools: [String] = [],
        tasks: [ProjectProfile.Task] = []
    ) -> ProjectProfile.Project {
        ProjectProfile.Project(
            path: path, kind: kind, name: nil, manager: manager, runtime: nil, environment: nil, workspace: false,
            frameworks: frameworks, tools: tools, tasks: tasks
        )
    }

    private func profile(_ projects: [ProjectProfile.Project]) -> ProjectProfile {
        ProjectProfile(projects: projects, languages: [], indexing: false)
    }

    @Test("A folder's profile comes from the engine")
    func fromTheEngine() throws {
        let folder = try ScratchFolder([
            "pyproject.toml": "[project]\nname = \"inventory\"\ndependencies = [\"fastapi\"]\n\n[dependency-groups]\ndev = [\"pytest\"]\n",
            "uv.lock": "",
            ".python-version": "3.12\n",
            "src/app.py": "",
            "README.md": "",
        ])
        let session = try Packs.session()
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        let profile = try workspace.profile()
        #expect(!profile.indexing)
        #expect(profile.projects == [
            ProjectProfile.Project(
                path: "", kind: "python", name: "inventory", manager: "uv", runtime: "3.12", environment: nil,
                workspace: false, frameworks: ["fastapi"], tools: ["pytest"],
                tasks: [
                    ProjectProfile.Task(name: "install", command: "uv sync"),
                    ProjectProfile.Task(name: "test", command: "uv run pytest"),
                ]
            ),
        ])
        // The most files first: pyproject.toml and uv.lock are both TOML.
        #expect(profile.languages.map(\.name) == ["toml", "markdown", "python"])
        #expect(profile.languages.map(\.files) == [2, 1, 1])
        #expect(profile.summary == "Python (uv, FastAPI)")
    }

    @Test("One line says what the folder is")
    func summary() {
        #expect(profile([project("python", manager: "uv", frameworks: ["fastapi"])]).summary == "Python (uv, FastAPI)")
        #expect(profile([project("node", manager: "npm", frameworks: ["next", "react"], tools: ["typescript"])]).summary
            == "TypeScript (npm, Next.js, React)")
        #expect(profile([project("node", manager: "pnpm", frameworks: ["express"])]).summary == "Node (pnpm, Express)")
        #expect(profile([project("swift", manager: "swiftpm")]).summary == "Swift")
        #expect(profile([project("go", manager: "go", frameworks: ["gin"])]).summary == "Go (Gin)")
        #expect(profile([project("cmake")]).summary == "CMake", "a kind a pack declares, called what people call it")
        #expect(profile([project("rust", manager: "cargo")]).summary == "Rust")
        #expect(profile([]).summary == "")
    }

    @Test("A folder that is several things says each, and counts the projects inside it")
    func summaryOfSeveral() {
        let monorepo = profile([
            project("make"), project("docker"),
            project("python", path: "services/api", manager: "poetry"),
            project("go", path: "tools/sync", manager: "go"),
            project("node", path: "web", manager: "pnpm"),
        ])
        #expect(monorepo.summary == "Make, Docker, 3 projects inside")
        let workspace = profile([
            project("rust", manager: "cargo"),
            project("rust", path: "crates/cli", manager: "cargo"),
        ])
        #expect(workspace.summary == "Rust, 1 project inside")
        // A folder inside that is two kinds of project is still one folder.
        let inside = profile([
            project("python", path: "app", manager: "uv"), project("make", path: "app"),
        ])
        #expect(inside.summary == "1 project inside")
    }

    @Test("A framework drift has no name for is shown as it is written")
    func unknownFramework() {
        #expect(profile([project("python", manager: "pip", frameworks: ["bottle"])]).summary == "Python (pip, bottle)")
    }

    @Test("Every task is offered, with the folder to run it in")
    func tasks() {
        let found = profile([
            project("make", tasks: [
                ProjectProfile.Task(name: "all", command: "make all"),
                ProjectProfile.Task(name: "test", command: "make test"),
            ]),
            project("node", path: "web", manager: "pnpm", tasks: [
                ProjectProfile.Task(name: "build", command: "pnpm run build"),
            ]),
        ]).runnableTasks
        #expect(found == [
            ProjectProfile.RunnableTask(command: "make all", name: "all", folder: ""),
            ProjectProfile.RunnableTask(command: "make test", name: "test", folder: ""),
            ProjectProfile.RunnableTask(command: "pnpm run build", name: "build", folder: "web"),
        ])
        #expect(found.map(\.detail) == ["all", "test", "build in web"])
    }
}
