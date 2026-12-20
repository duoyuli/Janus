import AppKit
import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

/// A chat is talking while its session is open; otherwise the next message reopens it.
/// An open chat: the employee, where it works, and the conversation, which is the same session
/// view as the lead's on the workbench.
// @project-doc docs/domains/20261120-chats.md#chat_app
package struct ChatView: View {
    let run: RecordModel
    @Environment(\.openURL) private var openURL

    package init(run: RecordModel) {
        self.run = run
    }

    package var body: some View {
        let st = run.shown
        let me = run.who("lead")
        let info = st.session(.member("lead"))
        let chat = ChatPlace(run.runJSON)
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center, spacing: 12) {
                if chat.with == .agent {
                    AgentMark(size: 34)
                } else {
                    Avatar(initials: me.initials, color: me.color, size: 34, employee: me.employee)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(me.name).font(.display(.title3))
                    Text(verbatim: [me.agentName, me.model, me.m["permission"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer()
                Button { openURL(URL(fileURLWithPath: st.run.workdir)) } label: {
                    Label(L.tilde(st.run.workdir), systemImage: "folder")
                        .lineLimit(1).truncationMode(.middle)
                }
                .buttonStyle(.borderless)
                .disabled(st.run.workdir.isEmpty || !FileManager.default.fileExists(atPath: st.run.workdir))
                .help(chat.dir == .project
                      ? L.text("在 Finder 中显示项目文件夹（对话直接在里面改，删对话不影响它）")
                      : L.text("在 Finder 中显示工作目录（对话专用，随对话删除）"))
            }
            // Beside the session, so it yields: a long error would otherwise push the page past the window.
            if st.run.status == .failed, let p = st.run.problem {
                Yielding { ProblemNote(problem: p.within(L.text("会话已结束")), store: run.store) }
            }
            SessionCard(run: run, st: st, title: me.name, info: info, target: .member("lead"))
                .frame(maxHeight: .infinity)
        }
        .padding(20)
        .frame(maxWidth: 980, maxHeight: .infinity, alignment: .topLeading)
        .frame(maxWidth: .infinity)
        // Opening a chat opens its session if it was closed, so its controls are there before
        // anything is sent (docs/domains/20261120-chats.md#chat_session).
        .task(id: run.id) { await run.act(.open) }
    }
}

/// What stands for an Agent itself where a digital employee has its picture: a prompt in an
/// outlined square, so a chat with Codex is told apart from one with an employee at a glance.
package struct AgentMark: View {
    var size: CGFloat = 17
    var selected = false

    package init(size: CGFloat = 17, selected: Bool = false) {
        self.size = size
        self.selected = selected
    }

    package var body: some View {
        Text(verbatim: "›_")
            .font(.system(size: size * 0.42, weight: .semibold, design: .monospaced))
            .frame(width: size, height: size)
            .foregroundStyle(selected ? Color.primary : Color.secondary)
            .overlay(RoundedRectangle(cornerRadius: size * 0.26).strokeBorder(selected ? Color.primary.opacity(0.7) : Color.secondary.opacity(0.6), lineWidth: size > 20 ? 1.5 : 1.1))
            .accessibilityHidden(true)
    }
}

/// The chat's toolbar: deleting the chat.
package struct ChatToolbar: ToolbarContent {
    let run: RecordModel

    package init(run: RecordModel) {
        self.run = run
    }

    package var body: some ToolbarContent {
        ToolbarItem {
            Button { Task { await run.store.deleteRun(run.id) } } label: { Label(L.text("删除对话"), systemImage: "trash") }
                .disabled(!run.loaded)
                .help(ChatPlace(run.runJSON).dir == .project
                      ? L.text("删掉这次对话和记录，删了就找不回来；项目文件夹不受影响")
                      : L.text("删掉这次对话、记录和工作目录，删了就找不回来"))
                .accessibilityLabel(L.text("删除对话"))
        }
    }
}
