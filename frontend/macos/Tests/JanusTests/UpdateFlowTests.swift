import AppKit
import CryptoKit
import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusDriver
@testable import JanusPlatform
@testable import JanusShell
@testable import JanusState
import JanusWire
import Testing

// The updater from a check to the swap, against a stand-in for GitHub (`FakeGitHub`) and for the
// installed app: what is asked, downloaded and verified is real, the swap is only noted.

/// GitHub as the updater sees it, answered inside this process: what each path of the API and each
/// file holds.
private final class FakeGitHub: URLProtocol, @unchecked Sendable {
    struct Answer { var status = 200; var body = Data() }
    /// By host, so tests beside each other have a GitHub of their own.
    nonisolated(unsafe) private static var hosts: [String: @Sendable (String) async -> Answer] = [:]
    private static let lock = NSLock()

    static func serve(_ answer: @escaping @Sendable (String) async -> Answer) -> URL {
        let host = "github-\(UUID().uuidString.lowercased()).test"
        lock.withLock { hosts[host] = answer }
        URLProtocol.registerClass(FakeGitHub.self)
        return URL(string: "https://\(host)/repo")!
    }

    private static func answer(_ url: URL?) -> (@Sendable (String) async -> Answer)? {
        lock.withLock { url?.host.flatMap { hosts[$0] } }
    }

    override class func canInit(with request: URLRequest) -> Bool { answer(request.url) != nil }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    private var work: Task<Void, Never>?
    override func startLoading() {
        guard let url = request.url, let answer = Self.answer(url) else { return }
        work = Task {
            let a = await answer(url.path)
            guard !Task.isCancelled else { return }
            client?.urlProtocol(self, didReceive: HTTPURLResponse(url: url, statusCode: a.status, httpVersion: nil, headerFields: ["Content-Length": "\(a.body.count)"])!, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: a.body)
            client?.urlProtocolDidFinishLoading(self)
        }
    }
    override func stopLoading() { work?.cancel() }
}

/// Lets what waits at it through once opened.
private actor Gate {
    private var open = true
    private var waiting: [CheckedContinuation<Void, Never>] = []
    func close() { open = false }
    func release() { open = true; waiting.forEach { $0.resume() }; waiting = [] }
    func pass() async { if !open { await withCheckedContinuation { waiting.append($0) } } }
}

/// Releases on a stand-in GitHub, an installed app to update, and an updater between them.
@MainActor private final class Rig {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("janus-flow-\(UUID().uuidString)")
    let suite = "janus.tests.flow.\(UUID().uuidString)"
    /// Holds the files of releases back while closed.
    let files = Gate()
    private(set) var swapped: [URL] = []
    private(set) var updater: Updater!
    private let store: Files
    private let api: URL

    /// What the stand-in answers with, by path.
    final class Files: @unchecked Sendable {
        private let lock = NSLock()
        private var answers: [String: Data] = [:]
        private var asked: [String] = []
        subscript(path: String) -> Data? {
            get { lock.withLock { asked.append(path); return answers[path] } }
            set { lock.withLock { answers[path] = newValue } }
        }
        var paths: [String] { lock.withLock { asked } }
    }

    var asked: [String] { store.paths }

    init(running version: String, notes: String? = nil, releases: [String] = [], automatic: Bool = false, channel: Updater.Channel = .stable) async throws {
        let store = Files(), files = files, dir = dir
        self.store = store
        api = FakeGitHub.serve { path in
            if path.hasSuffix(".gz") { await files.pass() }
            return store[path].map { FakeGitHub.Answer(body: $0) } ?? FakeGitHub.Answer(status: 404)
        }
        let installed = try await Task.detached { try signedApp(dir.appendingPathComponent("installed"), version: version, notes: notes) }.value
        try await publish(releases)
        let defaults = try #require(UserDefaults(suiteName: suite))
        defaults.set(automatic, forKey: Updater.automaticKey)
        defaults.set(channel.rawValue, forKey: Updater.channelKey)
        updater = Updater(defaults: defaults, app: UpdatingApp(version: version, bundle: installed, releases: api) { [weak self] in self?.swapped.append($0) },
                          home: .current(["JANUS_HOME": dir.appendingPathComponent("home").path]))
    }

    deinit {
        try? FileManager.default.removeItem(at: dir)
        UserDefaults().removePersistentDomain(forName: suite)
    }

    /// The releases there are now, newest first. One named in `building` has its tag and no release
    /// yet. Packing them stays off the main actor: other tests time what runs there.
    func publish(_ versions: [String], building: [String] = []) async throws {
        let dir = dir, api = api, store = store
        let list = try await Task.detached { try versions.map { try Self.release($0, in: dir, api: api, store: store) } }.value
        store["/repo/releases/latest"] = list.first { !$0["prerelease"].truthy }?.data()
        store["/repo/git/matching-refs/tags/v"] = JSON.array((building + versions).map { ["ref": JSON("refs/tags/v\($0)")] }).data()
    }

    /// Release `version`, its app packed as package.sh does.
    nonisolated private static func release(_ version: String, in dir: URL, api: URL, store: Files) throws -> JSON {
        let at = dir.appendingPathComponent(version)
        _ = try signedApp(at, version: version)
        let file = "Janus-Update-macOS-\(version)-app.tar.gz"
        try Updater.run("/usr/bin/tar", ["-czf", at.appendingPathComponent(file).path, "-C", at.path, "Janus.app"])
        let data = try Data(contentsOf: at.appendingPathComponent(file))
        let part: JSON = ["kind": "app", "name": JSON(file), "sha256": JSON(SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()),
                          "size": JSON(data.count), "content": JSON(version)]
        store["/repo/files/\(file)"] = data
        let mine = String(decoding: JSON.object(["version": JSON(version), "minimumSystemVersion": "14.0", "files": .array([part])]).data(), as: UTF8.self)
        store["/repo/files/\(version)/list"] = JSON.object(["platforms": ["plan9": ["manifest": "?"], "mac": ["manifest": JSON(mine)]]]).data()
        let asset = { (name: String, path: String) -> JSON in ["name": JSON(name), "browser_download_url": JSON(api.appendingPathComponent("files/\(path)").absoluteString)] }
        let release: JSON = ["tag_name": JSON("v\(version)"), "draft": false, "prerelease": JSON(version.contains("-rc.")), "body": JSON("- 改进：\(version)"),
                             "assets": .array([asset(file, file), asset("Janus-Update-manifest.json", "\(version)/list")])]
        store["/repo/releases/tags/v\(version)"] = release.data()
        return release
    }

    /// The part a release has, not what its checksum was taken of.
    func breakRelease(_ version: String) { store["/repo/files/Janus-Update-macOS-\(version)-app.tar.gz"] = Data("no archive".utf8) }

    /// Takes the list of a release's files away, or the Mac's part of it; what it returns puts all back.
    func withoutList(_ version: String, _ how: String) -> () -> Void {
        let list = "/repo/files/\(version)/list", pages = ["/repo/releases/latest", "/repo/releases/tags/v\(version)"]
        let before = ([list] + pages).map { ($0, store[$0]) }
        switch how {
        case "gone since": store[list] = nil
        case "no part": store[list] = Data(#"{"platforms":{"windows":{"manifest":"{}"}}}"#.utf8)
        default:
            for page in pages { store[page] = store[page].map { Data(String(decoding: $0, as: UTF8.self).replacingOccurrences(of: "Janus-Update-manifest.json", with: "update.json").utf8) } }
        }
        return { [store] in for (path, data) in before { store[path] = data } }
    }

    /// The versions waiting on disk to be put in place.
    var onDisk: [String] { ((try? FileManager.default.contentsOfDirectory(atPath: dir.appendingPathComponent("home/cache/updates").path)) ?? []).sorted() }

    func until(_ what: String, _ done: (Updater) -> Bool) async throws {
        for _ in 0..<400 {
            if done(updater) { return }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        Issue.record("\(what): still \(updater.state)")
    }
}

/// With automatic updates off, the person downloads a new version and it waits for them to restart:
/// nothing is swapped in on its own, and what they restart into is what was downloaded and verified.
@MainActor @Test func aVersionIsDownloadedThenSwappedInWhenAsked() async throws {
    let rig = try await Rig(running: "2026.12.22", notes: "### 改进\n\n- 现在这一版\n\n<!-- --><details><summary>English</summary><!-- -->\n\n### Improved\n\n- This one\n\n<!-- --></details><!-- -->", releases: ["2026.12.23"])
    let u = rig.updater!
    #expect(u.status.action == .check)
    #expect(u.currentNotes.map { ReleaseNotes.text($0, english: false) } == "### 改进\n\n- 现在这一版")
    #expect(u.versionNotes.map(\.version) == ["2026.12.22"])
    await u.check()
    #expect(u.versionNotes.map(\.version) == ["2026.12.23", "2026.12.22"], "the newer one first")
    #expect(u.state == .available && u.status.action == .download)
    #expect(u.status.title == expectedCopy("有新版本 2026.12.23", "2026.12.23 is available") && u.status.isNews)

    await rig.files.close()
    let downloading = Task { await u.download() }
    try await rig.until("downloading") { if case .downloading = $0.state { true } else { false } }
    #expect(u.status.progress != nil && u.status.action == nil, "nothing to press while it downloads")
    await rig.files.release()
    await downloading.value
    #expect(u.state == .ready && u.status.action == .restart && rig.swapped.isEmpty)
    #expect(!u.status.note.contains(expectedCopy("自己装上", "by itself")))
    u.automatic = true
    #expect(u.status.note.contains(expectedCopy("自己装上", "by itself")), "with automatic updates on, it says it installs by itself")
    u.automatic = false

    u.installStaged()
    #expect(rig.swapped.map(\.lastPathComponent) == ["Janus.app"] && rig.swapped[0].path.contains("/2026.12.23/"))
    #expect(u.state == .relaunching && u.status.action == nil && u.status.busy)
}

/// A download that is not what was released is refused, said why, and tried again as a download; a
/// check that failed is tried again as a check.
@MainActor @Test func whatFailedIsTriedAgain() async throws {
    let rig = try await Rig(running: "2026.12.22", releases: ["2026.12.23"])
    let u = rig.updater!
    await u.check()
    rig.breakRelease("2026.12.23")
    await u.download()
    #expect(u.status.title == expectedCopy("没能更新到 2026.12.23", "Couldn't update to 2026.12.23"))
    #expect(u.status.action == .retry && u.status.problem != nil && rig.swapped.isEmpty)
    u.installStaged()
    #expect(rig.swapped.isEmpty, "nothing was verified, so nothing is swapped in")

    let offline = try await Rig(running: "2026.12.22")
    await offline.updater.check()
    #expect(offline.updater.status.title == expectedCopy("没能检查更新", "Couldn't check for updates") && offline.updater.status.action == .retry)
    await offline.updater.retry()
    #expect(offline.asked.count == 2 && offline.updater.status.action == .retry)
}

/// Nothing newer: up to date, and when that was looked up. An app that is no release says so and
/// offers nothing.
@MainActor @Test func upToDateSaysWhenItWasChecked() async throws {
    let rig = try await Rig(running: "2026.12.23", releases: ["2026.12.23", "2026.12.22"])
    await rig.updater.check()
    let s = rig.updater.status
    let at = L.dateTime(try #require(rig.updater.checkedAt).timeIntervalSince1970 * 1000)
    #expect(s.title == expectedCopy("已是最新，\(at) 检查过", "Up to date. Last checked: \(at)") && s.note.isEmpty)
    #expect(s.action == .check && s.problem == nil && !s.isNews)
    #expect(rig.updater.channelNote.isEmpty, "nothing to say of following stable on a stable version")
    #expect(rig.updater.versionNotes.isEmpty, "a build without notes has none to show")

    let own = Updater(app: UpdatingApp(version: "0", bundle: rig.dir, releases: nil))
    #expect(!own.enabled && own.status.action == nil)
    await own.check()
    #expect(own.state == .idle)
}

/// 「重启并更新」 asks first while something is at work, and does nothing on a no.
@MainActor @Test func restartingAsksWhileSomethingIsAtWork() async throws {
    let rig = try await Rig(running: "2026.12.22", releases: ["2026.12.23"])
    let stores = AppStores.forTests(), u = stores.root.services.updater
    #expect(!u.enabled, "the services of a test have no updates")
    await rig.updater.check()
    await rig.updater.download()
    let effects = try #require(stores.root.services.effects as? DriverEffects)
    rig.updater.isBusy = { true }
    await stores.root.restartToUpdate(rig.updater)
    #expect(effects.asked != nil && rig.swapped.isEmpty)
    effects.answer = true
    await stores.root.restartToUpdate(rig.updater)
    #expect(rig.swapped.count == 1)
}

/// Each channel finds, downloads and installs its own releases alone, however new the other's are,
/// also with automatic updates on.
@MainActor @Test func aChannelNeverTakesTheOthersReleases() async throws {
    let stable = try await Rig(running: "2026.12.22", releases: ["2026.12.24-rc.2", "2026.12.22"], automatic: true)
    await stable.updater.check()
    #expect(stable.updater.state == .upToDate && stable.updater.latest == nil && stable.onDisk.isEmpty)
    #expect(stable.updater.status.title.hasPrefix(expectedCopy("已是最新，", "Up to date. ")))
    try await stable.publish(["2026.12.24-rc.2", "2026.12.23"])
    await stable.updater.check()
    #expect(stable.updater.state == .ready && stable.updater.latest?.version == "2026.12.23")

    let rc = try await Rig(running: "2026.12.23-rc.1", releases: ["2026.12.24", "2026.12.23-rc.1"], automatic: true, channel: .rc)
    let u = rc.updater!
    await u.check()
    #expect(u.state == .upToDate && u.latest == nil && rc.onDisk.isEmpty)
    #expect(u.status.title.hasPrefix(expectedCopy("已是最新的测试版，", "Up to date with the latest release candidate. ")) && u.status.action == .check)
    #expect(u.newerStable == "2026.12.24" && u.channelNote.contains("2026.12.24"), "it says the stable version is there to switch to")
    // One is tagged and still being built: the newest that is out is taken.
    try await rc.publish(["2026.12.25-rc.1", "2026.12.24"], building: ["2026.12.25-rc.2"])
    await u.check()
    #expect(u.state == .ready && u.latest?.version == "2026.12.25-rc.1" && rc.onDisk == ["2026.12.25-rc.1"])
    #expect(u.newerStable == nil)
}

/// No candidate at all, or only older ones: up to date, not an error.
@MainActor @Test func aChannelWithoutCandidatesIsUpToDate() async throws {
    let none = try await Rig(running: "2026.12.23", releases: ["2026.12.23"], channel: .rc)
    await none.updater.check()
    #expect(none.updater.state == .upToDate)
    #expect(none.updater.status.title.hasPrefix(expectedCopy("还没有比它新的测试版，", "No newer release candidate yet. ")))
    #expect(none.updater.channelNote.contains("2026.12.23"))
    let older = try await Rig(running: "2026.12.23", releases: ["2026.12.23", "2026.12.22-rc.3"], channel: .rc)
    await older.updater.check()
    #expect(older.updater.state == .upToDate && older.updater.latest == nil)
}

/// Back on stable, a candidate stays until a stable version is newer than it.
@MainActor @Test func leavingRCNeverGoesBackToAnOlderVersion() async throws {
    let rig = try await Rig(running: "2026.12.24-rc.1", releases: ["2026.12.24-rc.1", "2026.12.23"], automatic: true, channel: .rc)
    let u = rig.updater!
    await u.check()
    u.channel = .stable
    try await rig.until("asked the stable channel") { $0.state == .upToDate }
    #expect(u.latest == nil && rig.onDisk.isEmpty && rig.swapped.isEmpty)
    #expect(u.status.title.hasPrefix(expectedCopy("还没有比它新的稳定版，", "No newer stable version yet. ")))
    #expect(u.channelNote.contains("2026.12.24-rc.1"))
    try await rig.publish(["2026.12.24", "2026.12.24-rc.1"])
    await u.check()
    #expect(u.state == .ready && u.latest?.version == "2026.12.24")
}

/// Changing the channel throws away what the other one downloaded: it can no longer be swapped in,
/// by hand or on its own, and is gone from this Mac. Then the new channel is asked.
@MainActor @Test func changingTheChannelDropsWhatWasDownloaded() async throws {
    let rig = try await Rig(running: "2026.12.22", releases: ["2026.12.24-rc.1", "2026.12.22"], automatic: true, channel: .rc)
    let u = rig.updater!
    await u.check()
    #expect(u.state == .ready && rig.onDisk == ["2026.12.24-rc.1"])
    u.channel = .stable
    #expect(u.state == .checking && u.staged == nil, "at once, before the new channel answers")
    u.installStaged()
    try await rig.until("asked the stable channel") { $0.state == .upToDate }
    u.installStaged()
    #expect(rig.swapped.isEmpty && rig.onDisk.isEmpty && u.latest == nil)
}

/// The same halfway through a download: it stops, says nothing more, and what came goes; the new
/// channel's version is what gets downloaded.
@MainActor @Test func changingTheChannelStopsADownload() async throws {
    let rig = try await Rig(running: "2026.12.22", releases: ["2026.12.24-rc.1", "2026.12.23"], automatic: true, channel: .rc)
    let u = rig.updater!
    await rig.files.close()
    let checking = Task { await u.check() }
    try await rig.until("downloading") { if case .downloading = $0.state { true } else { false } }
    #expect(u.latest?.version == "2026.12.24-rc.1")
    u.channel = .stable
    #expect(u.latest == nil && u.state == .checking)
    await checking.value
    await rig.files.release()
    try await rig.until("the stable version downloaded") { $0.state == .ready }
    #expect(u.latest?.version == "2026.12.23" && rig.onDisk == ["2026.12.23"] && rig.swapped.isEmpty)
    // To and fro: the last choice counts.
    u.channel = .rc
    u.channel = .stable
    u.channel = .rc
    try await rig.until("the candidate downloaded") { $0.state == .ready }
    #expect(u.latest?.version == "2026.12.24-rc.1" && rig.onDisk == ["2026.12.24-rc.1"])
}

/// What an earlier run of the app left downloaded, of either channel, is not swapped in after it
/// opens again: only what this one downloaded and verified is.
@MainActor @Test func aDownloadLeftFromBeforeIsNotInstalled() async throws {
    let rig = try await Rig(running: "2026.12.22", releases: ["2026.12.22"], automatic: true)
    try FileManager.default.createDirectory(at: rig.updater.home.updates.appendingPathComponent("2026.12.24-rc.1/Janus.app"), withIntermediateDirectories: true)
    rig.updater.installStaged()
    await rig.updater.check()
    rig.updater.installStaged()
    #expect(rig.updater.state == .upToDate && rig.swapped.isEmpty)
}

/// The list of a release's files is away for a moment while another platform's part is added to it, and one may be there without
/// the Mac's: neither is an update, nor a failure.
@MainActor @Test(arguments: ["no asset", "gone since", "no part"]) func aReleaseWhoseListIsAwayIsNoUpdateYet(how: String) async throws {
    for channel in [Updater.Channel.stable, .rc] {
        let version = channel == .rc ? "2026.11.28-rc.1" : "2026.11.28"
        let rig = try await Rig(running: "2026.11.27", releases: [version], channel: channel)
        let kept = rig.withoutList(version, how)
        await rig.updater.check()
        #expect(rig.updater.state == .upToDate)
        kept()
        await rig.updater.check()
        #expect(rig.updater.latest?.version == version)
    }
}

/// The changes of a version in the interface's language alone, without the tags GitHub folds them by and without the
/// downloads, by kind, each with the platform it is of. The text is what publish_release.py writes for the cases in
/// `backend/testdata/release-notes`; its own test and the Windows app's read the same.
@MainActor @Test func releaseNotesAreTheChangesInOneLanguageByKind() throws {
    let root = ProcessInfo.processInfo.environment["JANUS_E2E_GUEST"] == "1"
        ? URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        : URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../..").standardizedFileURL
    let cases = root.appendingPathComponent("backend/testdata/release-notes")
    let written = try String(contentsOf: cases.appendingPathComponent("body.md"), encoding: .utf8)
    let expected = try JSON.parse(Data(contentsOf: cases.appendingPathComponent("read.json")))
    for raw in [written, written.replacingOccurrences(of: "\n", with: "\r\n"), written.components(separatedBy: "\n\n---\n")[0]] {
        for language in ["zh", "en"] {
            let read = ReleaseNotes.grouped(ReleaseNotes.text(raw, english: language == "en")), said = expected[language]
            #expect(read.text == said["text"].str)
            #expect(read.groups == said["groups"].array.map { group in
                .init(kind: ReleaseNotes.Kind(rawValue: group["kind"].str)!, changes: group["changes"].array.map(\.str))
            })
            #expect(read.groups.count == 4)
        }
    }
}

/// Notes in one language show in the other too, and words under no heading stay as they were written.
@MainActor @Test func releaseNotesInOneLanguageStillRead() {
    #expect(ReleaseNotes.text("### 修复\n\n- 更新后停住。\n\n---\n\n## 下载", english: true) == "### 修复\n\n- 更新后停住。")
    for old in ["只改了发布流程。", ""] {
        let read = ReleaseNotes.grouped(ReleaseNotes.text(old, english: false))
        #expect(read.text == old && read.groups.isEmpty)
    }
}

/// 2026.12.29 was released with each change's first sentence on a line of its own: it is still one change, all of it read.
@MainActor @Test func releaseNotesOf20261229StillRead() {
    let read = ReleaseNotes.grouped("### 修复\n\n- **macOS** · 会留着  \n  以前看不到。\n- 点得开").groups
    #expect(read == [.init(kind: .fixed, changes: ["**macOS** · 会留着  \n以前看不到。", "点得开"])])
    #expect(read.first.map { MDDoc.parse($0.changes[0]) } == [.para("**macOS** · 会留着\n以前看不到。")])
}
