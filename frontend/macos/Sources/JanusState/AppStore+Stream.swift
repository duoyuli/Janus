import Foundation
import JanusBase
import JanusWire

/// The server's global stream and what it reads again: the lists, the inbox and the rest once
/// news comes, and everything written in the person's language or time zone when those change.
extension AppStore {
    /// Follows every run through the server's global stream (`GET /api/stream`) instead of polling:
    /// each notice goes to the root's own reads (`heard`), then to every store registered with
    /// `listen`, each of which reads again what it shows of what changed, at its own pace: no
    /// notice waits for what the ones before it had read. When the stream opens
    /// or lags, everything is read once (`readAll`); when it ends, it reconnects. The inbox asks again
    /// when the next entry put off comes back (`InboxModel.refresh`).
    // @project-doc docs/architecture/20261031-frontend.md#server_sync
    package func followEvents() {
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
                            // A read that failed only because the service was gone is done again
                            // now; what the person asked for then was not done, and stays said.
                            self.problems.filter { $0.kind == .unreachable && self.raised[$0.id]?.read != nil }.forEach { self.drop($0.id) }
                            await self.sendLanguage()
                            // The open run's page waiting to read again goes now.
                            self.run?.serviceBack()
                            await self.readAll()
                        case .lagged: await self.readAll()
                        case .named(let name, let content):
                            guard let notice = StreamNotice(name, content) else { break }
                            await self.heard(notice)
                            self.tell(notice)
                        default: break
                        }
                    }
                } catch {}
                // The stream ended (the server restarted, or is gone for a moment): try again, and
                // read everything once it is open. Reading before that would only wait for a server
                // that does not answer, and keep the app from noticing it is back.
                if self?.serviceLostAt == nil { self?.serviceLostAt = Date() }
                try? await Task.sleep(nanoseconds: 2_000_000_000)
            }
        }
    }

    /// What the root reads again on notice `notice`: the lists, the open run, the setup objects,
    /// the inbox, the time zone; a page an agent just published opens in the browser.
    private func heard(_ notice: StreamNotice) async {
        switch notice {
        case .run(let id, _):
            services.updater.runNews()
            note { $0.lists = true }
            // The open run's page reads its view again: it may have left the server's memory with
            // no event of its own.
            for r in [run, run?.work].compactMap({ $0 }) where r.id == id { r.relisted() }
        // Read again if it has shown.
        case .library: libraryChanges += 1
        // Its check may be the first step of 「开始使用 Janus」 done.
        case .agent(let id):
            note { $0.agents.insert(id); $0.sidebar = true }
            projectHubMayHaveChanged()
        // Whether Loops work, said in the sidebar, hangs on 项目主控.
        case .employees:
            note { ($0.setup, $0.sidebar) = (true, true) }
            projectHubMayHaveChanged()
        case .presets: note { $0.setup = true }
        case .projects: note { ($0.setup, $0.lists) = (true, true) }
        case .runtimes: if runtimes != .null { await loadRuntimes(quiet: true) }
        case .inbox: note { $0.sidebar = true }
        case .timeZone: await readAll()
        case .event(let n):
            services.updater.runNews()
            // A page an agent just published opens in the browser; one Janus lists the unresolved
            // on comes without a version, and does not.
            if EventKind(wire: n["type"].str) == .artifactPublished, n["version"].int != nil {
                await openPublished(run: n["run"].str, owner: Owner(n["owner"].str), artifact: n["artifact"].str)
            }
            // A record's own line changes with a `run` notice; who waits or is at work, with any.
            note { $0.sidebar = true }
        // What the features' stores read again.
        case .loop, .memory: break
        case .steward: services.updater.lookAgain()
        }
    }

    /// Whether Loops work hangs on 项目主控 and its Agent, which is no event of theirs: a Loop's session on
    /// screen, which says so under its composer, is read again.
    private func projectHubMayHaveChanged() {
        if let run, run.isLoop { run.relisted() }
    }

    /// Tell the service the language the app is used in (`PUT /api/language`): what it tells agents
    /// in the runs created from now on is in this language. Sent whenever the stream opens (the
    /// service may have restarted or be new) and when the person picks another language.
    func sendLanguage() async {
        // Not said when it fails: the stream sends it again as soon as it opens, which is also
        // when the service is back.
        _ = try? await api.put("/api/language", ["language": .string(L.serverLanguage)])
    }

    /// A language chosen where it is offered outside Settings (the guide's switch).
    package func chooseLanguage(_ language: AppLanguage) async {
        LanguageSettings.shared.selection = language
        await languageChanged()
    }

    /// The interface language changed: tell the server, and read again all it wrote in the one before:
    /// what the stream keeps up to date (`readAll`), what is read once at the start, and the open run. A view
    /// that reads for itself has `L.serverLanguage` in its task's id: it may be on screen under Settings or the guide.
    package func languageChanged() async {
        run?.refreshLocalizedState()
        await sendLanguage()
        await loadMeta()
        await readAll()
    }

    /// Read the time zone Janus keeps time in and make it the app's own (`NSTimeZone.default`), so
    /// the dates the app writes itself are in that zone too, like the ones the server writes.
    /// `DateFormatter` and `Calendar.current` follow it; `TimeZone.current` and `Date.FormatStyle`
    /// stay on the system's, so the app reads `NSTimeZone.default` instead of them.
    package func loadTimeZone() async {
        guard await refresh(self, \.timeZone, "/api/time-zone", context: L.text("读取时区失败"), { $0 }) else { return }
        if let zone = TimeZone(identifier: timeZone?["using"].str ?? "") { NSTimeZone.default = zone }
    }

    /// Choose the zone (`""` follows the system). Whether the server took it; the stream's
    /// `timeZone` notice then reads everything again in it.
    @discardableResult
    package func setTimeZone(_ zone: String) async -> Bool {
        await mutate(.put, "/api/time-zone", ["zone": .string(zone)], failed: L.text("改时区失败")) != nil
    }

    /// Read again everything the global stream keeps up to date: what changed while it was away or
    /// lagged (its notices are gone), or what the server writes in another language or time zone.
    /// What only shows once its page has, only once it has.
    func readAll() async {
        // First: the app writes its own times in it.
        await loadTimeZone()
        await loadSetup()
        await loadRuns()
        await inbox.refresh(self)
        // A `runtimes` notice sent while the stream was away is gone: what the settings page
        // shows is read again, or a version installed just after a restart stays unseen.
        if runtimes != .null { await loadRuntimes(quiet: true) }
        await tellReadAll()
    }

    /// Gather what a notice changed for one read a moment later. Only one such read runs at a time:
    /// what comes meanwhile waits for the next, so the notices of many changes at once (a team of
    /// digital employees saved, one by one) neither hold up the stream nor read the same again each.
    private func note(_ add: (inout News) -> Void) {
        add(&news)
        guard batch == nil else { return }
        batch = Task { [weak self] in
            while let gathered = self?.news, gathered != News() {
                try? await Task.sleep(nanoseconds: 300_000_000)
                // Closed meanwhile (`close`): nothing more is read.
                guard let self, !Task.isCancelled else { return }
                let news = self.news
                self.news = News()
                await self.read(news)
            }
            if !Task.isCancelled { self?.batch = nil }
        }
    }

    private func read(_ news: News) async {
        if news.setup || !news.agents.isEmpty { await loadSetup(changed: news.agents) }
        guard news.sidebar || news.lists else { return }
        await loadSidebar(told: news.lists)
        await inbox.refresh(self)
    }
}

/// What the global stream said changed since the last read, gathered for one read of each.
struct News: Equatable {
    /// The setup objects: a digital employee, a project or a preset.
    var setup = false
    /// The agents that moved on (`AppStore.loadSetup(changed:)`).
    var agents: Set<String> = []
    /// Who waits or is at work, in the sidebar and the inbox.
    var sidebar = false
    /// A record's own line, so the pages that list records read again too.
    var lists = false
}
