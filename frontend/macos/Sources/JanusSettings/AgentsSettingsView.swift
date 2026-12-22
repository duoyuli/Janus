import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// Settings › Agent: the programs that do the work, a row each. A row says whether it can work now
/// and opens on the rest: its sign-in and check, its runtime, who uses it, its quota and what is
/// done to it. The ones that need the person are open to begin with. Below, one more of any kind.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings_agents
struct AgentsSettingsView: View {
    let store: AppStore
    let agents: AgentsStore
    /// Rows opened or closed by hand; the rest are open while their Agent can't work.
    @Local private var open: [String: Bool] = [:]

    var body: some View {
        SettingsPage(L.text("Agent")) {
            AgentSetupButton(store: store, agents: agents, place: .settings).buttonStyle(.line).controlSize(.small)
        } content: {
            Intro(L.text("干活的程序。每个都在自己的隔离目录里运行，不影响你本机的配置。")).padding(.bottom, 10)
            if store.agents.isEmpty {
                EmptyNote(L.text("还没有接入 Agent。从下面挑一个，把你本机在用的配置和凭据带过来。")).padding(.horizontal, 8)
            }
            ForEach(store.agents, id: \.["id"].str) { agent in
                let id = agent["id"].str
                let isOpen = open[id] ?? !agent["unavailable"].isNull
                AgentRow(store: store, agents: agents, agent: agent, open: isOpen) { open[id] = !isOpen }
            }
            SettingsBlock(L.text("再加一个")) {
                VStack(alignment: .leading, spacing: 10) {
                    Intro(L.text("同一种可以加多个，各用各的账号或密钥。带过来时只复制，不改动你本机的配置。")).padding(.horizontal, 8)
                    FlowLayout(spacing: 8) {
                        ForEach(store.meta["kinds"].array, id: \.["id"].str) { k in
                            Button { store.editAgent(.new(kind: k["id"].str)) } label: {
                                HStack(spacing: 7) {
                                    AgentLogo(kind: k["id"].str, size: 15)
                                    Text(L.catalogText(k["name"].str))
                                }
                            }
                            .buttonStyle(.line)
                            .help(L.text("复制本机 \(L.catalogText(k["name"].str)) 的配置，或填一个密钥"))
                        }
                    }
                }
            }
        }
        // Read the runtime lines when the page opens; the global stream keeps them current.
        .task { await store.loadRuntimes() }
    }
}

struct AgentRow: View {
    let store: AppStore
    let agents: AgentsStore
    let agent: JSON
    let open: Bool
    let toggle: () -> Void

    private var id: String { agent["id"].str }
    private var name: String { agent["name"].str }
    private var runtime: JSON? { store.runtimes["runtimes"].array.first { $0["id"].str == agent["kind"].str } }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                HStack(spacing: 14) {
                    Face(Person(id: id, name: name, agentKind: agent["kind"].str), size: 28)
                    TwoLines(name, agent["summary"].str)
                    Spacer(minLength: 0)
                    status
                    DisclosureChevron(open: open)
                }
                .padding(.horizontal, 8).padding(.vertical, 12)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).hoverable(0)
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                VStack(alignment: .leading, spacing: 14) {
                    phase
                    facts
                    actions
                }
                .padding(.leading, 50).padding(.trailing, 8).padding(.top, 2).padding(.bottom, 18)
            }
        }
        .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
    }

    /// The server's word for where the Agent stands (`pill`), so it can't disagree with what the
    /// row opens on; in the color of what waits on the person when it does.
    private var status: some View {
        let (text, tone) = servedPill(agent["pill"])
        let waits = tone == .amber || tone == .red
        return Text(text).font(waits ? .ui(12, .semibold) : .note).foregroundStyle(waits ? Color.you : .dim).fixedSize()
    }

    /// What its phase needs, in the server's words (`phaseNote`): the sign-in under way, signing
    /// in, the check's steps, what its failure means, a first check.
    @ViewBuilder private var phase: some View {
        let note = agent["phaseNote"].str
        switch AgentPhase.of(agent) {
        case .loggingIn:
            VStack(alignment: .leading, spacing: 8) {
                Text(note).fixedSize(horizontal: false, vertical: true)
                if agent["loginLog"].truthy {
                    CodeBlock(text: agent["loginLog"].str, maxHeight: 160)
                    ForEach(agent["loginUrls"].strings, id: \.self) { u in
                        if let url = URL(string: u) { Link(u, destination: url).font(.note).underline().foregroundStyle(Color.ink) }
                    }
                }
            }
        case .loggedOut:
            Note(text: note, tone: .amber) {
                Button(L.text("登录")) { Task { await agents.login(id) } }.buttonStyle(.fill).controlSize(.small)
            }
        case .checking:
            CheckList(agent: agent)
        case .error:
            if let p = Problem(agent["problem"]) { ProblemNote(problem: p, store: store, here: .agents) }
        case .unchecked:
            Text(note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
        case .ok, nil:
            EmptyView()
        }
    }

    private var facts: some View {
        let using = store.employees.filter { $0.agent == id && !$0.archived }
        return Facts {
            Fact(L.text("能当负责人"), store.canLead(.agent(agent["id"].str)) ? L.text("能") : L.text("不能，只做别人派的活和对话"))
            if let runtime { Fact(L.text("运行组件")) { RuntimeFact(store: store, agents: agents, a: runtime) } }
            Fact(L.text("谁在用")) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(using.isEmpty ? L.text("还没有数字员工用它") : using.map(\.name).joined(separator: L.text("、")))
                        .fixedSize(horizontal: false, vertical: true)
                    Button(L.text("新建一位")) { store.newEmployee(agent: id) }.buttonStyle(.textLink).foregroundStyle(Color.dim)
                        .help(L.text("在这个 Agent 上新建数字员工"))
                }
            }
            Fact(L.text("额度")) { quota }
            Fact(L.text("额度用完时")) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(agent["standIn"].truthy ? L.text("换成 \(store.agent(agent["standIn"].str)?["name"].str ?? "")") : L.text("先问我"))
                    Button(L.text("更改")) { edit() }.buttonStyle(.textLink).foregroundStyle(Color.dim)
                }
            }
        }
    }

    /// Whether it ran out the last time it was used. When a quota comes back is not known, so the
    /// person says so, or the next reply does.
    // @project-doc docs/domains/20261031-run_lifecycle.md#quota
    @ViewBuilder private var quota: some View {
        if let at = agent["outOfQuotaAt"].double {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(L.text("上次用到时用完了（\(L.ago(at, L.nowMs()))）")).foregroundStyle(Color.you)
                Button(L.text("已经恢复")) { Task { await agents.quotaBack(id) } }.buttonStyle(.textLink)
                    .help(L.text("不再提示。之后用到时还是没有额度，会再告诉你"))
            }
        } else {
            Text(L.text("上次用到时没有问题"))
        }
    }

    private var actions: some View {
        HStack(spacing: 8) {
            if let login = agent["loginLine"]["menu"].string { Button(login) { Task { await agents.login(id) } } }
            Button(agent["checkedAt"].isNull ? L.text("检查") : L.text("重新检查")) { Task { await agents.checkAgent(id) } }
                .disabled(AgentPhase.of(agent) == .checking)
                .help(L.text("依次检查运行组件、凭据、启动、会话，再让它真回一句话"))
            Button(L.text("编辑"), action: edit)
            if let runtime { RuntimeVersions(agents: agents, a: runtime) }
            Button(L.text("删除…"), role: .destructive, action: remove)
        }
        .buttonStyle(.line).controlSize(.small)
    }

    private func edit() { store.editAgent(.existing(id)) }

    private func remove() {
        // Who loses their Agent, as the server says (`deleteNote`).
        guard confirm(L.text("删除「\(name)」和它的独立目录（包括登录凭据）？"), agent["deleteNote"].str, ok: L.text("删除")) else { return }
        Task {
            do { try await store.delete(.agents, id); store.show(L.text("已删除 \(name)")) } catch { await store.loadSetup(); store.fail(error) }
        }
    }
}

/// The steps of an agent's check as the service lists them (`checks`): each recorded one with how
/// it went, and while the check runs the ones still to come.
struct CheckList: View {
    let agent: JSON

    var body: some View {
        let steps = agent["checks"].array
        if !steps.isEmpty {
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 10, verticalSpacing: 5) {
                ForEach(Array(steps.enumerated()), id: \.offset) { _, st in
                    GridRow {
                        mark(CheckStepState(rawValue: st["state"].str)).frame(width: 14)
                        Text(st["step"].str).font(.ui(13, .medium))
                        Text(st["detail"].str).font(.note).foregroundStyle(Color.dim).lineLimit(3).truncationMode(.middle)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
        }
    }

    @ViewBuilder private func mark(_ state: CheckStepState?) -> some View {
        switch state {
        case .ok: Image(systemName: "checkmark").font(.system(size: 10, weight: .semibold)).foregroundStyle(Color.add)
        case .failed: Image(systemName: "xmark").font(.system(size: 10, weight: .semibold)).foregroundStyle(Color.del)
        case .running: ProgressView().controlSize(.mini)
        case .pending, nil: Image(systemName: "circle").font(.system(size: 9)).foregroundStyle(Color.faint)
        }
    }
}
