import Foundation
import JanusBase
import JanusWire

/// The server's global stream and what it reads again: the lists, the inbox and the rest once
/// news comes, and everything written in the person's language or time zone when those change.
extension AppStore {
    /// Follows every run through the server's global stream (`GET /api/stream`) instead of polling:
    /// news of any run reads the inbox again (the server brings only that run up to date), and the
    /// lists are read again when the server says they changed (`run`: a record made, deleted, given
    /// another status or title, or out of the server's memory), and so is the open run's view.
    /// When the stream opens, lags or ends, everything is read once; then it reconnects. The inbox
    /// asks again when the next entry put off comes back (`InboxModel.refresh`).
    // @project-doc docs/architecture/20261031-frontend.md#server_sync
    func followEvents() {
        polls["events"]?.cancel()
        polls["events"] = Task { [weak self] in
            while !Task.isCancelled {
                guard let stream = self?.api.streamAll() else { return }
                do {
                    for try await item in stream {
                        guard let self else { return }
                        switch item {
                        case .named("ready", _):
                            self.serviceLostAt = nil
                            // What failed only because the service was gone is past.
                            self.problems.filter { $0.kind == .unreachable }.forEach { self.dismissProblem($0.id) }
                            await self.sendLanguage()
                            await self.loadTimeZone()
                            // The open run's page waiting to read again goes now.
                            self.run?.serviceBack()
                            await self.readAll()
                        case .lagged: await self.readAll()
                        case .named("run", let c):
                            services.updater.runNews()
                            self.note(lists: true)
                            // The open run's page reads its view again: it may have left the
                            // server's memory with no event of its own.
                            if let r = self.run, r.id == c["run"].str { r.relisted() }
                            // A run a Loop dispatched changed: that Loop's counts and list did too.
                            if let loop = c["loop"].string, !loop.isEmpty { await self.loadLoops() }
                        case .named("loop", _): await self.loadLoops()
                        // A team memory changed: read it again if its page has shown.
                        case .named("memory", let c):
                            if self.memories[c["team"].str] != nil { await self.loadMemories(c["team"].str) }
                            for run in self.consolidationChanges.keys { await self.loadConsolidationChanges(run) }
                        // The library moved on by itself (a skill an agent saved, a server prepared,
                        // the sources checked): read it again if it has shown.
                        case .named("library", _):
                            self.libraryChanges += 1
                            if self.library != nil { await self.loadLibrary() }
                        case .named("agents", let c): await self.agentChanged(c["agent"].str)
                        // A digital employee changed elsewhere (another client, the `janus` command).
                        case .named("employees", _): await self.loadSetup()
                        // A team was saved or deleted elsewhere (another client, the API).
                        case .named("teams", _): await self.loadSetup()
                        case .named("runtimes", _): if self.runtimes != .null { await self.loadRuntimes(quiet: true) }
                        // Another client put an inbox entry off, brought it back or ignored it.
                        case .named("inbox", _): await self.inbox.refresh(self)
                        case .named("devices", _): if self.phoneAccess.asked { await self.loadDevices() }
                        case .named("steward", _): if self.stewardRead.asked { await self.loadSteward() }
                        case .named("timeZone", _): await self.timeZoneChanged()
                        case .named("event", let n):
                            services.updater.runNews()
                            // A page an agent just published opens in the browser.
                            if EventKind(wire: n["type"].str) == .artifactPublished, let version = n["version"].int {
                                await self.openArtifact(run: n["run"].str, owner: Owner(n["owner"].str), artifact: n["artifact"].str, version: version)
                            }
                            // What the lists show changes with a `run` notice of its own.
                            self.note(lists: false)
                        default: break
                        }
                    }
                } catch {}
                // The stream ended (the server restarted, or is gone for a moment): read once, retry.
                if self?.serviceLostAt == nil { self?.serviceLostAt = Date() }
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                if Task.isCancelled { return }
                await self?.readAll()
            }
        }
    }

    /// Tell the service the language the app is used in (`PUT /api/language`): what it tells agents
    /// in the runs created from now on is in this language. Sent whenever the stream opens (the
    /// service may have restarted or be new) and when the person picks another language.
    // @project-doc docs/domains/20261031-goal_mode.md#prompt_language
    func sendLanguage() async {
        // Not said when it fails: the stream sends it again as soon as it opens, which is also
        // when the service is back.
        _ = try? await api.put("/api/language", ["language": .string(L.serverLanguage)])
    }

    /// A language chosen where it is offered outside Settings (the guide's switch).
    func chooseLanguage(_ language: AppLanguage) async {
        LanguageSettings.shared.selection = language
        await languageChanged()
    }

    /// The interface language changed: tell the server, and read again what it writes in that
    /// language (`readAll`).
    func languageChanged() async {
        await sendLanguage()
        await readAll()
    }

    /// Read the time zone Janus keeps time in and make it the app's own (`NSTimeZone.default`), so
    /// the dates the app writes itself are in that zone too, like the ones the server writes.
    /// `DateFormatter` and `Calendar.current` follow it; `TimeZone.current` and `Date.FormatStyle`
    /// stay on the system's, so the app reads `NSTimeZone.default` instead of them.
    // @project-doc docs/architecture/20261031-frontend.md#ui_time_zone
    func loadTimeZone() async {
        guard await refresh(\.timeZone, "/api/time-zone", context: L.text("读取时区失败"), { $0 }) else { return }
        if let zone = TimeZone(identifier: timeZone?["using"].str ?? "") { NSTimeZone.default = zone }
    }

    /// Choose the zone (`""` follows the system). Whether the server took it; the stream's
    /// `timeZone` notice then reads everything again in it.
    @discardableResult
    func setTimeZone(_ zone: String) async -> Bool {
        await mutate(.put, "/api/time-zone", ["zone": .string(zone)], failed: L.text("改时区失败")) != nil
    }

    /// The zone changed (here or from another client): read again what has times in it.
    private func timeZoneChanged() async {
        await loadTimeZone()
        await readAll()
    }

    /// Read again everything the global stream keeps up to date: what changed while it was away or
    /// lagged (its notices are gone), or what the server writes in another language or time zone.
    /// What only shows once its page has, only once it has.
    func readAll() async {
        await loadSetup()
        await loadLoops()
        await loadRuns()
        await inbox.refresh(self)
        if stewardRead.asked { await loadSteward() }
        if library != nil { await loadLibrary() }
        for team in memories.keys { await loadMemories(team) }
        for run in consolidationChanges.keys { await loadConsolidationChanges(run) }
        if phoneAccess.asked { await loadDevices() }
        // A `runtimes` notice sent while the stream was away is gone: what the settings page
        // shows is read again, or a version installed just after a restart stays unseen.
        if runtimes != .null { await loadRuntimes(quiet: true) }
    }

    private func note(lists: Bool) {
        listsChanged = listsChanged || lists
        guard batch == nil else { return }
        batch = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 300_000_000)
            guard let self else { return }
            let lists = self.listsChanged
            self.listsChanged = false
            self.batch = nil
            if lists { await self.loadRuns() }
            await self.inbox.refresh(self)
        }
    }
}
