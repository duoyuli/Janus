import SwiftUI

// The assistant and the person's teams (docs/domains/20261202-assistant.md#teams): how passing
// work on goes, which teams it may pass work to, the runs it passed on, the goals it drafted
// waiting for the person's go, and what those runs asked and delivered. Every word and state is
// the server's (`teams`, `messages[].parts`); these only lay it out.
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// The teams page of the toolbar: how it goes, step by step; each workspace with its three choices
/// (each change saves at once); and the runs passed on this week.
struct AssistantTeamsPage: View {
    let store: AppStore
    let teams: JSON

    var body: some View {
        PageHeader(title: L.text("与团队协作"), subtitle: L.text("你说一句，助理把事交给团队，团队的进展回到对话里"))
        SectionTitle(title: L.text("怎么协作"))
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
        let sent = teams["sent"].array
        SectionTitle(title: L.text("最近派出的"), count: sent.isEmpty ? nil : sent.count, subtitle: L.text("最近 7 天助理派出的任务，新的在前"))
        Card {
            if sent.isEmpty {
                Text(L.text("还没有派出过任务")).foregroundStyle(.secondary)
            }
            ForEach(Array(sent.enumerated()), id: \.element["run"].str) { i, r in
                if i > 0 { Divider() }
                Button { store.open(.run(r["run"].str)) } label: {
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(r["title"].str).lineLimit(1)
                            Text(verbatim: "\(r["team"].str) · \(r["via"].str) · \(r["at"].str)").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        Spacer(minLength: 8)
                        Pill(r["state"].str, Tone(rawValue: r["tone"].str) ?? .gray)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(L.text("打开任务"))
            }
        }
    }

    private var choices: some View {
        let options = teams["choices"].array
        return Card {
            let rows = teams["rows"].array
            if rows.isEmpty {
                Text(L.text("还没有工作区")).foregroundStyle(.secondary)
            }
            ForEach(Array(rows.enumerated()), id: \.element["id"].str) { i, w in
                if i > 0 { Divider() }
                let picked = options.first { $0["access"] == w["access"] }
                SettingRow(title: w["name"].str, detail: picked?["detail"].str ?? "") {
                    Picker(L.text("助理能不能把事交给「\(w["name"].str)」"), selection: Binding(
                        get: { w["access"].str },
                        set: { a in Task { await store.setAssistantTeam(w["id"].str, access: a) } }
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

/// What a team's run the assistant passed on asked or delivered, written by Janus: the team, what
/// it is, its words, and the run to open.
struct AssistantTeamCard: View {
    let store: AppStore
    let message: JSON

    var body: some View {
        let parts = message["parts"]
        // The message's first line names the team and the run: the card's head says it.
        let words = message["text"].str.split(separator: "\n", maxSplits: 1).dropFirst().first.map(String.init) ?? ""
        Card(padding: 10, spacing: 4) {
            HStack(spacing: 6) {
                Text(parts["head"].str).font(.caption.weight(.semibold)).foregroundStyle(Tone.blue.color)
                Text(parts["src"].str).font(.caption).foregroundStyle(.secondary)
            }
            Text(parts["title"].str).font(.body.weight(.semibold)).textSelection(.enabled)
            if !words.isEmpty {
                Text(words).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 10) {
                Button(parts["open"].str) { store.open(.run(parts["run"].str)) }.buttonStyle(.link).font(.caption)
                if let sent = parts["delivery"]["text"].string {
                    Text(sent).font(.caption).foregroundStyle(parts["delivery"]["ok"].truthy ? .secondary : Tone.amber.color)
                }
            }
        }
        .overlay(alignment: .leading) { Rectangle().fill(Tone.blue.color).frame(width: 3).clipShape(RoundedRectangle(cornerRadius: 2)) }
    }
}

/// A goal waiting for the person's go, as a line of the strip over the conversation: the team and
/// the goal, then send it, edit it first, or let it go.
struct AssistantDraftLine: View {
    let store: AppStore
    let draft: JSON

    var body: some View {
        HStack(spacing: 8) {
            Text(L.text("等你确认")).fontWeight(.semibold).foregroundStyle(Tone.amber.color)
            Text(draft["title"].str).lineLimit(1)
            Text(verbatim: "\(draft["team"].str) · \(draft["at"].str)").foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 8)
            Button(L.text("不用了")) { Task { await store.declineAssistantDraft(draft["id"].str) } }.controlSize(.small)
            Button(L.text("改一下")) { store.assistantGoalDraft = draft["id"].str }.controlSize(.small)
            Button(L.text("派出")) { Task { await store.sendAssistantDraft(draft["id"].str) } }
                .buttonStyle(.primary).controlSize(.small)
        }
        .padding(.horizontal, 12).padding(.vertical, 7)
        .help(draft["why"].str)
    }
}

/// A draft opened to read in full and edit before it goes: the goal as the assistant wrote it
/// (editable), the person's words and the background it adds, which go with it as they are.
struct AssistantDraftSheet: View {
    let store: AppStore
    let draft: JSON
    var answered: () -> Void = {}
    @Local private var goal = ""
    @Local private var busy = false

    var body: some View {
        SheetLayout(title: L.text("派给「\(draft["team"].str)」团队"), subtitle: draft["why"].str) {
            VStack(alignment: .leading, spacing: 10) {
                Text(L.text("目标")).font(.subheadline.weight(.semibold))
                TextEditor(text: $goal).font(.body).frame(minHeight: 120)
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Color.line))
                Text(L.text("你的原话")).font(.subheadline.weight(.semibold))
                Text(draft["words"].str).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                if !draft["context"].str.isEmpty {
                    Text(L.text("助理补充的背景")).font(.subheadline.weight(.semibold))
                    Text(draft["context"].str).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let hint = draft["hint"].string {
                    Text(hint).font(.caption).foregroundStyle(.secondary)
                }
            }
        } footer: {
            SheetActions(primary: L.text("派出"), busy: busy, disabled: goal.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                         secondary: (L.text("不用了"), { Task { busy = true; await store.declineAssistantDraft(draft["id"].str); busy = false; answered() } })) {
                Task { busy = true; await store.sendAssistantDraft(draft["id"].str, goal: goal); busy = false; answered() }
            }
        }
        .frame(minWidth: 560, idealWidth: 600, minHeight: 380, idealHeight: 480)
        .onAppear { goal = draft["goal"].str }
    }
}
