import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusSession
import JanusSettings
import SwiftUI

package struct RootView: View {
    let model: AppModel

    package init(model: AppModel) {
        self.model = model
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
        .appEnvironment(model.services)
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
