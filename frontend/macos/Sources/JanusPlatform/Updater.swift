import AppKit
import CryptoKit
import Foundation
import JanusBase
import Observation
import Security

/// The app that updates itself: which version it is, where it is, and where its releases are.
package struct UpdatingApp {
    package let version: String
    package let bundle: URL
    /// GitHub's API of the repository with the releases; nil for an app that does not update itself.
    let releases: URL?
    /// Puts the new version in this one's place and opens it; nil for the installer's script. An app
    /// a test drives only notes it.
    let replace: (@MainActor (URL) -> Void)?

    package init(version: String, bundle: URL, releases: URL?, replace: (@MainActor (URL) -> Void)? = nil) {
        self.version = version
        self.bundle = bundle
        self.releases = releases
        self.replace = replace
    }

    /// The app that is running. Only a released Janus.app updates itself: `swift run` and `just mac`
    /// do not, and a local build has no update source (`package.sh` without `--version`).
    package static var running: UpdatingApp {
        let bundle = Bundle.main.bundleURL
        let repo = bundle.pathExtension == "app" ? repo : nil
        return UpdatingApp(version: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0", bundle: bundle,
                           releases: repo.flatMap { URL(string: "https://api.github.com/repos/\($0)") })
    }

    /// Where the releases of the app that is running are, as `owner/name` (Info.plist).
    package static var repo: String? {
        (Bundle.main.infoDictionary?["JanusUpdateRepo"] as? String).flatMap { $0.isEmpty ? nil : $0 }
    }
}

/// In-app updates of Janus.app from the GitHub releases of `JanusUpdateRepo` (Info.plist).
///
/// A release carries `manifestName` and, for the Mac, two parts: the bundle without Node.js, and Node.js. Only the
/// parts that changed are downloaded (Node.js is reused when its content hash is the same), each
/// checked against the SHA-256 it gives, put together under `cache/updates/<version>/` in Janus
/// home, and checked as signed code: valid, and, when the running app has a stable signing identity,
/// signed by that same identity. It then waits (`State.ready`) until it is swapped in: a small
/// script does it after the app quits and opens the new one, which clears away all of it but
/// `previous/`, the version before.
///
/// The app downloads with URLSession, which sets no quarantine flag, so Gatekeeper does not stop
/// the new version the way it stops a DMG downloaded in a browser.
///
/// With automatic updates on (the default, Settings › 通用), a new version found by a check is
/// downloaded and checked at once, then swapped in once the server has no run at work. Off, the
/// person downloads it. Either way they can swap it in at once (`AppStore.restartToUpdate`).
// @project-doc docs/architecture/20261031-frontend.md#updates
@Observable @MainActor
package final class Updater {
    /// How far the update is. What the app says of each is `UpdateStatus`.
    package enum State: Equatable {
        case idle, checking, upToDate, available
        case downloading(Download)
        case verifying
        /// Downloaded and checked (`staged`): swapped in once nothing is at work, or by hand.
        case ready
        case relaunching
        case failed(Step, Problem)

        package var isWorking: Bool {
            switch self {
            case .downloading, .verifying, .relaunching: true
            default: false
            }
        }
    }

    /// What can fail, and is tried again as such.
    package enum Step { case check, install }

    struct Part: Equatable {
        let name: String
        let file: String
        let sha256: String
        let size: Int
        let content: String
        var url: URL?
    }

    package struct Release: Equatable {
        package let version: String
        let parts: [Part]
        let minimumSystemVersion: String
        package let notes: String
        package let page: URL?
    }

    /// Which releases this Mac follows, and nothing but those (`carries`). Stable: the date releases
    /// from main. RC: the release candidates (prereleases) tagged on test branches. Only the person
    /// crosses over, by changing it. That never goes back to an older version: the build stays until
    /// one of the new channel is newer, as an older server refuses data a newer one has upgraded.
    package enum Channel: String, CaseIterable, Identifiable {
        case stable, rc
        package var id: String { rawValue }
        package var title: String {
            switch self {
            case .stable: L.text("稳定版")
            case .rc: L.text("测试版（RC）")
            }
        }
        /// Whether `version` is this channel's.
        func carries(_ version: String) -> Bool { Updater.isCandidate(version) == (self == .rc) }
    }

    package private(set) var state: State = .idle
    package private(set) var latest: Release?
    /// On RC, a stable version newer than the one running, when there is no newer candidate. It is
    /// only told of (`channelNote`).
    package private(set) var newerStable: String?
    package private(set) var checkedAt: Date?
    /// Set while installing, so quitting does not ask about runs at work a second time.
    package private(set) var quitting = false
    /// Stops the server the app started before it exits to install a new version.
    package var onQuit: (() -> Void)?
    /// Whether a run or the steward is at work that reopening the app would cut off, as the server
    /// says now (`AppStore.busyForUpdate`); until the app can ask (not connected, no answer), it counts as busy.
    package var isBusy: () async -> Bool = { true }
    /// The new version downloaded and checked, waiting to be swapped in (`State.ready`).
    private(set) var staged: URL?
    /// Install new versions without asking: download one as soon as it is found and swap it in
    /// once nothing is at work. Saved in the app's preferences; on unless turned off.
    package var automatic: Bool {
        didSet {
            defaults.set(automatic, forKey: Self.automaticKey)
            if automatic, case .ready = state { swapInWhenQuiet() } else if !automatic { waiting?.cancel() }
        }
    }

    /// The channel this Mac follows, saved in the app's preferences; stable unless chosen.
    package var channel: Channel {
        didSet {
            guard channel != oldValue else { return }
            defaults.set(channel.rawValue, forKey: Self.channelKey)
            if enabled, state != .relaunching { followChannel() }
        }
    }

    private let app: UpdatingApp
    package var current: String { app.version }
    /// What the version running changed (`ReleaseNotes`), as it was packaged; nil in a build that is no release.
    package let currentNotes: String?
    /// What there is to read of what changed: the newer version, then the one running. Empty in a
    /// build that is no release.
    package var versionNotes: [VersionNotes] {
        (latest.map { [VersionNotes(version: $0.version, notes: $0.notes, page: $0.page)] } ?? [])
            + (currentNotes.map { [VersionNotes(version: current, notes: $0)] } ?? [])
    }
    let home: JanusHome
    @ObservationIgnored private var timer: Task<Void, Never>?
    @ObservationIgnored private var waiting: Task<Void, Never>?
    /// The check or download that goes on, one at a time (`run`). Once it is cancelled it changes nothing more.
    @ObservationIgnored private var flow: Task<Void, Never>?
    /// News of the runs (`runNews`): how many came, and the waiting version's ear for the next.
    @ObservationIgnored private var newsCount = 0
    @ObservationIgnored private var news: AsyncStream<Void>.Continuation?
    @ObservationIgnored private let defaults: UserDefaults

    /// Every five minutes: with automatic updates on, a release reaches people within minutes,
    /// and twelve checks an hour stay well inside GitHub's 60 unauthenticated requests per hour.
    static let checkEvery: UInt64 = 5 * 60
    static let automaticKey = "janus.autoUpdate"
    static let channelKey = "janus.updateChannel"
    /// How long the runs stay without news before a staged version asks whether anything is at
    /// work: a run that is only starting (created, not yet listed as working) has news in that time.
    static let quietWindow: UInt64 = 30

    package init(defaults: UserDefaults = .janus, app: UpdatingApp = .running, home: JanusHome = .current()) {
        self.defaults = defaults
        self.app = app
        self.home = home
        automatic = defaults.object(forKey: Self.automaticKey) as? Bool ?? true
        channel = defaults.string(forKey: Self.channelKey).flatMap(Channel.init(rawValue:)) ?? .stable
        currentNotes = try? String(contentsOf: app.bundle.appendingPathComponent("Contents/Resources/release-notes.md"), encoding: .utf8)
    }

    /// Before a download: everything an earlier update left in `dir` goes, versions downloaded and
    /// never installed included, except `previous/`, the app to go back to by hand.
    nonisolated static func clearStaged(_ dir: URL) {
        let fm = FileManager.default
        for name in (try? fm.contentsOfDirectory(atPath: dir.path)) ?? [] where name != "previous" {
            try? fm.removeItem(at: dir.appendingPathComponent(name))
        }
    }

    /// Once `running` has started: the version it was installed from, the ones before it and the script
    /// that swapped it in go. A newer one stays, being downloaded or never installed, and so does
    /// `previous/`.
    nonisolated static func clearInstalled(_ dir: URL, running: String) {
        let fm = FileManager.default
        for name in (try? fm.contentsOfDirectory(atPath: dir.path)) ?? [] where name != "previous" && !isNewer(name, than: running) {
            try? fm.removeItem(at: dir.appendingPathComponent(name))
        }
    }

    /// Whether this app updates itself at all (`UpdatingApp.releases`).
    package var enabled: Bool { app.releases != nil }

    /// Do `step`, or wait for the one that goes on.
    private func run(_ step: @escaping @MainActor () async -> Void) async {
        if let flow { return await flow.value }
        await begin(step).value
    }

    @discardableResult private func begin(_ step: @escaping @MainActor () async -> Void) -> Task<Void, Never> {
        let task = Task { [weak self] in
            await step()
            if !Task.isCancelled { self?.flow = nil }
        }
        flow = task
        return task
    }

    /// The channel changed: what the other one had goes, found, half downloaded or waiting to be
    /// swapped in, from this Mac too; then the new one is asked.
    private func followChannel() {
        let old = flow
        old?.cancel()
        waiting?.cancel()
        staged = nil
        latest = nil
        newerStable = nil
        state = .checking
        begin { [weak self] in
            await old?.value
            guard let self, !Task.isCancelled else { return }
            Self.clearStaged(self.home.updates)
            await self.look()
        }
    }

    /// What `begin` runs says how far it is, unless it was cancelled meanwhile.
    private func now(_ new: State) throws {
        try Task.checkCancellation()
        state = new
    }

    /// How much an update downloads, given what is installed.
    package var downloadSize: Int { latest.map { Self.plan($0, installedNode: installedNode).reduce(0) { $0 + $1.size } } ?? 0 }

    var installedNode: String? {
        guard let data = try? Data(contentsOf: app.bundle.appendingPathComponent("Contents/Resources/update-parts.json")),
              let j = try? JSON.parse(data) else { return nil }
        return j["node"].string
    }

    // MARK: Checking

    /// Clear what installing this version left, then check shortly after launch and every few minutes.
    package func start() {
        guard enabled, timer == nil else { return }
        let (dir, running) = (home.updates, current)
        Task.detached(priority: .utility) { Self.clearInstalled(dir, running: running) }
        timer = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 20_000_000_000)
            while !Task.isCancelled {
                await self?.check()
                try? await Task.sleep(nanoseconds: Self.checkEvery * 1_000_000_000)
            }
        }
    }

    /// Ask GitHub for a newer release of the channel. The result is shown where the update page
    /// reads it; nothing pops up.
    package func check() async {
        // Installing, or a version waiting to be swapped in: nothing to ask GitHub.
        guard enabled, !state.isWorking else { return }
        if state == .ready { return lookAgain() }
        await run { [weak self] in await self?.look() }
    }

    private func look() async {
        guard let releases = app.releases else { return }
        state = .checking
        do {
            let found = try await Self.find(on: channel, newerThan: current, from: releases)
            try Task.checkCancellation()
            checkedAt = Date()
            newerStable = found.newerStable
            latest = found.release
            state = latest == nil ? .upToDate : .available
            if latest != nil, automatic { await bring() }
        } catch {
            if !Task.isCancelled { state = .failed(.check, .of(error)) }
        }
    }

    /// The release of `channel` to update to, if there is one newer than `current` that this Mac can run.
    nonisolated static func find(on channel: Channel, newerThan current: String, from api: URL) async throws -> (release: Release?, newerStable: String?) {
        switch channel {
        case .stable:
            // GitHub's latest release is never a prerelease.
            return (try await usable(get(api.appending(path: "releases/latest")), on: channel, newerThan: current), nil)
        case .rc:
            // The tags are all there is in one answer; a page of releases may hold none of RC.
            let versions = try await get(api.appending(path: "git/matching-refs/tags/v")).array.map { String($0["ref"].str.dropFirst("refs/tags/v".count)) }
            for version in candidates(versions, newerThan: current) {
                // A tag has no release while it is being built, or when that failed.
                guard let rel = try await getIfThere(api.appending(path: "releases/tags/v\(version)")), installable(rel) else { continue }
                if let found = try await usable(rel, on: channel, newerThan: current) { return (found, nil) }
            }
            guard versions.contains(where: { Channel.stable.carries($0) && isNewer($0, than: current) }) else { return (nil, nil) }
            let stable = try await getIfThere(api.appending(path: "releases/latest")).map(version(of:))
            return (nil, stable.flatMap { isNewer($0, than: current) ? $0 : nil })
        }
    }

    /// The candidates to look at, newest first: two at most, so a check stays at four requests and
    /// a check every five minutes inside GitHub's limit.
    nonisolated static func candidates(_ versions: [String], newerThan current: String) -> [String] {
        Array(versions.filter { Channel.rc.carries($0) && isNewer($0, than: current) }.sorted { isNewer($0, than: $1) }.prefix(2))
    }

    /// `rel` to install, when it is of `channel`, newer than `current` and runs on this macOS.
    private nonisolated static func usable(_ rel: JSON, on channel: Channel, newerThan current: String) async throws -> Release? {
        let fits = { (version: String) in channel.carries(version) && isNewer(version, than: current) }
        guard fits(version(of: rel)), let release = try await manifest(of: rel) else { return nil }
        return fits(release.version) && systemAllows(release.minimumSystemVersion) ? release : nil
    }

    /// The list of a release's files for every platform (.github/scripts/release_files.py).
    nonisolated static let manifestName = "Janus-Update-manifest.json"

    /// Whether a release can be installed: published (not a draft), with the list of its files.
    nonisolated static func installable(_ rel: JSON) -> Bool {
        !rel["draft"].truthy && rel["assets"].array.contains { $0["name"].str == manifestName }
    }

    /// A release's version: its tag without the leading `v`.
    nonisolated static func version(of release: JSON) -> String {
        let tag = release["tag_name"].str
        return tag.hasPrefix("v") ? String(tag.dropFirst()) : tag
    }

    private nonisolated static func get(_ url: URL) async throws -> JSON {
        guard let there = try await getIfThere(url) else { throw UpdateError(L.text("GitHub 返回 \(404)")) }
        return there
    }

    /// GitHub's answer; nil when it has nothing there.
    private nonisolated static func getIfThere(_ url: URL) async throws -> JSON? {
        var req = URLRequest(url: url)
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.timeoutInterval = 20
        let (data, resp) = try await URLSession.shared.data(for: req)
        let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
        if status == 404 { return nil }
        guard status == 200 else { throw UpdateError(L.text("GitHub 返回 \(status)")) }
        return try JSON.parse(data)
    }

    /// The Mac's part of the release's list, read into a `Release`; nil when there is none. The list is away for a moment while
    /// another platform's part is added to it, so that is no failure.
    private nonisolated static func manifest(of rel: JSON) async throws -> Release? {
        var assets: [String: URL] = [:]
        for a in rel["assets"].array { if let u = URL(string: a["browser_download_url"].str) { assets[a["name"].str] = u } }
        guard let manifestURL = assets[manifestName] else { return nil }
        var mreq = URLRequest(url: manifestURL)
        mreq.timeoutInterval = 30
        let (mdata, mresp) = try await URLSession.shared.data(for: mreq)
        let status = (mresp as? HTTPURLResponse)?.statusCode ?? 0
        if status == 404 { return nil }
        guard status == 200 else { throw UpdateError(L.text("GitHub 返回 \(status)")) }
        // The other platforms' parts, ones this version has not heard of too, are none of its business.
        guard let mine = try JSON.parse(mdata)["platforms"]["mac"]["manifest"].string else { return nil }
        return try release(from: JSON.parse(Data(mine.utf8)), assets: assets, notes: rel["body"].str, page: URL(string: rel["html_url"].str))
    }

    nonisolated static func release(from m: JSON, assets: [String: URL], notes: String, page: URL?) throws -> Release {
        let parts = m["files"].array.filter { ["app", "node"].contains($0["kind"].str) }.map { p in
            Part(name: p["kind"].str, file: p["name"].str, sha256: p["sha256"].str.lowercased(), size: p["size"].int ?? 0, content: p["content"].str, url: assets[p["name"].str])
        }
        guard m["version"].truthy, parts.contains(where: { $0.name == "app" }), parts.allSatisfy({ $0.url != nil && $0.sha256.count == 64 }) else {
            throw UpdateError(L.text("发布里的更新清单不完整"))
        }
        return Release(version: m["version"].str, parts: parts, minimumSystemVersion: m["minimumSystemVersion"].string ?? "15.0", notes: notes, page: page)
    }

    /// Dotted versions compared number by number: 2026.11.01.2 is newer than 2026.11.01. A
    /// release candidate comes before its version: 2026.11.27-rc.1 < 2026.11.27-rc.2 < 2026.11.27.
    nonisolated static func isNewer(_ a: String, than b: String) -> Bool {
        let (ba, ra) = split(a), (bb, rb) = split(b)
        if let order = compare(ba, bb) { return order }
        switch (ra, rb) {
        case (nil, nil): return false
        case (nil, _): return true
        case (_, nil): return false
        case let (x?, y?): return compare(x, y) ?? false
        }
    }

    /// Whether `version` is a release candidate.
    package nonisolated static func isCandidate(_ version: String) -> Bool { split(version).1 != nil }

    /// A version as the app writes it: a release candidate says it is one.
    package nonisolated static func label(_ version: String) -> String {
        isCandidate(version) ? L.text("\(version) 测试版") : version
    }

    /// A version's numbers, and its candidate's numbers (`rc.2` → [2]) if it is one.
    private nonisolated static func split(_ v: String) -> ([Int], [Int]?) {
        let numbers = { (s: Substring) in s.split(separator: ".").map { Int($0) ?? 0 } }
        guard let dash = v.firstIndex(of: "-") else { return (numbers(v[...]), nil) }
        return (numbers(v[..<dash]), numbers(v[v.index(after: dash)...].drop { !$0.isNumber }))
    }

    /// Number by number, missing ones as 0; nil when equal.
    private nonisolated static func compare(_ a: [Int], _ b: [Int]) -> Bool? {
        for i in 0..<max(a.count, b.count) {
            let x = i < a.count ? a[i] : 0, y = i < b.count ? b[i] : 0
            if x != y { return x > y }
        }
        return nil
    }

    nonisolated static func systemAllows(_ minimum: String) -> Bool {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return !isNewer(minimum, than: "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)")
    }

    /// The parts to download: always the app; Node.js only when it is not the one installed.
    nonisolated static func plan(_ r: Release, installedNode: String?) -> [Part] {
        r.parts.filter { $0.name != "node" || installedNode == nil || $0.content != installedNode }
    }

    // MARK: Installing

    /// Download, check and put together the latest release. It then waits to be swapped in: by the
    /// person, or, with automatic updates on, once nothing is at work.
    package func download() async {
        guard !state.isWorking, state != .ready else { return }
        await run { [weak self] in await self?.bring() }
    }

    private func bring() async {
        guard let new = await prepare(), !Task.isCancelled else { return }
        staged = new
        state = .ready
        if automatic { swapInWhenQuiet() }
    }

    /// Do again what failed.
    package func retry() async {
        guard case .failed(let step, _) = state else { return }
        switch step {
        case .check: await check()
        case .install: await download()
        }
    }

    /// The staged version, swapped in now: the person asked for it.
    package func installStaged() {
        guard state == .ready, let new = staged else { return }
        swapIn(new)
    }

    /// News of some run from the server's global stream (`AppStore.followEvents`): a staged
    /// version waiting for quiet starts its quiet window again, or looks again if it found work.
    package func runNews() {
        newsCount += 1
        news?.yield()
    }

    /// Something else may have ended (the steward's work, a project cloned): a staged version that
    /// found work asks again. The quiet window is not started over, so the steward's own small
    /// steps, minute after minute, never hold an update off for good. Each check asks this too
    /// (`check`), for what ends without a word.
    package func lookAgain() { news?.yield() }

    /// Swap in the staged version once the runs are quiet (`waitForQuiet`), led by the global
    /// stream's news rather than a clock. Turning automatic updates off stops waiting; the version
    /// stays staged.
    private func swapInWhenQuiet() {
        waiting?.cancel()
        let (stream, ear) = AsyncStream.makeStream(of: Void.self, bufferingPolicy: .bufferingNewest(1))
        news = ear
        waiting = Task { [weak self] in
            var next = stream.makeAsyncIterator()
            let quiet = await Self.waitForQuiet(
                window: { [weak self] in
                    let before = self?.newsCount
                    try? await Task.sleep(nanoseconds: Self.quietWindow * 1_000_000_000)
                    return self?.newsCount != before
                },
                busy: { [weak self] in await self?.isBusy() ?? true },
                nextNews: { _ = await next.next() })
            guard quiet, let self, self.automatic, self.state == .ready, let new = self.staged, !Task.isCancelled else { return }
            self.swapIn(new)
        }
    }

    /// Wait for a window without news of any run (`window` waits one and says whether news came),
    /// then ask the server whether anything is at work (`busy`); while something is, wait for the
    /// next news (`nextNews`) and start again. True once quiet; false when cancelled.
    nonisolated static func waitForQuiet(window: () async -> Bool, busy: () async -> Bool, nextNews: () async -> Void) async -> Bool {
        while !Task.isCancelled {
            while await window() { if Task.isCancelled { return false } }
            if Task.isCancelled { return false }
            if await !busy() { return true }
            await nextNews()
        }
        return false
    }

    private func swapIn(_ new: URL) {
        state = .relaunching
        if let replace = app.replace { return replace(new) }
        do {
            try relaunch(into: new)
        } catch {
            state = .failed(.install, .of(error))
        }
    }

    /// The latest release downloaded (only the parts that changed), put together and checked as
    /// signed code; `nil` (with the reason in `state`) when it cannot be installed.
    private func prepare() async -> URL? {
        guard let r = latest else { return nil }
        let bundle = app.bundle
        let byHand: [Problem.Action] = r.page.map { [.init(label: L.text("打开发布页"), target: .link($0))] } ?? []
        if bundle.path.contains("/AppTranslocation/") {
            state = .failed(.install, Problem(title: L.text("Janus 正从隔离位置运行，不能自动更新"),
                                              fix: L.text("先把 Janus 拖到「应用程序」文件夹，再从那里打开。"), owner: .user))
            return nil
        }
        let parent = bundle.deletingLastPathComponent()
        guard FileManager.default.isWritableFile(atPath: parent.path) else {
            state = .failed(.install, Problem(title: L.text("没有写入 \(parent.path) 的权限，替换不了 Janus.app"),
                                              fix: L.text("在浏览器中打开发布页，下载 DMG 手动装。"),
                                              actions: byHand, owner: .user))
            return nil
        }
        let stage = home.updates.appendingPathComponent(r.version)
        do {
            Self.clearStaged(home.updates)
            try FileManager.default.createDirectory(at: stage, withIntermediateDirectories: true)
            var parts = Self.plan(r, installedNode: installedNode)
            var progress = Download(parts: parts.map(\.size))
            try now(.downloading(progress))
            for i in parts.indices { try await fetch(parts, i, into: stage) }
            try now(.verifying)
            var new = try await Self.assemble(r, parts: parts, stage: stage, current: bundle)
            if (try? await Self.verify(new, like: bundle, version: r.version)) == nil, !parts.contains(where: { $0.name == "node" }),
               let node = r.parts.first(where: { $0.name == "node" }) {
                // The reused Node.js does not match the new signature: take the release's.
                parts.append(node)
                progress = Download(parts: parts.map(\.size))
                progress.received(0, of: parts.count - 1)
                try now(.downloading(progress))
                try await fetch(parts, parts.count - 1, into: stage)
                try now(.verifying)
                new = try await Self.assemble(r, parts: parts, stage: stage, current: bundle)
            }
            try await Self.verify(new, like: bundle, version: r.version)
            return new
        } catch where Task.isCancelled {
            return nil
        } catch let refused as UpdateError {
            state = .failed(.install, Problem(title: refused.message, fix: L.text("再试一次。一直不行的话，在浏览器中打开发布页，下载 DMG 手动装。"),
                                              actions: byHand, detail: refused.message))
            return nil
        } catch {
            state = .failed(.install, .of(error))
            return nil
        }
    }

    /// Part `index` of `parts` into `stage`, checked against its SHA-256.
    private func fetch(_ parts: [Part], _ index: Int, into stage: URL) async throws {
        let p = parts[index]
        guard let url = p.url else { throw UpdateError(L.text("缺少 \(p.file) 的下载地址")) }
        var req = URLRequest(url: url)
        req.timeoutInterval = 120
        let watch = DownloadWatch(size: p.size) { [weak self] bytes in
            Task { @MainActor in self?.received(bytes, of: index) }
        }
        let (tmp, resp) = try await URLSession.shared.download(for: req, delegate: watch)
        guard (resp as? HTTPURLResponse)?.statusCode == 200 else { throw UpdateError(L.text("下载 \(p.file) 失败")) }
        received(p.size, of: index)
        let dest = stage.appendingPathComponent(p.file)
        try? FileManager.default.removeItem(at: dest)
        try FileManager.default.moveItem(at: tmp, to: dest)
        let got = try await Task.detached { try Self.sha256(dest) }.value
        guard got == p.sha256 else { throw UpdateError(L.text("下载到的文件不完整，或者和发布的不一样，没有装上")) }
    }

    private func received(_ bytes: Int, of index: Int) {
        guard case .downloading(var progress) = state else { return }
        progress.received(bytes, of: index)
        if case .downloading(progress) = state { return }
        state = .downloading(progress)
    }

    /// Unpack the app part, then Node.js: the downloaded part, or a copy of the installed one.
    nonisolated static func assemble(_ r: Release, parts: [Part], stage: URL, current: URL) async throws -> URL {
        try await Task.detached {
            let app = stage.appendingPathComponent("Janus.app")
            try? FileManager.default.removeItem(at: app)
            guard let appPart = parts.first(where: { $0.name == "app" }) else { throw UpdateError(L.text("缺少应用部分")) }
            try run("/usr/bin/tar", ["-xzf", stage.appendingPathComponent(appPart.file).path, "-C", stage.path])
            let res = app.appendingPathComponent("Contents/Resources")
            if let node = parts.first(where: { $0.name == "node" }) {
                try run("/usr/bin/tar", ["-xzf", stage.appendingPathComponent(node.file).path, "-C", res.path])
            } else {
                // A clone on APFS: instant, and no extra disk space.
                try run("/bin/cp", ["-cpR", current.appendingPathComponent("Contents/Resources/node").path, res.path + "/"])
            }
            _ = try? run("/usr/bin/xattr", ["-dr", "com.apple.quarantine", app.path])
            return app
        }.value
    }

    /// Valid signed code of the expected version; signed by the running app's identity when it has
    /// a stable one (an ad-hoc signature's requirement is its own hash, which no update can meet).
    nonisolated static func verify(_ app: URL, like current: URL, version: String) async throws {
        try await Task.detached {
            var code: SecStaticCode?
            guard SecStaticCodeCreateWithPath(app as CFURL, [], &code) == errSecSuccess, let code else { throw UpdateError(L.text("读不到新版本的签名")) }
            let flags = SecCSFlags(rawValue: kSecCSCheckAllArchitectures | kSecCSStrictValidate | kSecCSCheckNestedCode)
            let status = SecStaticCodeCheckValidity(code, flags, stableRequirement(current))
            guard status == errSecSuccess else {
                throw UpdateError(status == errSecCSReqFailed ? L.text("新版本的签名者与当前的 Janus 不同，已拒绝安装") : L.text("新版本的签名无效（\(status)）"))
            }
            let info = NSDictionary(contentsOf: app.appendingPathComponent("Contents/Info.plist"))
            guard info?["CFBundleShortVersionString"] as? String == version else { throw UpdateError(L.text("新版本的版本号与发布不符")) }
        }.value
    }

    nonisolated static func stableRequirement(_ app: URL) -> SecRequirement? {
        guard let (req, text) = CodeSigning.designatedRequirement(app) else { return nil }
        return text.contains("cdhash") ? nil : req
    }

    /// Hand over to a script that waits for this process to end, moves the old bundle to
    /// `cache/updates/previous/` (kept for going back by hand), moves the new one in and opens it.
    /// When the new one cannot be moved in, the old one goes back in its place; when even that
    /// fails, the old one opens from `previous/`.
    private func relaunch(into new: URL) throws {
        let dir = home.updates
        let script = dir.appendingPathComponent("install.sh")
        try Self.installScript.write(to: script, atomically: true, encoding: .utf8)
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/sh")
        p.arguments = [script.path, String(getpid()), app.bundle.path, new.path,
                       dir.appendingPathComponent("previous/Janus.app").path,
                       home.updateLog.path]
        p.standardInput = FileHandle.nullDevice
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try p.run()
        quitting = true
        onQuit?()
        NSApp.terminate(nil)
        // A modal panel can hold termination; the installer only needs this process to end.
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { exit(0) }
    }

    nonisolated static let installScript = """
    #!/bin/sh
    # Janus in-app update: wait for the app to quit, swap the bundle, open the new one.
    pid="$1"; cur="$2"; new="$3"; prev="$4"; log="$5"
    mkdir -p "$(dirname "$log")"
    exec >>"$log" 2>&1
    echo "$(date '+%F %T') update: $new -> $cur"
    i=0
    while kill -0 "$pid" 2>/dev/null; do
      sleep 0.2; i=$((i + 1))
      [ "$i" -gt 900 ] && { echo "Janus did not quit; update not installed"; exit 1; }
    done
    rm -rf "$prev"; mkdir -p "$(dirname "$prev")"
    if mv "$cur" "$prev"; then
      if mv "$new" "$cur"; then
        echo "installed"
      else
        # A move across volumes copies: a failed one can leave part of the new bundle behind,
        # and moving the old one back onto it would nest it inside.
        echo "could not move the new version in; restoring"
        rm -rf "$cur"
        if mv "$prev" "$cur"; then echo "restored"; else echo "could not restore; the previous version is at $prev"; fi
      fi
    else
      echo "could not move $cur aside"
    fi
    if [ -d "$cur" ]; then open "$cur"; else open "$prev"; fi
    """

    // MARK: Helpers

    nonisolated static func sha256(_ url: URL) throws -> String {
        let h = try FileHandle(forReadingFrom: url)
        defer { try? h.close() }
        var hasher = SHA256()
        while let chunk = try h.read(upToCount: 1 << 20), !chunk.isEmpty { hasher.update(data: chunk) }
        return hasher.finalize().map { String(format: "%02x", $0) }.joined()
    }

    @discardableResult
    nonisolated static func run(_ cmd: String, _ args: [String]) throws -> String {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: cmd)
        p.arguments = args
        let err = Pipe()
        p.standardError = err
        p.standardOutput = FileHandle.nullDevice
        try p.run()
        let msg = err.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        guard p.terminationStatus == 0 else {
            throw UpdateError(L.text("\((cmd as NSString).lastPathComponent) 失败：\(String(decoding: msg, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines))"))
        }
        return ""
    }
}

struct UpdateError: LocalizedError {
    let message: String
    init(_ m: String) { message = m }
    var errorDescription: String? { message }
}
