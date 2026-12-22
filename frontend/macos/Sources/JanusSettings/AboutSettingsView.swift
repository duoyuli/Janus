import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

/// Settings › 关于: the app itself, apart from its preferences: its version, whether a newer one is
/// there and how it comes, the guide again, and feedback. Other places open it at a part through
/// `AppStore.settingsSection`: the update badge and "Check for Updates…" at 更新, Help › 反馈问题… at
/// 反馈.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings
struct AboutSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollViewReader { proxy in
            SettingsPage(L.text("关于")) {
                UpdatesView(store: store, updater: store.services.updater).id(SettingsSection.updates)
                SettingsRow(L.text("新手引导"), L.text("复制一句话交给你电脑上的 Agent，由它配好 Janus")) {
                    Button(L.text("重新看一遍")) { store.replayGuide() }.buttonStyle(.line).controlSize(.small)
                }
                FeedbackView(store: store).id(SettingsSection.feedback)
            }
            .scrollsOnce(proxy, to: Bindable(store).settingsSection)
        }
    }
}

/// The version running and what comes after it: whether it is the latest, the release notes and the
/// install button of a newer one, whether updates install themselves and which releases to follow.
/// Everything stays here; the update never opens a panel of its own.
// @project-doc docs/architecture/20261031-frontend.md#updates
struct UpdatesView: View {
    let store: AppStore
    @Bindable var updater: Updater
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 16) {
                // An app's icon has a clear margin all round, a tenth of its canvas (scripts/make-icon.swift):
                // out by it, what is seen of the icon starts on the page's line.
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 56, height: 56).padding(.leading, -5.6).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 3) {
                    Text(verbatim: "Janus").font(.ui(20, .semibold))
                    HStack(spacing: 8) {
                        Text(updater.current == "0" ? L.text("开发版") : updater.current).font(.mono)
                        if Updater.isCandidate(updater.current) { Tag(L.text("测试版")) }
                    }
                    .foregroundStyle(Color.dim)
                }
                Spacer(minLength: 12)
                install
            }
            .padding(.bottom, 18)
            if case .failed(let problem) = updater.state {
                ProblemNote(problem: problem, store: store, retry: { await updater.check() }).padding(.bottom, 12)
            }
            if let rel = updater.latest { news(rel) }
            SwitchRow(L.text("自动更新"), L.text("有新版本就下载好，空闲时装上"), isOn: $updater.automatic)
                .disabled(!updater.enabled)
            SettingsRow(L.text("更新渠道"), channelNote) {
                Segmented(Updater.Channel.allCases, selection: $updater.channel, label: L.text("更新渠道"), title: \.title)
                    .disabled(!updater.enabled)
            }
            SettingsRow(L.text("检查更新"), status) {
                Button(updater.state == .checking ? L.text("正在检查…") : L.text("现在检查")) { Task { await updater.check() } }
                    .buttonStyle(.line).controlSize(.small)
                    .disabled(updater.state == .checking || updater.state.isWorking || updater.state == .ready)
            }
        }
    }

    @ViewBuilder private var install: some View {
        if case .available = updater.state, let rel = updater.latest {
            Button(L.text("更新到 \(Updater.label(rel.version))")) { Task { if await updater.mayInterrupt() { await updater.install() } } }
                .buttonStyle(.primary)
        } else if updater.state == .ready {
            Button(L.text("现在更新")) { Task { if await updater.mayInterrupt() { updater.installStaged() } } }
                .buttonStyle(.primary)
        }
    }

    /// What the newer version brings, and what installing it does.
    private func news(_ rel: Updater.Release) -> some View {
        let text = rel.notes.trimmingCharacters(in: .whitespacesAndNewlines)
        return VStack(alignment: .leading, spacing: 10) {
            Text(L.text("更新内容")).font(.section)
            Text(text.isEmpty ? L.text("这个版本没有发布说明。") : text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(L.text("要下载 \(L.bytes(updater.downloadSize)) 并重开 Janus；进行中的任务会中断，重开后自动接着做。"))
                    .foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                if let page = rel.page { Button(L.text("打开发布页")) { openURL(page) }.buttonStyle(.textLink).fixedSize() }
            }
            .font(.note)
        }
        .padding(16).frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
        .padding(.bottom, 12)
    }

    /// Where the update stands.
    private var status: String {
        guard updater.enabled else {
            return L.text("这个 Janus 不在应用内更新：从源码运行、本地打包和测试中的都不检查。装上发布的 Janus.app 才会更新。")
        }
        let latest = Updater.label(updater.latest?.version ?? "")
        return switch updater.state {
        case .idle: L.text("还没有检查。启动后会自己检查一次，之后每 5 分钟一次")
        case .checking: L.text("正在检查…")
        case .upToDate: L.text("已是最新") + checked
        case .available: L.text("有新版本 \(latest)") + checked
        case .ready: updater.automatic ? L.text("\(latest) 已下载，空闲时自动装上") : L.text("\(latest) 已下载，点「现在更新」装上")
        case .downloading, .verifying, .relaunching: updater.state.workingText ?? L.text("正在更新…")
        case .failed: L.text("上次没有成功") + checked
        }
    }

    private var checked: String {
        guard let at = updater.checkedAt else { return "" }
        return L.text("，\(L.clock(at.timeIntervalSince1970 * 1000)) 查过")
    }

    /// What following each channel means, and that leaving RC waits for the next stable version.
    private var channelNote: String {
        switch updater.channel {
        case .stable where Updater.isCandidate(updater.current):
            L.text("现在装的是测试版 \(updater.current)，不会退回旧的稳定版；下一个稳定版发布后自动升过去")
        case .stable: L.text("只收日常发布的版本")
        case .rc: L.text("先收到还在测试的，可能不稳定；更新的稳定版也照样收到")
        }
    }
}

extension Updater {
    /// The person asked to update now. Reopening the app cuts off the runs and what the
    /// steward is at, so with any under way it asks first; `false` when the person keeps them going.
    package func mayInterrupt() async -> Bool {
        guard await isBusy() else { return true }
        return confirm(L.text("现在更新 Janus？"), L.text("还有任务、对话在跑，或管家正在做事。更新会重开 Janus 并中断它们，重开后任务自动接着做。"), ok: L.text("现在更新"))
    }
}

/// 反馈: a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`). What was
/// written stays while other pages show and is cleared once it goes.
// @project-doc docs/architecture/20261031-frontend.md#feedback
struct FeedbackView: View {
    let store: AppStore

    var body: some View {
        let empty = store.feedbackText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        SettingsBlock(L.text("反馈问题"), note: L.text("到 GitHub 上提。第一行做标题。")) {
            TextArea(text: Bindable(store).feedbackText, placeholder: L.text("遇到了什么问题，或者想要什么"), minHeight: 120, label: L.text("反馈问题"))
            HStack(spacing: 16) {
                Text(L.text("会附上：\(Feedback.info(version: store.services.updater.current))"))
                    .font(.note).foregroundStyle(Color.faint).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Button(L.text("去 GitHub 提交")) { store.sendFeedback(store.feedbackText) }
                    .buttonStyle(.fill)
                    .disabled(empty)
                    .help(empty ? L.text("先写点什么") : L.text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"))
            }
            .padding(.top, 12)
        }
    }
}
