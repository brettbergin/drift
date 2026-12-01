// swift-tools-version: 6.2
import PackageDescription

// The Rust engine (engine/) is built by `make engine`, which stages
// libdrift.a in build/engine. SwiftPM only links it; run make, not bare
// `swift build`, after changing Rust code.
let engineLink: [LinkerSetting] = [
    .unsafeFlags(["-L\(Context.packageDirectory)/build/engine"]),
]

let package = Package(
    name: "Drift",
    platforms: [.macOS(.v14)],
    targets: [
        // The engine's C ABI: a module map over drift.h and libdrift.a.
        .systemLibrary(name: "CDrift", path: "Sources/CDrift"),
        // AppKit-free Swift: the engine wrapper and everything unit-testable.
        .target(
            name: "DriftCore",
            dependencies: ["CDrift"],
            path: "Sources/DriftCore",
            linkerSettings: engineLink
        ),
        // AppKit views and windows.
        .target(
            name: "DriftUI",
            dependencies: ["DriftCore"],
            path: "Sources/DriftUI"
        ),
        .executableTarget(
            name: "Drift",
            dependencies: ["DriftCore", "DriftUI"],
            path: "Sources/Drift"
        ),
        // Swaps the app bundle during an update, after the app has quit.
        .executableTarget(
            name: "drift-updater",
            dependencies: ["DriftCore"],
            path: "Sources/drift-updater",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // `drift --wait file`: asks the app to open files and returns
        // when their windows have closed, so git can use drift as its
        // editor.
        .executableTarget(
            name: "drift-wait",
            dependencies: ["DriftCore"],
            path: "Sources/drift-wait",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // `drift ctl <command>`: runs one command in a running drift,
        // over its socket, and prints the answer.
        .executableTarget(
            name: "drift-ctl",
            dependencies: ["DriftCore"],
            path: "Sources/drift-ctl",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // The Quick Look preview extension. An app extension has no main():
        // the system's NSExtensionMain is its entry point. Scripts/bundle.sh
        // wraps the binary in an .appex, which SwiftPM cannot produce.
        .executableTarget(
            name: "DriftQuickLook",
            dependencies: ["DriftCore", "DriftUI"],
            path: "Sources/DriftQuickLook",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.unsafeFlags(["-Xlinker", "-e", "-Xlinker", "_NSExtensionMain"])]
        ),
        .testTarget(
            name: "DriftCoreTests",
            dependencies: ["DriftCore"],
            path: "Tests/DriftCoreTests"
        ),
        // Views driven the way AppKit drives them (key commands, input
        // methods, mouse events), without a visible window.
        .testTarget(
            name: "DriftUITests",
            dependencies: ["DriftUI", "DriftCore"],
            path: "Tests/DriftUITests"
        ),
    ],
    swiftLanguageModes: [.v6]
)
