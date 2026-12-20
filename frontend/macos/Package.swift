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
        // Everything the app is. The executable below only runs it, and the tests depend on this
        // library: a test target that depends on an executable makes SwiftPM compile the whole
        // app a second time, for testing.
        .target(
            name: "JanusKit",
            path: "Sources/JanusKit",
            // Keep the language tags intact on SwiftPM versions that lowercase processed localizations.
            // `Tour` is the demonstration's recording (`just tour`), played back by 「观看演示」.
            resources: [.copy("en.lproj"), .copy("zh-Hans.lproj"), .copy("Tour")]
        ),
        .executableTarget(name: "Janus", dependencies: ["JanusKit"], path: "Sources/Janus"),
        // The steward's reader of Calendar, Reminders and Notes, run by the server from Janus.app
        // (docs/decisions/20261206-steward_apple_apps.md).
        .executableTarget(name: "janus-apple", path: "Sources/JanusApple"),
        // What the app does, through JanusKit.
        .testTarget(name: "JanusTests", dependencies: ["JanusKit"], path: "Tests/JanusTests"),
        // Checks that read the sources as text (conventions a compiler does not keep). They depend
        // on no module of the app, so a change to it does not relink them.
        .testTarget(name: "JanusSourceTests", path: "Tests/JanusSourceTests"),
    ]
)
