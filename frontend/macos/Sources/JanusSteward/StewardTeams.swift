import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// The steward's handoffs (docs/domains/20261206-steward_projects.md#teams, #chats): how handing work
// off goes, which teams it may hand work to, the runs it dispatched and the chats it started, the
// goals it drafted waiting for the person's go, and what those runs and chats said back. Every
// word and state is the server's (`teams`, `messages[].parts`); these only lay it out.

/// The handoffs page of the toolbar: how it goes, step by step; each team with its choices (each
/// change saves at once); whether the other runs are told too; and the runs dispatched and the
/// chats started this week.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_handoffs
struct StewardTeamsPage: View {
    let store: AppStore
    let steward: StewardStore
    let teams: JSON

    var body: some View {
        PageHeader(title: L.text("转交"), subtitle: L.text("你说一句，管家把事转交给团队或一个对话，进展回到管家这里"))
        SectionTitle(title: L.text("怎么转交"))
        Card {
            let steps = teams["flow"].array
            ForEach(Array(steps.enumerated()), id: \.offset) { i, step in
                if i > 0 { Divider() }
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(verbatim: "\(i + 1)")
                        .font(.callout.weight(.semibold).monospacedDigit()).foregroundStyle(Color.accent)
                        .frame(width: 18, alignment: .trailing)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(step["title"].str).font(.callout.weight(.semibold))
                        Text(step["detail"].str).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 0)
                }
            }
        }
        SectionTitle(title: L.text("哪些团队可以协作"), subtitle: teams["note"].str)
        choices
        Card { StewardSwitch(steward: steward, key: "otherRuns", setting: teams["otherRuns"]) }
        let dispatched = teams["dispatched"].array
        SectionTitle(title: L.text("最近转交的"), count: dispatched.isEmpty ? nil : dispatched.count, subtitle: teams["dispatchedNote"].str)
        Card {
            if dispatched.isEmpty {
                Text(L.text("还没有转交过")).foregroundStyle(.secondary)
            }
            ForEach(Array(dispatched.enumerated()), id: \.element["at"].str) { i, r in
                if i > 0 { Divider() }
                Button { openDispatched(r) } label: {
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(r["title"].str).lineLimit(1)
                            Text(verbatim: "\(r["to"].str) · \(r["via"].str) · \(r["at"].str)").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        Spacer(minLength: 8)
                        Pill(r["state"].str, r.tone())
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(r["solo"].string == nil ? L.text("打开任务") : L.text("打开对话"))
            }
        }
    }

    private func openDispatched(_ r: JSON) {
        if let solo = r["solo"].string { store.open(.solo(solo)) } else { store.open(.run(r["run"].str)) }
    }

    private var choices: some View {
        let options = teams["choices"].array
        return Card {
            let rows = teams["rows"].array
            if rows.isEmpty {
                Text(L.text("还没有团队")).foregroundStyle(.secondary)
            }
            ForEach(Array(rows.enumerated()), id: \.element["id"].str) { i, w in
                if i > 0 { Divider() }
                let picked = options.first { $0["access"] == w["access"] }
                SettingRow(title: w["name"].str, detail: picked?["detail"].str ?? "") {
                    Picker(L.text("管家能不能把事交给「\(w["name"].str)」"), selection: Binding(
                        get: { w["access"].str },
                        set: { a in Task { await steward.setStewardTeam(w["id"].str, access: a) } }
                    )) {
                        ForEach(options, id: \.["access"].str) { c in Text(c["label"].str).tag(c["access"].str) }
                    }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
                }
                .help(w["path"].str)
            }
        }
    }
}

/// What a team's run the steward dispatched asked or delivered, or what a chat it started said,
/// written by Janus: the team or the chat, what it is, its words, and the run or the chat to open.
struct StewardTeamCard: View {
    let store: AppStore
    let message: JSON

    var body: some View {
        let parts = message["parts"]
        let words = parts["words"].str
        Card(padding: 10, spacing: 4) {
            HStack(spacing: 6) {
                Text(parts["head"].str).font(.caption.weight(.semibold)).foregroundStyle(Tone.blue.color)
                Text(parts["src"].str).font(.caption).foregroundStyle(.secondary)
            }
            // Several caught up at once in one message have no one title, nor one page to open.
            if !parts["title"].str.isEmpty {
                Text(parts["title"].str).font(.body.weight(.semibold)).textSelection(.enabled)
            }
            if !words.isEmpty {
                Text(words).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 10) {
                if let open = parts["open"].string {
                    Button(open) {
                        if let solo = parts["solo"].string { store.open(.solo(solo)) } else { store.open(.run(parts["run"].str)) }
                    }
                    .buttonStyle(.link).font(.caption)
                }
                if let sent = parts["delivery"]["text"].string {
                    Text(sent).font(.caption).foregroundStyle(parts["delivery"]["ok"].truthy ? .secondary : Tone.amber.color)
                }
            }
        }
        .overlay(alignment: .leading) { Rectangle().fill(Tone.blue.color).frame(width: 3).clipShape(Capsule()) }
    }
}

/// A goal waiting for the person's go, as a line of the strip over the conversation: where it goes
/// and the goal, then send it, edit it first, or let it go.
struct StewardDraftLine: View {
    let steward: StewardStore
    let draft: JSON

    var body: some View {
        HStack(spacing: 8) {
            Text(L.text("等你确认")).fontWeight(.semibold).foregroundStyle(Tone.amber.color)
            Text(draft["title"].str).lineLimit(1)
            Text(verbatim: "\(draft["to"].str) · \(draft["at"].str)").foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 8)
            Button(L.text("不用了")) { Task { await steward.declineStewardDraft(draft["id"].str) } }.controlSize(.small)
            Button(L.text("改一下")) { steward.stewardGoalDraft = draft["id"].str }.controlSize(.small)
            Button(L.text("派出")) { Task { await steward.dispatchStewardDraft(draft["id"].str) } }
                .buttonStyle(.primary).controlSize(.small)
        }
        .padding(.horizontal, 12).padding(.vertical, 7)
    }
}

/// A draft opened to read in full and edit before it goes: the goal as the steward wrote it
/// (editable), for a chat the folder it works in and who it is with (both may be changed), the
/// person's words and the background it adds, which go with it as they are.
package struct StewardDraftSheet: View {
    let store: AppStore
    let steward: StewardStore
    let draft: JSON
    /// The handoffs page: the folders a chat's draft offers.
    let teams: JSON
    var answered: () -> Void = {}
    @Local private var goal = ""
    @Local private var project = ""
    @Local private var with: ChatWith = .none
    @Local private var busy = false

    package init(store: AppStore, steward: StewardStore, draft: JSON, teams: JSON, answered: @escaping () -> Void = {}) {
        self.store = store
        self.steward = steward
        self.draft = draft
        self.teams = teams
        self.answered = answered
    }

    package var body: some View {
        SheetLayout(title: draft["sheetTitle"].str, subtitle: draft["at"].str) {
            VStack(alignment: .leading, spacing: 10) {
                if draft["chat"].exists {
                    StewardChatPlace(store: store, project: $project, with: $with, offered: teams["projects"].array, ownFolder: teams["ownFolder"].str)
                }
                Text(L.text("目标")).font(.subheadline.weight(.semibold))
                TextEditor(text: $goal).font(.body).frame(minHeight: 120)
                    .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line))
                Text(L.text("你的原话")).font(.subheadline.weight(.semibold))
                Text(draft["words"].str).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                if !draft["context"].str.isEmpty {
                    Text(L.text("管家补充的背景")).font(.subheadline.weight(.semibold))
                    Text(draft["context"].str).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let hint = draft["hint"].string {
                    Text(hint).font(.caption).foregroundStyle(.secondary)
                }
            }
        } footer: {
            SheetActions(primary: L.text("派出"), busy: busy, disabled: goal.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                         secondary: (L.text("不用了"), { $busy.run { await steward.declineStewardDraft(draft["id"].str); answered() } })) {
                $busy.run {
                    await steward.dispatchStewardDraft(draft["id"].str, goal: goal, chat: draft["chat"].exists ? (project, with) : nil)
                    answered()
                }
            }
        }
        .frame(minWidth: 560, idealWidth: 600, minHeight: 380, idealHeight: 480)
        .onAppear {
            goal = draft["goal"].str
            project = draft["chat"]["project"].str
            with = draft["chat"]["employee"].string.map(ChatWith.employee) ?? draft["chat"]["agent"].string.map(ChatWith.agent) ?? .none
        }
    }
}

/// Where a chat the steward starts works and who it is with, each a menu: the folder among a new
/// empty one, those offered (`offered`, the server's `projects`) and any the person picks; an
/// Agent itself or a digital employee. A draft's sheet and a follow-up's both use it.
struct StewardChatPlace: View {
    let store: AppStore
    @Binding var project: String
    @Binding var with: ChatWith
    let offered: [JSON]
    /// What a new empty folder is called.
    let ownFolder: String

    var body: some View {
        let folderName = project.isEmpty ? ownFolder
            : offered.first { $0["path"].str == project }?["name"].str ?? (project as NSString).lastPathComponent
        let whoName: String = switch with {
        case .agent(let id): store.agents.first { $0["id"].str == id }?["name"].str ?? id
        case .employee(let id): store.employees.first { $0.id == id }?.name ?? id
        case .none: L.text("选一个")
        }
        Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 8) {
            GridRow {
                Text(L.text("在哪里做")).font(.subheadline.weight(.semibold))
                Menu(folderName) {
                    Button(ownFolder) { project = "" }
                    if !offered.isEmpty {
                        Section(L.text("对话过的项目和团队的文件夹")) {
                            ForEach(offered, id: \.["path"].str) { p in
                                Button(p["name"].str) { project = p["path"].str }.help(p["path"].str)
                            }
                        }
                    }
                    Divider()
                    Button(L.text("选择文件夹…")) {
                        if let url = chooseFolder(prompt: L.text("在这里做"), start: project) { project = url.path }
                    }
                }
                .fixedSize()
                .help(project.isEmpty ? L.text("对话在一个新的空目录里做") : project)
            }
            GridRow {
                Text(L.text("和谁")).font(.subheadline.weight(.semibold))
                Menu(whoName) {
                    Section(L.text("Agent")) {
                        ForEach(store.agents, id: \.self) { c in
                            Button(c["name"].str) { with = .agent(c["id"].str) }
                                .disabled(c["unavailable"].string != nil)
                        }
                    }
                    ForEach(store.employeeSections, id: \.group) { section in
                        Section(section.group.isEmpty ? L.text("数字员工") : L.text("数字员工 · \(AppStore.groupTitle(section.group))")) {
                            ForEach(section.employees, id: \.id) { employee in
                                Button(employee.name) { with = .employee(employee.id) }
                                    .disabled(employee.unavailable != nil)
                            }
                        }
                    }
                }
                .fixedSize()
                .help(L.text("Agent 本身用你上次对话时的模型和设置；数字员工用它自己的"))
            }
        }
    }
}
