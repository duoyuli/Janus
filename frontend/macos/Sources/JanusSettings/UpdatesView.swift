import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

// The version running and what comes after it. The update never opens a panel of its own; what the
// versions changed is long to read and has its own sheet (`WhatsNewSheet`).

/// Whether updates install themselves, and which releases to follow.
struct UpdateSettings: View {
    @Bindable var updater: Updater

    var body: some View {
        SettingsBlock(L.text("更新")) {
            SwitchRow(L.text("自动更新"), L.text("有新版本就下载好，没有事在做时装上"), isOn: $updater.automatic)
                .disabled(!updater.enabled)
            SettingsRow(L.text("更新渠道"), updater.channelNote, last: true) {
                Segmented(Updater.Channel.allCases, selection: $updater.channel, label: L.text("更新渠道"), title: \.title)
                    .disabled(!updater.enabled || updater.state == .relaunching)
            }
        }
    }
}

/// The app's icon and name; under them, in one line, the version running, how the update stands and a
/// way to what changed; at the end the one thing to do.
struct UpdateHead: View {
    let store: AppStore
    let updater: Updater

    var body: some View {
        let status = updater.status
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 18) {
                // An app's icon has a clear margin all round, a tenth of its canvas (scripts/make-icon.swift):
                // out by it, what is seen of the icon starts on the page's line.
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 76, height: 76).padding(.leading, -7.6).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(verbatim: "Janus").font(.display).accessibilityAddTraits(.isHeader)
                        if Updater.isCandidate(updater.current) { Tag(L.text("测试版")) }
                    }
                    HStack(alignment: .firstTextBaseline, spacing: 7) {
                        if status.busy { ProgressView().controlSize(.mini) }
                        VersionLine(store: store, updater: updater)
                    }
                    if let progress = status.progress {
                        ProgressBar(progress.fraction, label: status.title).padding(.top, 4)
                        HStack {
                            Text(status.note)
                            Spacer(minLength: 12)
                            Text(verbatim: "\(progress.percent)%")
                        }
                        .font(.note).foregroundStyle(Color.faint).monospacedDigit()
                    } else if !status.note.isEmpty {
                        Text(status.note).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if let action = status.action { UpdateButton(store: store, action: action).id(action) }
            }
            if let problem = status.problem { ProblemNote(problem: problem, store: store) }
        }
    }
}

/// The version, how the update stands, and 「更新内容」, a link to what changed. One text, so that it
/// breaks as a sentence does where the page is narrow.
private struct VersionLine: View {
    let store: AppStore
    let updater: Updater
    @Local private var id = UUID()

    var body: some View {
        let read = { store.show(.whatsNew(WhatsNew(updater.versionNotes))) }
        var line = AttributedString(updater.current == "0" ? L.text("开发版") : updater.current) + AttributedString(" · ")
        var stands = AttributedString(updater.status.title)
        if updater.status.isNews {
            stands.font = .strong
            stands.foregroundColor = Color.ink
        }
        line += stands
        let text = { (line: AttributedString) in
            Text(line).simplified().foregroundStyle(Color.dim).tint(Color.dim).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        }
        return Group {
            if updater.versionNotes.isEmpty {
                text(line)
            } else {
                text(line + AttributedString(" · ") + link)
                    .environment(\.openURL, OpenURLAction { _ in read(); return .handled })
                    .probedButton(L.text("更新内容"), id: id, action: read)
            }
        }
    }

    private var link: AttributedString {
        var link = AttributedString(L.text("更新内容"))
        link.link = URL(string: "janus:whats-new")
        link.foregroundColor = Color.dim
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
