import Foundation
import Testing
@testable import DriftCore

/// What Flow finds in files, kept beyond one run (`flow.store`), as the
/// app asks for it. That a file drift has read is not read through
/// again, and that what is found is the same, is tested in the engine
/// (engine/crates/drift-kernel/tests/flow_store.rs); here, that the
/// shell reads what the engine says.
///
/// These need the packs' grammars built: `make grammars`.
@Suite("Flow store")
struct FlowStoreTests {
    private let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n"
    private let db = "def run_query(q):\n    cursor.execute(q)\n"

    @Test("Findings are kept where the app says, counted, cleared, and kept no more when off")
    func keeping() throws {
        let folder = try ScratchFolder(["app.py": app, "store/db.py": db])
        let caches = try ScratchFolder([:])
        let at = caches.url.appendingPathComponent("flow.sqlite")
        let session = try Packs.session()
        let kept = try session.keepFlowFindings(at: at)
        #expect(kept.path == at.path)
        #expect(kept.files == 0)

        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        let look = try workspace.lookForFlows()
        try look.wait()
        #expect(try look.poll().paths.count == 1)
        let after = try session.keepFlowFindings(at: at)
        #expect(after.files == 2)
        #expect(after.bytes > 0)

        #expect(try session.clearFlowFindings().files == 0)
        #expect(try session.keepNoFlowFindings().path == nil)
    }
}
