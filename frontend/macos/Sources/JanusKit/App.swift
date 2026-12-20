import AppKit
import Observation
import SwiftUI

/// The app. The executable `Janus` (`Sources/Janus/main.swift`) only runs it, so the tests build
/// this library once instead of the whole app a second time for testing.
package struct JanusApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    package init() {
        // The window opens at every launch. AppKit's saved state ($TMPDIR/<bundle id>.savedState)
        // would restore what was open at the last quit: after quitting from the menu bar with the
        // window closed, or after any other process with the same bundle id (a test build) quit,
        // Janus would start with only its menu bar icon. The window's size and place come from its
        // frame autosave, not from this state.
        UserDefaults.standard.register(defaults: ["ApplePersistenceIgnoreState": true])
    }

    package var body: some Scene {
        Window("Janus", id: "main") {
            RootView(model: delegate.model)
                .environment(\.locale, L.locale)
                // Every digit the same width: columns of numbers line up, and a count or a timer
                // that ticks does not make its line shift.
                .monospacedDigit()
                .windowRoot(least: CGSize(width: 980, height: 640))
        }
        .defaultSize(width: 1320, height: 860)
        .commands { JanusCommands(model: delegate.model) }

        // Janus stays in the menu bar, next to the clock and battery; the Dock icon and the app's
        // menus show only while one of its windows is open (see `AppDelegate.followWindows`).
        // Settings are a panel over the main window (⌘,), not a window of their own.
        // Not while a test drives the app: each instance would add its own (`QuietWindows`).
        MenuBarExtra(isInserted: .constant(!QuietWindows.on)) {
            StatusMenu(model: delegate.model)
                .environment(\.locale, L.locale)
        } label: {
            MenuBarLabel(model: delegate.model)
        }
    }
}

/// The menu bar icon carries the number of things waiting on the person, so there is no need to
/// open the window to check on runs that are just working. The mark is the app icon's gate, drawn
/// as a template image so the menu bar tints it in either appearance.
struct MenuBarLabel: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        let n = model.store?.inbox.pending.count ?? 0
        HStack(spacing: 3) {
            Image(nsImage: MenuBarMark.image)
                .frame(width: 16, height: 16)
            if n > 0 { Text("\(n)") }
        }
        .accessibilityLabel(n > 0 ? L.text("Janus，\(n) 件待处理") : "Janus")
        // The label lives as long as the app, so it is where a notification click finds a way
        // to open the window.
        .onAppear {
            Notifier.shared.onOpen = { screen in
                openWindow(id: "main")
                QuietWindows.activate()
                model.store?.endTour()
                model.store?.open(screen)
            }
            Notifier.shared.shown = { model.store?.shownRun }
        }
    }
}

/// Janus's gate as a menu bar template image: an arch with a seam and two eyes, the same mark as
/// the app icon (frontend/macos/scripts/make-icon.swift).
enum MenuBarMark {
    static let image: NSImage = {
        let side: CGFloat = 18
        let img = NSImage(size: NSSize(width: side, height: side), flipped: true) { rect in
            let s = rect.width
            let cx = s / 2
            let w = s * 0.76, h = s * 0.82, r = w / 2
            let bottom = s * 0.92, top = bottom - h, spring = top + r
            let k: CGFloat = 0.5522847498
            let p = NSBezierPath()
            p.move(to: NSPoint(x: cx - r, y: bottom))
            p.line(to: NSPoint(x: cx - r, y: spring))
            p.curve(to: NSPoint(x: cx, y: top),
                    controlPoint1: NSPoint(x: cx - r, y: spring - r * k),
                    controlPoint2: NSPoint(x: cx - r * k, y: top))
            p.curve(to: NSPoint(x: cx + r, y: spring),
                    controlPoint1: NSPoint(x: cx + r * k, y: top),
                    controlPoint2: NSPoint(x: cx + r, y: spring - r * k))
            p.line(to: NSPoint(x: cx + r, y: bottom))
            p.close()
            let eyeR = s * 0.09 * 0.76
            let eyeY = top + h * 0.40
            for dx in [-1.0, 1.0] {
                p.append(NSBezierPath(ovalIn: NSRect(x: cx + CGFloat(dx) * s * 0.16 - eyeR, y: eyeY - eyeR, width: eyeR * 2, height: eyeR * 2)))
            }
            let seamW = s * 0.030
            p.append(NSBezierPath(rect: NSRect(x: cx - seamW / 2, y: top + h * 0.03, width: seamW, height: h * 0.94)))
            p.windingRule = .evenOdd
            NSColor.black.setFill()
            p.fill()
            return true
        }
        img.isTemplate = true
        return img
    }()
}

/// The menu under Janus's menu bar icon: the way back to the window, and what the Dock and the
/// app menu used to offer.
struct StatusMenu: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        let store = model.store
        let waiting = store?.inbox.pending.count ?? 0
        let active = store?.goalsAtWork.count ?? 0
        Button(waiting > 0 ? L.text("收件箱：\(waiting) 件待处理") : L.text("收件箱：没有待处理")) { show(); store?.open(.inbox) }.disabled(store == nil)
        Button(L.text("打开 Janus")) { show() }
        if active > 0 { Text(L.text("\(active) 个任务在干活")) }
        Divider()
        Button(L.text("新目标")) { show(); model.newGoal() }.disabled(store == nil)
        Button(L.text("新对话")) { show(); store?.open(.newChat) }.disabled(store == nil)
        Button(L.text("设置…")) { show(); store?.openSettings(store?.settingsTab ?? .general) }.disabled(store == nil)
        Button(L.text("检查更新…")) { show(); store?.openSettings(.updates); Task { await Updater.shared.check() } }
        Button(L.text("打开日志")) { model.openLogs() }
        Divider()
        Button(L.text("退出 Janus")) { NSApp.terminate(nil) }.keyboardShortcut("q")
    }

    private func show() {
        openWindow(id: "main")
        QuietWindows.activate()
    }
}

/// Every command in the window is also in the menu bar, with the standard shortcuts where one
/// exists. Commands that do not apply right now stay visible and disabled.
struct JanusCommands: Commands {
    let model: AppModel

    var body: some Commands {
        // While the demonstration shows, the window's commands wait: they would act on pages out of sight.
        let store = model.store?.tour == nil ? model.store : nil
        let run = store?.run
        let onRun = store?.screen?.record != nil && run != nil
        // A chat's or a Loop's page has no workbench, audit or member views, and nothing to pause or
        // stop as a goal run: a Loop is paused on its own page.
        let onGoal = onRun && run?.isChat != true && run?.isLoop != true
        CommandGroup(after: .appInfo) {
            Button(L.text("检查更新…")) {
                store?.openSettings(.updates)
                Task { await Updater.shared.check() }
            }.disabled(store == nil)
        }
        CommandGroup(replacing: .appSettings) {
            Button(L.text("设置…")) { store?.openSettings(store?.settingsTab ?? .general) }.keyboardShortcut(",").disabled(store == nil)
        }
        SidebarCommands()
        CommandGroup(replacing: .newItem) {
            Button(L.text("新目标")) { model.newGoal() }.keyboardShortcut("n").disabled(store == nil)
            Button(L.text("新对话")) { store?.open(.newChat) }.keyboardShortcut("n", modifiers: [.command, .option]).disabled(store == nil)
            Button(L.text("新建团队…")) { store?.editingTeam = AppStore.blankTeam }.keyboardShortcut("n", modifiers: [.command, .shift]).disabled(store == nil)
            Divider()
            Button(L.text("打开 Markdown 文件…")) { if let store { DocumentWindow.choose(store) } }.keyboardShortcut("o").disabled(store == nil)
        }
        CommandGroup(replacing: .importExport) {
            Button(L.text("导出审计日志…")) { run?.exportLog() }.keyboardShortcut("e", modifiers: [.command, .shift]).disabled(!onRun)
        }
        CommandGroup(before: .sidebar) {
            Button(L.text("工作台")) { run?.show(.workbench) }.keyboardShortcut("1").disabled(!onGoal)
            Button(L.text("审计日志")) { run?.show(.audit) }.keyboardShortcut("2").disabled(!onGoal)
            // One way back everywhere (docs/architecture/20261206-macos_ui_conventions.md#navigation): first out of
            // a subtask's or a member's page or a collaborator's session in the middle, then to the
            // page the person came from.
            Button(L.text("返回")) { store?.back() }.keyboardShortcut("[").disabled(!(store?.canGoBack ?? false))
            Button(L.text("前进")) { store?.goForward() }.keyboardShortcut("]").disabled(store?.forwardStack.isEmpty ?? true)
            Divider()
            Button(L.text("刷新")) { Task { await model.refresh() } }.keyboardShortcut("r").disabled(store == nil)
            Divider()
            // A picture shown large (`LargeImage`) zooms with these too; its popover takes the same
            // keys itself while it has them. On exactly while it shows: the popover shows while
            // `largeImage` names its thumbnail, which clears it as it leaves the screen.
            let noPicture = store?.largeImage == nil
            Button(L.text("放大图片")) { ZoomScrollView.shown?.step(.zoomIn) }.keyboardShortcut("+").disabled(noPicture)
            Button(L.text("缩小图片")) { ZoomScrollView.shown?.step(.zoomOut) }.keyboardShortcut("-").disabled(noPicture)
            Button(L.text("显示整张图片")) { ZoomScrollView.shown?.step(.whole) }.keyboardShortcut("0").disabled(noPicture)
            Divider()
        }
        CommandMenu(L.text("任务")) {
            let r = run?.state.run
            // What the server allows at the shown position (a replayed one allows nothing).
            let allowed = run?.shown.allowed ?? RunActions()
            Button(r?.paused == true ? L.text("继续") : L.text("暂停")) { Task { await run?.togglePause() } }
                .keyboardShortcut("p", modifiers: [.command, .shift])
                .disabled(!(onGoal && allowed.ok(r?.paused == true ? "resume" : "pause")))
            Button(L.text("从中断处继续")) { Task { await run?.act(.resumeRun) } }
                .disabled(!(onGoal && allowed.ok("resumeRun")))
            Button(L.text("停止任务…")) { if let run { cancelRun(run) } }.disabled(!(onGoal && allowed.ok("cancel")))
            Divider()
            // The approval above the composer on screen, while the composer is empty: a bare ↩
            // answers nothing, so a Return typed in a message never approves.
            Button(L.text("选建议的回答")) { run?.answerDocked(deny: false) }
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(!(onRun && run?.dock?.primary != nil))
            Button(L.text("拒绝这一次")) { run?.answerDocked(deny: true) }
                .keyboardShortcut(.delete, modifiers: .command)
                .disabled(!(onRun && run?.dock?.deny != nil))
            Button(run?.isChat == true && onRun ? L.text("删除对话…") : run?.isLoop == true && onRun ? L.text("删除值班…") : L.text("删除任务…"), role: .destructive) {
                if let run {
                    if run.isLoop, let loop = run.store.loop(ofRun: run.id) {
                        Task { await run.store.deleteLoop(loop) }
                    } else {
                        Task { await run.store.deleteRun(run.id) }
                    }
                }
            }
            // As the server allows: a chat or a Loop goes even while it talks; a goal is stopped first.
            .disabled(!(onRun && run?.loaded == true && run?.state.allowed.ok("delete") == true))
            Divider()
            Button(L.text("复制交付摘要")) { run?.copySummary() }.keyboardShortcut("c", modifiers: [.command, .shift]).disabled(!onRun || run?.state.latestDelivery == nil)
            Button(L.text("回到实时")) { run?.replay = nil }.disabled(!(run?.isReplaying ?? false))
        }
        CommandGroup(replacing: .help) {
            Button(L.text("新手引导")) { store?.replayGuide() }.disabled(store == nil)
            Button(L.text("观看演示")) { store?.startTour() }.disabled(store == nil)
            Button(L.text("反馈问题…")) { store?.openSettings(.feedback) }.disabled(store == nil)
            Button(L.text("打开日志")) { model.openLogs() }
        }
    }
}

/// The backend and, while it serves, the store every view reads.
@Observable @MainActor
final class AppModel {
    let backend: Backend
    let permissions: MacPermissions
    /// Set when the server answers; the window shows `MainView` while there is one.
    private(set) var store: AppStore?

    init() {
        let backend = Backend()
        self.backend = backend
        permissions = .live(home: backend.home)
        backend.onPhase = { [weak self] phase in
            guard let self else { return }
            store = Self.kept(store, in: phase)
        }
    }

    /// The store kept in `phase`: only a ready server has one. When the server stops serving after
    /// start-up (it exited, or the app looks for one again) the store is closed, so nothing reads
    /// the dead server, and the window goes back to the start-up page with its retry.
    static func kept(_ store: AppStore?, in phase: Backend.Phase) -> AppStore? {
        guard phase == .ready else {
            store?.close()
            return nil
        }
        return store
    }

    func start() async {
        permissions.prepareForLaunch()
        await backend.start()
        if backend.phase == .ready {
            // A test that records the demonstration (`just tour`) keeps what the app reads.
            let recorder = Snapshots.active ? TourRecorder() : nil
            let s = AppStore(api: API(base: backend.base, home: backend.home, recorder: recorder), permissions: permissions)
            s.serverNotice = backend.notice
            store = s
            await s.boot()
            // The server stopped while the store first read it: stop what `boot` started after that.
            if store !== s { s.close() }
        }
    }

    /// `Backend.start` stops the server this app started before looking again; leaving `.ready`
    /// drops the store.
    func retry() async {
        await start()
    }

    /// The running service is another release, or does not answer: stop it and start this app's own.
    func stopRunningAndStart() async {
        await backend.stopRunning()
        await start()
    }

    func refresh() async {
        guard let s = store else { return }
        await s.loadSetup()
        await s.loadRuns()
        await s.loadRuntimes(quiet: true)
        await s.run?.read()
    }

    func newGoal() {
        guard let s = store else { return }
        if let team = s.currentTeam { s.open(.home(team.id)) } else { s.open(.newTeam) }
    }

    func openLogs() {
        NSWorkspace.shared.open(backend.home.logs)
    }

    /// GitHub's new-issue page filled in with a start-up problem and the app's version; the end of
    /// the log is already in its details, as the page shows it.
    func report(_ problem: Problem) {
        let body = Feedback.body(problem.report, info: Feedback.info(version: Updater.shared.current))
        _ = Feedback.open(title: Feedback.title(problem.report), body: body)
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let model = AppModel()

    func applicationDidFinishLaunching(_ notification: Notification) {
        // The appearance chosen in settings outlives the session; the window opens at launch, so
        // start with the Dock icon and the menus.
        Appearance.saved.apply()
        // Driven by a test, it stays out of the person's way instead (`QuietWindows`).
        if QuietWindows.on {
            QuietWindows.install()
        } else {
            NSApp.setActivationPolicy(.regular)
            followWindows()
            NSApp.activate(ignoringOtherApps: true)
        }
        Task { await model.start() }
        Updater.shared.onQuit = { [weak model] in model?.backend.stop() }
        // An automatic update waits until the server has no run at work. Not connected yet counts as busy.
        Updater.shared.isBusy = { [weak model] in await model?.store?.runsAtWork() ?? true }
        // A test drives the app through snapshot commands; it does not ask GitHub for releases.
        if !Snapshots.active { Updater.shared.start() }
        Snapshots.start(model)
        // Killed rather than quit (kill, Ctrl-C in a terminal): still stop the server it started.
        for sig in [SIGTERM, SIGINT] {
            signal(sig, SIG_IGN)
            let src = DispatchSource.makeSignalSource(signal: sig, queue: .main)
            src.setEventHandler { [model] in
                MainActor.assumeIsolated { model.backend.stop() }
                exit(0)
            }
            src.resume()
            signals.append(src)
        }
    }

    private var signals: [DispatchSourceSignal] = []
    private var windowObservers: [NSObjectProtocol] = []

    /// While a Janus window is open, Janus is a regular app (Dock icon, its menus in the menu bar);
    /// once the last one closes it only keeps its menu bar icon. The menu bar icon's own window
    /// cannot become main, so it does not count.
    private func followWindows() {
        let center = NotificationCenter.default
        let update: @Sendable (Notification) -> Void = { note in
            MainActor.assumeIsolated {
                let closing = note.name == NSWindow.willCloseNotification ? note.object as? NSWindow : nil
                let open = NSApp.windows.contains { $0 !== closing && $0.isVisible && $0.canBecomeMain }
                let policy: NSApplication.ActivationPolicy = open ? .regular : .accessory
                guard NSApp.activationPolicy() != policy else { return }
                NSApp.setActivationPolicy(policy)
                if open { NSApp.activate(ignoringOtherApps: true) }
            }
        }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.willCloseNotification] {
            windowObservers.append(center.addObserver(forName: name, object: nil, queue: .main, using: update))
        }
    }

    /// Closing the window keeps Janus in the menu bar; it quits from there (or ⌘Q).
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        // Quitting stops the server the app started; its running runs become interrupted and can be
        // resumed later. A server the app found running (the launchd service) keeps going.
        // Installing an update: the person already agreed to quit.
        guard !Updater.shared.quitting, model.backend.owned, let s = model.store else {
            model.backend.stop()
            return .terminateNow
        }
        Task { @MainActor in
            let quit = await s.mayQuit {
                confirm(L.text("退出 Janus？"), L.text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。"), ok: L.text("退出"))
            }
            if quit { self.model.backend.stop() }
            sender.reply(toApplicationShouldTerminate: quit)
        }
        return .terminateLater
    }
}

struct RootView: View {
    let model: AppModel

    var body: some View {
        Group {
            if let store = model.store {
                // The demonstration takes the window's place while it shows; the person's own
                // pages come back as they were.
                if let tour = store.tour { TourView(tour: tour) } else { LargeImages(store: store) { MainView(store: store) } }
            } else {
                StartupView(model: model)
            }
        }
        // The guide opening at the first launch waits for this review (`AppStore.openGuideIfNew`).
        .sheet(isPresented: Binding(get: { model.permissions.reviewPresented }, set: { if !$0 { model.permissions.dismissReview() } }),
               onDismiss: { model.store?.showWaiting() }) {
            MacPermissionReview(permissions: model.permissions)
        }
        .onChange(of: L.locale.identifier) {
            guard let store = model.store else { return }
            store.run?.refreshLocalizedState()
            Task { await store.inbox.refresh(store) }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            model.permissions.refresh()
        }
    }
}

struct StartupView: View {
    let model: AppModel

    var body: some View {
        VStack(spacing: 16) {
            Text("J")
                .font(.system(size: 34, weight: .bold, design: .serif))
                .foregroundStyle(.white)
                .frame(width: 64, height: 64)
                .background(Color.accent, in: RoundedRectangle(cornerRadius: Radius.panel))
            if case .stale(let text) = model.backend.phase {
                Text(L.text("Janus 服务不是这个版本")).font(.display(.title2))
                Text(text).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 520)
                HStack {
                    Button(L.text("打开日志")) { model.openLogs() }
                    Button(L.text("停止旧服务并重试")) { Task { await model.stopRunningAndStart() } }.buttonStyle(.primary)
                }
            } else if case .held(let text) = model.backend.phase {
                Text(L.text("Janus 服务没有应答")).font(.display(.title2))
                Text(text).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 520)
                HStack {
                    Button(L.text("打开日志")) { model.openLogs() }
                    Button(L.text("再等等")) { Task { await model.retry() } }
                    Button(L.text("停止它并重试")) { Task { await model.stopRunningAndStart() } }.buttonStyle(.primary)
                }
            } else if case .failed(let problem) = model.backend.phase {
                // Without the service there are no logs to ask for: 「反馈这个问题」 opens GitHub's
                // new-issue page with the problem, whose details already end with the log's last lines.
                Text(L.text("Janus 服务没有启动")).font(.display(.title2))
                VStack(spacing: 6) {
                    Text(problem.title).font(.headline)
                    if !problem.fix.isEmpty { Text(problem.fix).foregroundStyle(.secondary) }
                }
                .multilineTextAlignment(.center).frame(maxWidth: 520).selectable()
                if problem.hasDetail { CodeBlock(text: problem.detail, maxHeight: 220).frame(maxWidth: 640) }
                HStack {
                    Button(L.text("打开日志")) { model.openLogs() }
                    Button(L.text("反馈这个问题")) { model.report(problem) }
                    Button(L.text("重试")) { Task { await model.retry() } }.buttonStyle(.primary)
                }
            } else {
                ProgressView().controlSize(.small)
                Text(textOf(model.backend.phase)).foregroundStyle(.secondary)
            }
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func textOf(_ p: Backend.Phase) -> String {
        if case .starting(let t) = p { return t }
        return L.text("正在读取数据…")
    }
}
