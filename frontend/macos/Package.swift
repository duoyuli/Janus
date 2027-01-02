// swift-tools-version:5.9
// Janus for macOS: the workbench. It runs the Rust orchestrator (`janus`) it ships with, talks to
// it over its HTTP API, and renders every view in SwiftUI. `janus-apple` ships beside it, for the
// server to read Calendar, Reminders and Notes once macOS allows it.
// Build and package with `just app` / `just dmg` (frontend/macos/scripts/package.sh).
import PackageDescription

let package = Package(
    name: "Janus",
    defaultLocalization: "zh-Hans",
    // The oldest macOS the app opens on is written in three places that change together: here,
    // `LSMinimumSystemVersion` in Info.plist, and `minimumSystemVersion` of the lists of
    // update files (scripts/sign-app.sh). The updater asks only the last one: left behind, it would update a Mac
    // to an app that no longer opens there.
    platforms: [.macOS("15.0")],
    targets: [
        // The app's lower layers, one module each. A module uses only the ones below it: the compiler
        // keeps the direction, and `JanusSourceTests` (ModuleTests) the table of who may depend on whom.
        // Values and tools every layer uses, with the interface's localizations, which `L` reads.
        // `copy` keeps the language tags intact on SwiftPM versions that lowercase processed localizations.
        .target(name: "JanusBase", resources: [.copy("en.lproj"), .copy("zh-Hans.lproj")]),
        // What the server sends and takes.
        .target(name: "JanusWire", dependencies: ["JanusBase"]),
        // This Mac: the service, updates, notifications, permissions.
        .target(name: "JanusPlatform", dependencies: ["JanusBase"]),
        // Components that take values and closures.
        .target(name: "JanusDesign", dependencies: ["JanusBase"], resources: [.copy("AgentLogos"), .copy("CodeLanguages"), .copy("Fonts")]),
        // What every page shares: the root store, the global stream, navigation and sheets, the
        // open record, the guide and the demonstration's playback. `Tour` is the demonstration's
        // recording (`just tour`), played back by 「观看演示」.
        .target(name: "JanusState", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign"], resources: [.copy("Tour")]),
        // Picking who does a piece of work: the people, a team being put together, a preset.
        .target(name: "JanusPeople", dependencies: ["JanusBase", "JanusWire", "JanusDesign", "JanusState"]),
        // The session card every record shows.
        .target(name: "JanusSession", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople"]),
        // The features, each beside the others, none using another: starting work and the projects'
        // pages, goal runs, chats with Loops and project memory, the steward, the settings.
        .target(name: "JanusProjects", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession"]),
        .target(name: "JanusRuns", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession"]),
        .target(name: "JanusSolos", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession"]),
        .target(name: "JanusSteward", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession"]),
        .target(name: "JanusSettings", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession"]),
        // The window: the sidebar, the inbox, a record's page by its kind, the
        // sheets and the menus, putting the features together.
        .target(name: "JanusShell", dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession", "JanusProjects", "JanusRuns", "JanusSolos", "JanusSteward", "JanusSettings"]),
        // The end-to-end driver (`JANUS_SNAPSHOT_DIR`): only the executable links it, and the
        // product reaches it only through its seams.
        .target(
            name: "JanusDriver",
            dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession", "JanusProjects", "JanusSolos", "JanusSteward", "JanusSettings", "JanusShell"]
        ),
        // The composition root: it builds the services and the driver and runs the app. The tests
        // depend on the libraries: a test target that depends on an executable makes SwiftPM
        // compile the whole app a second time, for testing.
        .executableTarget(name: "Janus", dependencies: ["JanusBase", "JanusPlatform", "JanusDesign", "JanusState", "JanusShell", "JanusDriver"]),
        // What the interface's hot paths cost, without a window on screen (`just bench`).
        .executableTarget(name: "JanusBench", dependencies: ["JanusBase", "JanusWire", "JanusDesign", "JanusPlatform", "JanusState", "JanusSession"]),
        // The steward's reader of Calendar, Reminders and Notes, run by the server from Janus.app.
        .executableTarget(name: "janus-apple", path: "Sources/JanusApple"),
        // What the app does, through its modules.
        .testTarget(
            name: "JanusTests",
            dependencies: ["JanusBase", "JanusWire", "JanusPlatform", "JanusDesign", "JanusState", "JanusPeople", "JanusSession", "JanusProjects", "JanusRuns", "JanusSolos", "JanusSteward", "JanusSettings", "JanusShell", "JanusDriver"]
        ),
        // Checks that read the sources as text (conventions a compiler does not keep). They depend
        // on no module of the app, so a change to it does not relink them.
        .testTarget(name: "JanusSourceTests", path: "Tests/JanusSourceTests"),
    ]
)
