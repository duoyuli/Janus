import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

/// The version running and what comes after it: how the update stands with the one thing to do, what
/// the versions changed, whether updates install themselves and which releases to follow.
/// Everything stays here; the update never opens a panel of its own.
// @project-doc docs/architecture/20261031-frontend.md#updates
struct UpdatesView: View {
    let store: AppStore
    @Bindable var updater: Updater

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            UpdateHead(store: store, status: updater.status, version: updater.current)
            VStack(alignment: .leading, spacing: 10) { news }.padding(.bottom, 10)
            SwitchRow(L.text("自动更新"), L.text("有新版本就下载好，没有事在做时装上"), isOn: $updater.automatic)
                .disabled(!updater.enabled)
            SettingsRow(L.text("更新渠道"), channelNote) {
                Segmented(Updater.Channel.allCases, selection: $updater.channel, label: L.text("更新渠道"), title: \.title)
                    .disabled(!updater.enabled)
            }
        }
    }

    /// What the newer version brings, then what the one running did, folded; that one alone when
    /// there is none newer.
    @ViewBuilder private var news: some View {
        let new = updater.latest
        if let new { VersionNotes(version: new.version, notes: new.notes, page: new.page, open: true) }
        if let notes = updater.currentNotes { VersionNotes(version: updater.current, notes: notes, open: new == nil).id(new == nil) }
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

/// The app's icon, name and version, how the update stands under them, and the one button.
private struct UpdateHead: View {
    let store: AppStore
    let status: UpdateStatus
    let version: String

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 14) {
                // An app's icon has a clear margin all round, a tenth of its canvas (scripts/make-icon.swift):
                // out by it, what is seen of the icon starts on the page's line.
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 72, height: 72).padding(.leading, -7.2).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(verbatim: "Janus").font(.paneTitle)
                        Text(version == "0" ? L.text("开发版") : version).font(.mono).foregroundStyle(Color.dim).textSelection(.enabled)
                        if Updater.isCandidate(version) { Tag(L.text("测试版")) }
                    }
                    .padding(.bottom, 5)
                    HStack(spacing: 7) {
                        if status.busy { ProgressView().controlSize(.mini) }
                        Text(status.title).fixedSize(horizontal: false, vertical: true)
                    }
                    if let progress = status.progress {
                        ProgressBar(progress.fraction, label: status.title).padding(.top, 8).padding(.bottom, 6)
                        HStack {
                            Text(status.note)
                            Spacer(minLength: 12)
                            Text(verbatim: "\(progress.percent)%")
                        }
                        .font(.note).foregroundStyle(Color.faint).monospacedDigit()
                    } else if !status.note.isEmpty {
                        Text(status.note).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true).padding(.top, 1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if let action = status.action { UpdateButton(store: store, action: action).id(action) }
            }
            .frame(minHeight: 72)
            if let problem = status.problem { ProblemNote(problem: problem, store: store) }
        }
        .padding(.bottom, 20)
    }
}

private struct UpdateButton: View {
    let store: AppStore
    let action: UpdateStatus.Action
    @Local private var id = UUID()

    var body: some View {
        let act = { _ = Task { await store.update(action) } }
        Button(action.label, action: act)
            .buttonStyle(action == .check ? .fill : .primary)
            .fixedSize()
            .probedButton(action.label, id: id, action: act)
    }
}

/// What one version changed, in the interface's language: the first of it, and all of it when asked.
private struct VersionNotes: View {
    /// The changes shown at first, and how many a version may have before the rest folds away:
    /// what is folded is always more than the line that unfolds it.
    private static let shown = 6, most = 8

    let version: String
    /// Its changes, in the interface's language.
    let text: String
    let page: URL?
    /// Whether it starts unfolded.
    let open: Bool
    @Local private var toggled = false
    @Local private var whole = false
    @Local private var moreID = UUID()
    @Local private var headID = UUID()
    @Environment(\.openURL) private var openURL

    init(version: String, notes: String, page: URL? = nil, open: Bool = false) {
        self.version = version
        text = ReleaseNotes.text(notes, english: L.serverLanguage == "en")
        self.page = page
        self.open = open
    }

    var body: some View {
        let title = L.text("\(Updater.label(version)) 更新了什么")
        VStack(alignment: .leading, spacing: 10) {
            if open {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(title).font(.section).accessibilityAddTraits(.isHeader)
                    Spacer(minLength: 0)
                    if let page { Button(L.text("在 GitHub 上看")) { openURL(page) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim).fixedSize() }
                }
                changes
            } else {
                let toggle = { toggled.toggle() }
                FoldButton(open: toggled, hoverable: false, action: toggle) { Text(title).foregroundStyle(Color.dim) }
                    .help(toggled ? L.text("收起") : L.text("展开"))
                    .accessibilityValue(toggled ? L.text("已展开") : L.text("已收起"))
                    .probedButton(title, id: headID, action: toggle)
                if toggled { changes }
            }
        }
        .padding(.horizontal, 16).padding(.vertical, open ? 14 : 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
    }

    @ViewBuilder private var changes: some View {
        let nodes = MD.blocks(text), first = MDDoc.first(Self.shown, of: nodes), folds = first.all > Self.most
        if text.isEmpty {
            Text(L.text("这个版本没写更新内容。")).foregroundStyle(Color.faint)
        } else {
            MDBlocks(nodes: folds && !whole ? first.shown : nodes, base: nil, style: .page).selectable()
            if folds {
                let label = whole ? L.text("收起") : L.text("展开全部 \(first.all) 条"), act = { whole.toggle() }
                Button(label, action: act).buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                    .probedButton(label, id: moreID, action: act).id(whole)
            }
        }
    }
}
