// swift-tools-version:5.9
// Janus for macOS: the workbench. It runs the Rust orchestrator (`janus`) it ships with, talks to
// it over its HTTP API, and renders every view in SwiftUI. `janus-apple` ships beside it, for the
// server to read Calendar, Reminders and Notes once macOS allows it.
// Build and package with `just app` / `just dmg` (frontend/macos/scripts/package.sh).
import PackageDescription

let package = Package(
    name: "Janus",
    defaultLocalization: "zh-Hans",
    platforms: [.macOS("15.0")],
    targets: [
        // The app's lower layers, one module each (docs/architecture/20261031-frontend.md#source_layers).
        // A module uses only the ones below it: the compiler keeps the direction, and
        // `JanusSourceTests` (ModuleTests) the table of who may depend on whom.
        // Values and tools every layer uses, with the interface's localizations, which `L` reads.
        // `copy` keeps the language tags intact on SwiftPM versions that lowercase processed localizations.
        .target(name: "JanusBase", resources: [.copy("en.lproj"), .copy("zh-Hans.lproj")]),
        // What the server sends and takes.
        .target(name: "JanusWire", dependencies: ["JanusBase"]),
        // This Mac: the service, updates, notifications, permissions.
        .target(name: "JanusPlatform", dependencies: ["JanusBase"]),
        // Components that take values and closures.
        .target(name: "JanusDesign", dependencies: ["JanusBase"]),
        // The rest of the app, on the layers above. The executable below only runs it, and the tests
        // depend on the libraries: a test target that depends on an executable makes SwiftPM compile
        // the whole app a second time, for testing.
        .target(
            name: "JanusKit",
            dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign"],
            path: "Sources/JanusKit",
            // `Tour` is the demonstration's recording (`just tour`), played back by 「观看演示」.
            resources: [.copy("Tour")]
        ),
        .executableTarget(name: "Janus", dependencies: ["JanusKit"], path: "Sources/Janus"),
        // The steward's reader of Calendar, Reminders and Notes, run by the server from Janus.app
        // (docs/decisions/20261206-steward_apple_apps.md).
        .executableTarget(name: "janus-apple", path: "Sources/JanusApple"),
        // What the app does, through its modules.
        .testTarget(name: "JanusTests", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusKit"], path: "Tests/JanusTests"),
        // Checks that read the sources as text (conventions a compiler does not keep). They depend
        // on no module of the app, so a change to it does not relink them.
        .testTarget(name: "JanusSourceTests", path: "Tests/JanusSourceTests"),
    ]
)
