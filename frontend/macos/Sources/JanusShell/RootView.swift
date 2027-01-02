import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusSession
import JanusSettings
import SwiftUI

package struct RootView: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    package init(model: AppModel) {
        self.model = model
        Typeface.register()
    }

    package var body: some View {
        Group {
            if let stores = model.stores {
                // The demonstration takes the window's place while it shows; the person's own
                // pages come back as they were.
                if let tour = stores.tour { TourView(tour: tour) } else { LargeImages(store: stores.root) { MainView(stores: stores) } }
            } else {
                StartupView(model: model)
            }
        }
        // The guide opening at the first launch waits for this review (`AppStore.openGuideIfNew`).
        .sheet(isPresented: Binding(get: { model.permissions.reviewPresented }, set: { if !$0 { model.permissions.dismissReview() } }),
               onDismiss: { model.store?.showWaiting() }) {
            MacPermissionReview(permissions: model.permissions).environment(\.noticeHost, model.store)
        }
        .onAppear { model.openWindow = { openWindow(id: "main") } }
        .onChange(of: L.locale.identifier) {
            guard let store = model.store else { return }
            store.run?.refreshLocalizedState()
            Task { await store.inbox.refresh(store) }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            model.permissions.refresh()
            // Merged or committed in a terminal meanwhile: reading the lists has the server look.
            Task { await model.store?.loadRuns() }
        }
        .janusLook()
        .appEnvironment(model.services)
    }
}

struct StartupView: View {
    let model: AppModel

    var body: some View {
        VStack(spacing: 16) {
            Image(nsImage: MenuBarMark.image).resizable().frame(width: 44, height: 44).foregroundStyle(Color.ink)
            if case .stale(let text) = model.backend.phase {
                Text(L.text("Janus 服务不是这个版本")).font(.paneTitle)
                Text(text).foregroundStyle(Color.dim).multilineTextAlignment(.center).frame(maxWidth: 520)
                HStack {
                    Button(L.text("打开日志")) { model.openLogs() }
                    Button(L.text("停止旧服务并重试")) { Task { await model.stopRunningAndStart() } }.buttonStyle(.primary)
                }
            } else if case .held(let text) = model.backend.phase {
                Text(L.text("Janus 服务没有应答")).font(.paneTitle)
                Text(text).foregroundStyle(Color.dim).multilineTextAlignment(.center).frame(maxWidth: 520)
                HStack {
                    Button(L.text("打开日志")) { model.openLogs() }
                    Button(L.text("再等等")) { Task { await model.retry() } }
                    Button(L.text("停止它并重试")) { Task { await model.stopRunningAndStart() } }.buttonStyle(.primary)
                }
            } else if case .failed(let problem) = model.backend.phase {
                // Without the service there are no logs to ask for: 「反馈这个问题」 opens GitHub's
                // new-issue page with the problem, whose details already end with the log's last lines.
                Text(L.text("Janus 服务没有启动")).font(.paneTitle)
                VStack(spacing: 6) {
                    Text(problem.title).font(.strong)
                    if !problem.fix.isEmpty { Text(problem.fix).foregroundStyle(Color.dim) }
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
                Text(textOf(model.backend.phase)).foregroundStyle(Color.dim)
            }
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color.base)
        .overlay(alignment: .top) { Color.clear.frame(height: 42).contentShape(Rectangle()).gesture(WindowDragGesture()) }
        .ignoresSafeArea()
    }

    private func textOf(_ p: Backend.Phase) -> String {
        if case .starting(let t) = p { return t }
        return L.text("正在读取数据…")
    }
}
