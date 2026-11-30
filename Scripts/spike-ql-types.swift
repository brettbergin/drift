// M0 spike helper: print the content type macOS assigns to each file, and
// whether that type is a dynamic one (no declared type for the extension).
// Usage: swift Scripts/spike-ql-types.swift <file>...
import Foundation
import UniformTypeIdentifiers

for path in CommandLine.arguments.dropFirst() {
    let url = URL(fileURLWithPath: path)
    let type = (try? url.resourceValues(forKeys: [.contentTypeKey]))?.contentType
    let id = type?.identifier ?? "unknown"
    let parents = type?.supertypes
        .map(\.identifier)
        .filter { ["public.source-code", "public.plain-text", "public.text", "public.script", "public.data"].contains($0) }
        .sorted()
        .joined(separator: ",") ?? ""
    let name = url.lastPathComponent.padding(toLength: 16, withPad: " ", startingAt: 0)
    print("\(name) \(id.padding(toLength: 44, withPad: " ", startingAt: 0)) \(parents)")
}
