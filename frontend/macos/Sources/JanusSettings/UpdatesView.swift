import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

/// The version running and what comes after it: how the update stands with the one thing to do,
/// whether updates install themselves and which releases to follow. The update never opens a panel of
/// its own; what the versions changed is long to read and has its own sheet (`WhatsNewSheet`).
// @project-doc docs/architecture/20261031-frontend.md#updates
struct UpdatesView: View {
    let store: AppStore
    @Bindable var updater: Updater

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            UpdateHead(store: store, updater: updater)
            SwitchRow(L.text("自动更新"), L.text("有新版本就下载好，没有事在做时装上"), isOn: $updater.automatic)
                .disabled(!updater.enabled)
            SettingsRow(L.text("更新渠道"), updater.channelNote) {
                Segmented(Updater.Channel.allCases, selection: $updater.channel, label: L.text("更新渠道"), title: \.title)
                    .disabled(!updater.enabled || updater.state == .relaunching)
            }
        }
    }
}

/// The app's icon, name and version, how the update stands under them, and the one
/// thing to do, with what changed beside it.
private struct UpdateHead: View {
    let store: AppStore
    let updater: Updater
    @Local private var notesID = UUID()

    var body: some View {
        let status = updater.status, version = updater.current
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
                if !updater.versionNotes.isEmpty {
                    let read = { store.show(.whatsNew(WhatsNew(updater.versionNotes))) }
                    Button(L.text("更新内容"), action: read).buttonStyle(.line).fixedSize()
                        .probedButton(L.text("更新内容"), id: notesID, action: read)
                }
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
