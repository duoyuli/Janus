import SwiftUI

// What the assistant judged on its own (docs/domains/20261202-assistant.md#judging): a message it
// told unasked or a list of what was held, today's counts beside the conversation, and 「它看到的事」.
// Every word, state and count is the server's (`seen`, `messages[].parts`); these only lay it out.
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// A message the assistant wrote unasked: what it tells (where it came from, the conclusion, the
/// words it rests on, the next step), or what was held for the person, listed by Janus.
struct AssistantTellCard: View {
    let store: AppStore
    let kind: String
    let parts: JSON

    var body: some View {
        let tone: Tone = kind == "digest" ? .amber : .violet
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Text(parts["head"].str).font(.caption.weight(.semibold)).foregroundStyle(tone.color)
                Text(parts["src"].str).font(.caption).foregroundStyle(.secondary)
            }
            if kind == "digest" {
                ForEach(Array(parts["items"].array.enumerated()), id: \.offset) { _, i in
                    Text(i["line"].str).font(.callout).textSelection(.enabled)
                }
                if let more = parts["more"].string {
                    Button(more) { store.assistantPage = .seen }.buttonStyle(.link).font(.caption)
                }
            } else {
                Text(parts["title"].str).font(.body.weight(.semibold)).textSelection(.enabled)
                Text(parts["fact"].str).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                if let next = parts["next"].string {
                    Text(next).font(.callout).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(10)
        .background(Color.card, in: RoundedRectangle(cornerRadius: 10))
        .overlay(alignment: .leading) { Rectangle().fill(tone.color).frame(width: 3).clipShape(RoundedRectangle(cornerRadius: 2)) }
        .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Color.line) }
    }
}

/// Today's counts of what came in to judge, under the todos, and the way to 「它看到的事」.
struct AssistantToday: View {
    let store: AppStore
    let seen: JSON

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionTitle(title: L.text("今天")) {
                Button(L.text("它看到的事 ›")) { store.assistantPage = .seen }.buttonStyle(.link)
            }
            HStack(spacing: 6) {
                ForEach(Array(seen["today"].array.enumerated()), id: \.offset) { _, t in
                    VStack(spacing: 2) {
                        Text(verbatim: "\(t["n"].int ?? 0)").font(.title3.weight(.semibold).monospacedDigit())
                        Text(t["label"].str).font(.caption).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity).padding(.vertical, 6)
                    .background(Color.card, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color.line))
                }
            }
            Text(seen["caption"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 「它看到的事」: every event of the last days and where it went, in the lists the server sorts them
/// into (each row's `group`): what waits, was told or was held; what was let be, folded into one
/// line until the person opens it; what was not handled.
struct AssistantSeen: View {
    let store: AppStore
    let view: JSON
    @Local private var filter = "main"

    var body: some View {
        let seen = view["seen"]
        let events = seen["events"].array
        let shown = events.filter { filter == "all" || $0["group"].str == filter }
        PageHeader(title: L.text("它看到的事"), subtitle: seen["note"].str)
        if let f = seen["failure"].string { Note(text: f, tone: .red) }
        Picker(L.text("看哪些"), selection: $filter) {
            ForEach(seen["filters"].array, id: \.self) { f in Text(f["label"].str).tag(f["key"].str) }
        }
        .pickerStyle(.segmented).labelsHidden().fixedSize()
        if shown.isEmpty { EmptyNote(seen["empty"].str) }
        VStack(spacing: 0) {
            ForEach(shown, id: \.["id"].str) { e in
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(e["at"].str).font(.callout.monospacedDigit()).foregroundStyle(.secondary).frame(width: 92, alignment: .leading)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(e["what"].str).textSelection(.enabled)
                        Text(e["app"].str).font(.caption).foregroundStyle(.secondary)
                        if !e["why"].str.isEmpty {
                            Text(e["why"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: 8)
                    VStack(alignment: .trailing, spacing: 4) {
                        let (text, tone) = servedPill(e["pill"])
                        Pill(text, tone)
                        if let m = e["message"].string {
                            Button(L.text("看消息")) {
                                store.assistantFocus = m
                                store.assistantPage = .home
                            }
                            .buttonStyle(.link).font(.caption)
                        }
                    }
                }
                .padding(.vertical, 8)
                Divider()
            }
        }
        if filter == "main", let line = seen["skippedLine"].string {
            HStack(spacing: 6) {
                Text(line).font(.callout).foregroundStyle(.secondary)
                Button(L.text("展开")) { filter = "skipped" }.buttonStyle(.link)
            }
        }
    }
}

/// Proactive judging, on the sources tab: the switch, and the quiet hours (Janus's time zone).
struct AssistantProactive: View {
    let store: AppStore
    let setup: JSON
    @Local private var from = ""
    @Local private var to = ""

    var body: some View {
        Card {
            SettingRow(title: L.text("来了事情就判断要不要告诉我"), detail: L.text("只看设成「主动判断」的应用。关掉后不再判断，排着的事全部作废，只写简报、只回答你"), font: .body) {
                Toggle(L.text("主动提醒"), isOn: Binding(get: { setup["proactive"].truthy }, set: { on in
                    if !on, !confirm(L.text("关掉主动提醒？"), L.text("不再判断来的事，排着的全部作废；简报和回答照常。"), ok: L.text("关掉")) { return }
                    Task { await store.setAssistantProactive(on) }
                }))
                    .toggleStyle(.switch).labelsHidden()
            }
            Divider()
            SettingRow(title: L.text("安静时段"), detail: L.text("按 Janus 的时区。这段时间来的事先留着，结束后列一份「留下的事」；两个时间相同就没有安静时段"), font: .body) {
                HStack(spacing: 6) {
                    TextField("22:00", text: $from).textFieldStyle(.roundedBorder).frame(width: 64).onSubmit(save)
                    Text(verbatim: "–")
                    TextField("08:00", text: $to).textFieldStyle(.roundedBorder).frame(width: 64).onSubmit(save)
                    Button(L.text("保存"), action: save).disabled(from == setup["quietFrom"].str && to == setup["quietTo"].str)
                }
            }
        }
        .onAppear(perform: reset)
        .onChange(of: setup) { reset() }
    }

    private func reset() {
        from = setup["quietFrom"].str
        to = setup["quietTo"].str
    }

    private func save() {
        Task { if !(await store.setAssistantQuiet(from: from, to: to)) { reset() } }
    }
}
