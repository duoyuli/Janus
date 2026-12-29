import Foundation
@testable import JanusBase
@testable import JanusPlatform
import Testing

@Test func versionsCompareNumberByNumber() {
    #expect(Updater.isNewer("2026.11.02", than: "2026.11.01.9"))
    #expect(Updater.isNewer("2026.11.01.10", than: "2026.11.01.9"))
    #expect(Updater.isNewer("2026.11.01.2", than: "2026.11.01"))
    #expect(!Updater.isNewer("2026.11.01", than: "2026.11.01.0"))
    #expect(!Updater.isNewer("0.1.0", than: "2026.11.01"))
}

/// A release candidate comes before the version it leads to, after any earlier one, and after
/// the candidates before it; a stable version later than a candidate is newer than it.
@Test func aCandidateComesBeforeItsVersion() {
    #expect(Updater.isNewer("2026.11.27", than: "2026.11.27-rc.2"))
    #expect(Updater.isNewer("2026.11.27-rc.2", than: "2026.11.27-rc.1"))
    #expect(Updater.isNewer("2026.11.27-rc.10", than: "2026.11.27-rc.9"))
    #expect(Updater.isNewer("2026.11.27-rc.1", than: "2026.11.26.9"))
    #expect(!Updater.isNewer("2026.11.26.9", than: "2026.11.27-rc.1"), "leaving RC never goes back to an older stable")
    #expect(!Updater.isNewer("2026.11.27-rc.1", than: "2026.11.27-rc.1"))
    #expect(Updater.isCandidate("2026.11.27-rc.1") && !Updater.isCandidate("2026.11.27.2"))
}

/// Each channel carries its own versions alone; the RC channel looks at the newest candidates that
/// are newer than what runs, two at most.
@Test func eachChannelCarriesItsOwnVersions() {
    let stable = Updater.Channel.stable, rc = Updater.Channel.rc
    #expect(stable.carries("2026.11.27") && !stable.carries("2026.11.28-rc.1"))
    #expect(rc.carries("2026.11.27-rc.1") && !rc.carries("2026.11.28"))
    let tags = ["2026.11.26.9", "2026.11.27-rc.1", "2026.11.27-rc.10", "2026.11.27-rc.9", "2026.11.27", "2026.11.20-rc.4", "2026.11.28", "x"]
    #expect(Updater.candidates(tags, newerThan: "2026.11.26") == ["2026.11.27-rc.10", "2026.11.27-rc.9"])
    #expect(Updater.candidates(tags, newerThan: "2026.11.27").isEmpty, "the version a candidate led to is newer than it")
    let rel = { (draft: Bool, manifest: Bool) -> JSON in ["draft": JSON(draft), "assets": manifest ? [["name": "Janus-Update-manifest.json"]] : []] }
    #expect(Updater.installable(rel(false, true)) && !Updater.installable(rel(true, true)) && !Updater.installable(rel(false, false)))
}

private func release(node: String) throws -> Updater.Release {
    let m: JSON = ["version": "2026.11.02", "minimumSystemVersion": "14.0", "files": [
        ["kind": "installer", "name": "Janus-Installer-macOS-2026.11.02.dmg", "sha256": "?", "size": 1],
        ["kind": "app", "name": "Janus-Update-macOS-2026.11.02-app.tar.gz", "sha256": JSON(String(repeating: "a", count: 64)), "size": 5_000_000, "content": "2026.11.02"],
        ["kind": "node", "name": "Janus-Update-macOS-2026.11.02-nodejs.tar.gz", "sha256": JSON(String(repeating: "b", count: 64)), "size": 50_000_000, "content": JSON(node)],
    ]]
    let base = "https://github.com/o/r/releases/download/v2026.11.02/"
    let assets = Dictionary(uniqueKeysWithValues: ["Janus-Update-macOS-2026.11.02-app.tar.gz", "Janus-Update-macOS-2026.11.02-nodejs.tar.gz"].map { ($0, URL(string: base + $0)!) })
    return try Updater.release(from: m, assets: assets, notes: "", page: nil)
}

@Test func onlyChangedPartsAreDownloaded() throws {
    let r = try release(node: "n1")
    #expect(Updater.plan(r, installedNode: "n1").map(\.name) == ["app"], "Node.js unchanged: reuse it")
    #expect(Updater.plan(r, installedNode: "n0").map(\.name) == ["app", "node"])
    #expect(Updater.plan(r, installedNode: nil).map(\.name) == ["app", "node"], "an app without update-parts.json")
    // A part the release does not carry makes the manifest unusable.
    #expect(throws: UpdateError.self) { try Updater.release(from: ["version": "1", "files": [["kind": "app", "name": "x", "sha256": JSON(String(repeating: "a", count: 64))]]], assets: [:], notes: "", page: nil) }
}

/// The parts of an update make one progress: bytes over the size of all of them. It never goes back,
/// takes no more than a part's size from it, and says 100% only once everything is here.
@Test func aDownloadIsOneProgressOverItsParts() {
    var d = Updater.Download(parts: [100, 300])
    #expect(d.done == 0 && d.total == 400 && d.percent == 0)
    d.received(50, of: 0)
    #expect(d.done == 50 && d.percent == 12)
    d.received(120, of: 0)
    #expect(d.done == 100, "a part counts for its size at most")
    d.received(299, of: 1)
    #expect(d.done == 399 && d.percent == 99, "not 100% while a byte is missing")
    d.received(80, of: 0)
    #expect(d.done == 399, "late news of an earlier part")
    d.received(300, of: 1)
    #expect(d.fraction == 1 && d.percent == 100)
    #expect(Updater.Download(parts: []).fraction == 0)
}

/// A minimal signed bundle, the way package.sh signs Janus.app (ad hoc here).
func signedApp(_ dir: URL, version: String, notes: String? = nil) throws -> URL {
    let app = dir.appendingPathComponent("Janus.app")
    try? FileManager.default.removeItem(at: app)
    let macos = app.appendingPathComponent("Contents/MacOS")
    try FileManager.default.createDirectory(at: macos, withIntermediateDirectories: true)
    try FileManager.default.createDirectory(at: app.appendingPathComponent("Contents/Resources/node"), withIntermediateDirectories: true)
    try "node".write(to: app.appendingPathComponent("Contents/Resources/node/LICENSE"), atomically: true, encoding: .utf8)
    if let notes { try notes.write(to: app.appendingPathComponent("Contents/Resources/release-notes.md"), atomically: true, encoding: .utf8) }
    try FileManager.default.copyItem(at: URL(fileURLWithPath: "/usr/bin/true"), to: macos.appendingPathComponent("Janus"))
    let plist: NSDictionary = ["CFBundleIdentifier": "local.janus.test", "CFBundleExecutable": "Janus", "CFBundlePackageType": "APPL", "CFBundleShortVersionString": version]
    plist.write(to: app.appendingPathComponent("Contents/Info.plist"), atomically: true)
    try Updater.run("/usr/bin/codesign", ["--force", "--sign", "-", app.path])
    return app
}

@Test func anUpdateMustBeValidSignedCodeOfTheReleasedVersion() async throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("janus-updater-\(getpid())")
    try? FileManager.default.removeItem(at: dir)
    defer { try? FileManager.default.removeItem(at: dir) }
    let current = try signedApp(dir.appendingPathComponent("current"), version: "1")
    #expect(Updater.stableRequirement(current) == nil, "an ad-hoc signature names no signer to require")
    let new = try signedApp(dir.appendingPathComponent("new"), version: "2")
    try await Updater.verify(new, like: current, version: "2")
    await #expect(throws: UpdateError.self) { try await Updater.verify(new, like: current, version: "3") }
    // A file changed after signing breaks the seal.
    try "tampered".write(to: new.appendingPathComponent("Contents/Resources/node/LICENSE"), atomically: true, encoding: .utf8)
    await #expect(throws: UpdateError.self) { try await Updater.verify(new, like: current, version: "2") }
    #expect(try Updater.sha256(current.appendingPathComponent("Contents/Resources/node/LICENSE")) == "545ea538461003efdc8c81c244531b003f6f26cfccf6c0073b3239fdedf49446", "sha256 of \"node\"")
}

/// Runs the install script with `mv` and `open` stood in: `mv` of the new bundle leaves part of it
/// behind and fails, as a copy across volumes can; `open` records what it was asked to open.
private func install(in dir: URL, newArrives: Bool) throws -> (opened: String, log: String) {
    let fm = FileManager.default
    let bin = dir.appendingPathComponent("bin"), cur = dir.appendingPathComponent("Applications/Janus.app")
    let new = dir.appendingPathComponent("new/Janus.app"), prev = dir.appendingPathComponent("previous/Janus.app")
    for d in [bin, cur, new] { try fm.createDirectory(at: d, withIntermediateDirectories: true) }
    try "old".write(to: cur.appendingPathComponent("version"), atomically: true, encoding: .utf8)
    try "new".write(to: new.appendingPathComponent("version"), atomically: true, encoding: .utf8)
    let opened = dir.appendingPathComponent("opened")
    let fakes = [
        ("mv", newArrives ? "exec /bin/mv \"$@\"" : """
         if [ "$1" = "\(new.path)" ]; then mkdir -p "$2"; echo partial > "$2/partial"; exit 1; fi
         exec /bin/mv "$@"
         """),
        ("open", "echo \"$1\" > \"\(opened.path)\""),
    ]
    for (name, body) in fakes {
        let f = bin.appendingPathComponent(name)
        try "#!/bin/sh\n\(body)\n".write(to: f, atomically: true, encoding: .utf8)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: f.path)
    }
    let script = dir.appendingPathComponent("install.sh"), log = dir.appendingPathComponent("update.log")
    try Updater.installScript.write(to: script, atomically: true, encoding: .utf8)
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/bin/sh")
    // A pid no process has: the script does not wait.
    p.arguments = [script.path, "99999999", cur.path, new.path, prev.path, log.path]
    p.environment = ["PATH": "\(bin.path):/bin:/usr/bin"]
    try p.run()
    p.waitUntilExit()
    return (try String(contentsOf: opened, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
            try String(contentsOf: log, encoding: .utf8))
}

@Test func aFailedSwapPutsTheOldAppBackWhole() throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("janus-install-\(getpid())")
    try? FileManager.default.removeItem(at: dir)
    defer { try? FileManager.default.removeItem(at: dir) }
    let cur = dir.appendingPathComponent("Applications/Janus.app")

    let failed = try install(in: dir.appendingPathComponent("failed"), newArrives: false)
    let back = dir.appendingPathComponent("failed/Applications/Janus.app")
    #expect(try String(contentsOf: back.appendingPathComponent("version"), encoding: .utf8) == "old")
    #expect(!FileManager.default.fileExists(atPath: back.appendingPathComponent("partial").path), "nothing of the new one is left")
    #expect(!FileManager.default.fileExists(atPath: back.appendingPathComponent("Janus.app").path), "the old one is not nested inside")
    #expect(failed.opened == back.path)
    #expect(failed.log.contains("restored"))

    let done = try install(in: dir, newArrives: true)
    #expect(try String(contentsOf: cur.appendingPathComponent("version"), encoding: .utf8) == "new")
    #expect(done.opened == cur.path)
}

/// A new download starts from a clean folder: versions an earlier update left behind go, the
/// app kept for going back by hand stays.
@Test func aDownloadClearsWhatEarlierUpdatesLeft() throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("janus-updates-\(UUID().uuidString)")
    let fm = FileManager.default
    for name in ["2026.11.16.2/Janus.app", "2026.11.20.8/Janus.app", "previous/Janus.app"] {
        try fm.createDirectory(at: dir.appendingPathComponent(name), withIntermediateDirectories: true)
    }
    try Data().write(to: dir.appendingPathComponent("install.sh"))
    Updater.clearStaged(dir)
    #expect(try fm.contentsOfDirectory(atPath: dir.path) == ["previous"])
    try? fm.removeItem(at: dir)
}

/// Once a version runs, what it was installed from goes. One newer than it stays, half downloaded or
/// waiting to be installed, and so does the app kept for going back by hand.
@Test func aRunningVersionClearsWhatInstalledIt() throws {
    let fm = FileManager.default
    for (running, newer) in [("2026.12.25.3", "2026.12.25.10"), ("2026.12.26-rc.1", "2026.12.26-rc.2"), ("2026.12.26-rc.2", "2026.12.26")] {
        let dir = fm.temporaryDirectory.appendingPathComponent("janus-updates-\(UUID().uuidString)")
        defer { try? fm.removeItem(at: dir) }
        for name in ["2026.11.20.8", running, newer, "previous"] {
            try fm.createDirectory(at: dir.appendingPathComponent("\(name)/Janus.app"), withIntermediateDirectories: true)
        }
        try Data().write(to: dir.appendingPathComponent("install.sh"))
        Updater.clearInstalled(dir, running: running)
        #expect(try Set(fm.contentsOfDirectory(atPath: dir.path)) == [newer, "previous"], "running \(running)")
    }
}

/// Automatic updates are on until the person turns them off, and the choice is kept.
@MainActor @Test func automaticUpdatesAreOnUntilTurnedOff() throws {
    let suite = "janus.tests.autoUpdate.\(UUID().uuidString)"
    let defaults = try #require(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    #expect(Updater(defaults: defaults).automatic, "on by default")
    Updater(defaults: defaults).automatic = false
    #expect(!Updater(defaults: defaults).automatic, "kept across launches")
}

/// A Mac follows the stable channel until the person picks RC, and the choice is kept.
@MainActor @Test func theStableChannelUntilRCIsPicked() throws {
    let suite = "janus.tests.channel.\(UUID().uuidString)"
    let defaults = try #require(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    #expect(Updater(defaults: defaults).channel == .stable)
    Updater(defaults: defaults).channel = .rc
    #expect(Updater(defaults: defaults).channel == .rc, "kept across launches")
    #expect(Updater.label("2026.11.27-rc.1") == expectedCopy("2026.11.27-rc.1 测试版", "2026.11.27-rc.1 (RC)"))
    #expect(Updater.label("2026.11.27") == "2026.11.27")
}

/// A staged version asks whether anything is at work only after a window without news of the
/// runs; while something is, it waits for the next news instead of asking again on a clock.
@Test func aStagedVersionWaitsForQuietLedByNews() async {
    var windows = [true, true, false, false]  // news in the first two windows, then none
    var answers = [true, false]  // busy at the first ask, quiet at the second
    var asked = 0, waitedForNews = 0
    let quiet = await Updater.waitForQuiet(
        window: { windows.removeFirst() },
        busy: { asked += 1; return answers.removeFirst() },
        nextNews: { waitedForNews += 1 })
    #expect(quiet && asked == 2 && waitedForNews == 1 && windows.isEmpty)
}
