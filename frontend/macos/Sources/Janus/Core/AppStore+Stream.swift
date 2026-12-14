import Foundation

/// The server's global stream and what it reads again: the lists, the inbox and the rest once
/// news comes, and everything written in the person's language or time zone when those change.
extension AppStore {
    /// Follows every run through the server's global stream (`GET /api/stream`) instead of polling:
    /// news of any run reads the inbox again (the server brings only that run up to date), and the
    /// lists are read again when a run is created, changes status or a chat gets its title. When
    /// the stream opens, lags or ends, everything is read once; then it reconnects. The inbox asks
    /// again when the next entry put off comes back (`InboxModel.refresh`).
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
                            self.problems.filter { $0.title == Problem.unreachable("").title }.forEach { self.dismissProblem($0.id) }
                            await self.sendLanguage()
                            await self.loadTimeZone()
                            await self.readAll()
                        case .lagged: await self.readAll()
                        case .named("run", let c):
                            Updater.shared.runNews()
                            self.note(lists: true)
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
                        case .named("devices", _): if self.phoneAccess != nil { _ = await self.loadDevices() }
                        case .named("steward", _): if self.steward != nil { await self.loadSteward() }
                        case .named("timeZone", _): await self.timeZoneChanged()
                        case .named("event", let n):
                            Updater.shared.runNews()
                            // A page an agent just published opens in the browser.
                            if EventKind(wire: n["type"].str) == .artifactPublished, let version = n["version"].int {
                                await self.openArtifact(run: n["run"].str, owner: Owner(n["owner"].str), artifact: n["artifact"].str, version: version)
                            }
                            self.note(lists: Self.listChanges(EventKind(wire: n["type"].str), run: n["run"].str, store: self))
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

    /// Whether an event changes what the lists show: a run they do not have yet, or a chat's first
    /// message (its title), which goes again when the person takes it back. Status changes come as
    /// their own notices.
    static func listChanges(_ type: EventKind, run: String, store: AppStore) -> Bool {
        if type == .runCreated { return true }
        if type == .userMessage, let chat = store.chats.first(where: { $0["id"].str == run }) { return chat["goal"].str.isEmpty }
        if type == .messageRetracted, let chat = store.chats.first(where: { $0["id"].str == run }) { return !chat["goal"].str.isEmpty }
        return !store.attention.contains { $0["id"].str == run } && !store.chats.contains { $0["id"].str == run } && !store.runs.contains { $0["id"].str == run }
            && !store.loops.contains { $0["solo"].str == run }
    }

    /// Tell the service the language the app is used in (`PUT /api/language`): what it tells agents
    /// in the runs created from now on is in this language. Sent whenever the stream opens (the
    /// service may have restarted or be new) and when the person picks another language.
    // @project-doc docs/domains/20261031-goal_mode.md#prompt_language
    func sendLanguage() async {
        _ = try? await api.put("/api/language", ["language": .string(L.serverLanguage)])
    }

    /// The interface language changed: tell the server, and read again what it writes in that
    /// language (the setup, the lists, the inbox, the Loops and the team memory shown).
    /// A language chosen where it is offered outside Settings (the guide's switch).
    func chooseLanguage(_ language: AppLanguage) async {
        LanguageSettings.shared.selection = language
        await languageChanged()
    }

    func languageChanged() async {
        await sendLanguage()
        await loadSetup()
        await readAll()
        for team in memories.keys { await loadMemories(team) }
        for run in consolidationChanges.keys { await loadConsolidationChanges(run) }
    }

    /// Read the time zone Janus keeps time in and make it the app's own (`NSTimeZone.default`), so
    /// the dates the app writes itself are in that zone too, like the ones the server writes.
    /// `DateFormatter` and `Calendar.current` follow it; `TimeZone.current` and `Date.FormatStyle`
    /// stay on the system's, so the app reads `NSTimeZone.default` instead of them.
    // @project-doc docs/architecture/20261031-frontend.md#ui_time_zone
    func loadTimeZone() async {
        guard let j = try? await api.get("/api/time-zone") else { return }
        timeZone = j
        if let zone = TimeZone(identifier: j["using"].str) { NSTimeZone.default = zone }
    }

    /// Choose the zone (`""` follows the system). Whether the server took it; the stream's
    /// `timeZone` notice then reads everything again in it.
    @discardableResult
    func setTimeZone(_ zone: String) async -> Bool {
        do {
            _ = try await api.put("/api/time-zone", ["zone": .string(zone)])
            return true
        } catch {
            fail(error, context: L.text("改时区失败"))
            return false
        }
    }

    /// The zone changed (here or from another client): read again what has times in it.
    private func timeZoneChanged() async {
        await loadTimeZone()
        await readAll()
        for team in memories.keys { await loadMemories(team) }
    }

    private func readAll() async {
        await loadLoops()
        await loadRuns()
        await inbox.refresh(self)
        if steward != nil { await loadSteward() }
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
