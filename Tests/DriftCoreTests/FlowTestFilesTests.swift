import Foundation
import Testing
@testable import DriftCore

/// Flow looks through a folder's program and leaves its tests out: the
/// shell is told how many test files were left out, and a folder whose
/// own rules say `tests = true` has them looked through.
///
/// These need the packs' grammars built: `make grammars`.
@Suite("Flow leaves tests out")
struct FlowTestFilesTests {
    private let files = [
        "app.py": "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n",
        "store/db.py": "def run_query(q):\n    cursor.execute(q)\n",
        "test_app.py": "from flask import request\n\n\ndef test_search():\n    eval(request.args['x'])\n",
        "tests/helpers.py": "from flask import request\n\n\ndef helper():\n    eval(request.args['y'])\n",
    ]

    private func found(in folder: ScratchFolder) throws -> Flow.Progress {
        let workspace = try Workspace.open(path: folder.path, in: Packs.session())
        try workspace.finishIndexing()
        let look = try workspace.lookForFlows()
        try look.wait()
        return try look.poll()
    }

    @Test("A look says how many test files it left out, and finds nothing in them")
    func leftOut() throws {
        let folder = try ScratchFolder(files)
        let found = try found(in: folder)
        #expect(found.files == 2)
        #expect(found.testsLeftOut == 2)
        #expect(found.paths.map(\.title) == ["Flask request data to SQL execution"])
    }

    @Test("A folder that says tests = true has them looked through")
    func lookedThrough() throws {
        let folder = try ScratchFolder(files)
        try folder.write("tests = true\n", to: ".drift/flow.toml")
        let found = try found(in: folder)
        #expect(found.files == 4)
        #expect(found.testsLeftOut == 0)
        #expect(found.paths.count == 3)
    }
}
