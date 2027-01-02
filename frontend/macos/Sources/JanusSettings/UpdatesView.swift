import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

// The version running and what comes after it. The update never opens a panel of its own; what the
// versions changed is long to read and has its own sheet (`WhatsNewSheet`).

/// The top of Settings › 通用, in one row: the app's icon, the version running, how the update stands and
/// a way to what changed; at the end how it updates (`UpdateWay`) and the one thing to do. While a download
/// runs it has the words' place.
struct UpdateLine: View {
    let store: AppStore
    let updater: Updater

    var body: some View {
        let status = updater.status
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 20) {
                HStack(spacing: 12) {
                    // An app's icon has a clear margin all round, a tenth of its canvas (scripts/make-icon.swift):
                    // out by it, what is seen of the icon starts on the page's line.
                    Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 46, height: 46).padding(.leading, -4.6).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 1) {
                        if let progress = status.progress { downloading(status, progress) } else { standing(status) }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                HStack(spacing: 8) {
                    // By itself it ends where the page does, and the ground it is lit on goes past that.
                    UpdateWay(updater: updater).padding(.trailing, status.action == nil ? -8 : 0)
                    if let action = status.action { UpdateButton(store: store, action: action).id(action) }
                }
            }
            if let problem = status.problem { ProblemNote(problem: problem, store: store) }
        }
    }

    @ViewBuilder private func standing(_ status: UpdateStatus) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            let version = Text(verbatim: updater.current == "0" ? L.text("开发版") : updater.current)
            Text("\(Text(verbatim: "Janus").font(.strong)) \(version)").textSelection(.enabled)
            if Updater.isCandidate(updater.current) { Tag(L.text("测试版")) }
        }
        HStack(alignment: .firstTextBaseline, spacing: 7) {
            if status.busy { ProgressView().controlSize(.mini) }
            StandsLine(status.title, news: status.isNews, store: store, updater: updater)
        }
        if !status.note.isEmpty { Text(status.note).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true) }
    }

    @ViewBuilder private func downloading(_ status: UpdateStatus, _ progress: Updater.Download) -> some View {
        Text(status.title).font(.strong)
        ProgressBar(progress.fraction, label: status.title).padding(.vertical, 4)
        HStack {
            StandsLine(status.note, store: store, updater: updater)
            Spacer(minLength: 12)
            Text(verbatim: "\(progress.percent)%")
        }
        .font(.note).foregroundStyle(Color.faint).monospacedDigit()
    }
}

/// How it updates, in a few words, 「自动更新 · 稳定版」; pressed, a panel to change it in: whether updates
/// install themselves, and which releases to follow.
private struct UpdateWay: View {
    @Bindable var updater: Updater
    @Local private var open = false
    @Local private var id = UUID()

    var body: some View {
        let way = "\(updater.automatic ? L.text("自动更新") : L.text("手动更新")) · \(updater.channel == .rc ? L.text("测试版") : updater.channel.title)"
        let toggle = { open.toggle() }
        Button(action: toggle) {
            HStack(spacing: 5) {
                Text(verbatim: way)
                Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).opacity(0.8)
            }
        }
        .buttonStyle(.option).fixedSize()
        .help(L.text("改更新方式"))
        .probedButton(way, id: id, action: toggle)
        .popover(isPresented: $open, width: Popover.wide) {
            VStack(alignment: .leading, spacing: 0) {
                SwitchRow(L.text("自动更新"), L.text("有新版本就下载好，没有事在做时装上"), isOn: $updater.automatic)
                    .disabled(!updater.enabled)
                SettingsRow(L.text("更新渠道"), last: true) {
                    Segmented(Updater.Channel.allCases, selection: $updater.channel, label: L.text("更新渠道"), title: \.title)
                        .disabled(!updater.enabled || updater.state == .relaunching)
                }
                // Too long for the words beside the two channels.
                if !updater.channelNote.isEmpty {
                    Text(updater.channelNote).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true).padding(.bottom, 8)
                }
            }
        }
    }
}

/// How the update stands (how much of it is here, while it downloads), and 「更新内容」, a link to what changed. One text, so that it breaks as a
/// sentence does where there is little room.
private struct StandsLine: View {
    let words: String
    let news: Bool
    let store: AppStore
    let updater: Updater
    @Local private var id = UUID()

    init(_ words: String, news: Bool = false, store: AppStore, updater: Updater) {
        self.words = words
        self.news = news
        self.store = store
        self.updater = updater
    }

    var body: some View {
        let read = { store.show(.whatsNew(WhatsNew(updater.versionNotes))) }
        var stands = AttributedString(words)
        if news {
            stands.font = .note.weight(.semibold)
            stands.foregroundColor = Color.ink
        }
        let text = { (line: AttributedString) in
            Text(line).font(.note).simplified().foregroundStyle(Color.faint).tint(Color.faint).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        }
        return Group {
            if updater.versionNotes.isEmpty {
                text(stands)
            } else {
                text(stands + AttributedString(" · ") + link)
                    .environment(\.openURL, OpenURLAction { _ in read(); return .handled })
                    .probedButton(L.text("更新内容"), id: id, action: read)
            }
        }
    }

    private var link: AttributedString {
        var link = AttributedString(L.text("更新内容"))
        link.link = URL(string: "janus:whats-new")
        link.foregroundColor = Color.faint
        link.underlineStyle = Text.LineStyle(pattern: .solid, color: .faint)
        return link
    }
}

private struct UpdateButton: View {
    let store: AppStore
    let action: UpdateStatus.Action
    @Local private var id = UUID()

    var body: some View {
        let act = { _ = Task { await store.update(action) } }
        Button(action.label, action: act)
            .buttonStyle(action == .check ? .line : .primary)
            .fixedSize()
            .probedButton(action.label, id: id, action: act)
    }
}
