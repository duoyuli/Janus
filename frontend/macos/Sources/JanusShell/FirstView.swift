import JanusBase
import JanusDesign
import JanusSettings
import JanusState
import SwiftUI

/// The start page of a Janus without a project yet: the one thing to do first, what can be done
/// without it, and what is still missing before anyone can work.
// @project-doc docs/architecture/20261206-macos_screens.md#screens_start
struct FirstView: View {
    let stores: AppStores
    private var store: AppStore { stores.root }

    var body: some View {
        VStack(spacing: 6) {
            Bar { Text(L.text("开始")).font(.strong) }
            GeometryReader { page in
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        Text(L.text("先加一个项目")).font(.display)
                        Text(L.text("项目就是你电脑上的一个文件夹。之后在里面选一个人或几个人来做事。")).foregroundStyle(Color.dim)
                        HStack(spacing: 8) {
                            Button(L.text("选一个文件夹")) { store.show(.newProject) }.buttonStyle(.primary)
                            Button(L.text("先随便聊一句")) { store.open(.start(.loose)) }.buttonStyle(.line)
                            Button(L.text("看一次演示")) { stores.startTour() }.buttonStyle(.line)
                        }
                        missing.padding(.top, 6)
                    }
                    .frame(maxWidth: 740, alignment: .leading)
                    .padding(.horizontal, 20).padding(.top, min(max(20, page.size.height * 0.09), 110)).padding(.bottom, 30)
                    .frame(maxWidth: .infinity)
                }
            }
            .background(DotGrid())
            .pane()
        }
    }

    /// The Agents there are, or how to get one.
    private var missing: some View {
        VStack(alignment: .leading, spacing: 12) {
            if store.agents.isEmpty {
                Text(L.text("还没有接入 Agent")).font(.strong)
                Text(L.text("干活的是你自己的 Codex、Claude Code 这样的 Agent。接入一个就能开始，可以自己接，也可以让你终端里的 Agent 来配。"))
                    .foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 8) {
                    Button(L.text("接入一个 Agent")) { store.openSettings(.agents) }.controlSize(.small)
                    AgentSetupButton(store: store, agents: stores.agents, place: .home).buttonStyle(.line).controlSize(.small)
                }
            } else {
                Text(L.text("已经接入的 Agent")).font(.strong)
                ForEach(store.agents, id: \.self) { a in
                    HStack(spacing: 8) {
                        Face(store.person(.agent(a["id"].str)), size: 26)
                        Text(a["name"].str)
                        Text(a["unavailable"].string ?? a["pill"]["text"].str).foregroundStyle(a["unavailable"].string == nil ? Color.faint : .you)
                        Spacer(minLength: 0)
                        Button(L.text("设置")) { store.editAgent(.existing(a["id"].str)) }.buttonStyle(.line).controlSize(.small)
                    }
                }
            }
        }
        .padding(.horizontal, 18).padding(.vertical, 16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
    }
}
