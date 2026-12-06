import SwiftUI

// What the steward judged on its own (docs/domains/20261206-steward_judging.md#judging): a message it
// told unasked or a list of what was held, and, on the notifications source's card, whether and
// when it judges. Every word and state is the server's (`setup`, `seen`, `messages[].parts`);
// these only lay it out.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward

/// A message the steward wrote unasked: what it tells (where it came from, the conclusion, the
/// words it rests on, the next step), or what was held for the person, listed by Janus.
struct StewardTellCard: View {
    let store: AppStore
    let kind: String
    let parts: JSON

    var body: some View {
        let tone: Tone = kind == "digest" ? .amber : .violet
        Card(padding: 10, spacing: 4) {
            HStack(spacing: 6) {
                Text(parts["head"].str).font(.caption.weight(.semibold)).foregroundStyle(tone.color)
                Text(parts["src"].str).font(.caption).foregroundStyle(.secondary)
            }
            if kind == "digest" {
                ForEach(Array(parts["items"].array.enumerated()), id: \.offset) { _, i in
                    Text(i["line"].str).font(.callout).textSelection(.enabled)
                }
                if let more = parts["more"].string {
                    Button(more) { store.showStewardContext(.sources) }.buttonStyle(.link).font(.caption)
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
        .overlay(alignment: .leading) { Rectangle().fill(tone.color).frame(width: 3).clipShape(RoundedRectangle(cornerRadius: 2)) }
    }
}

/// Proactive judging, in the notifications source's settings: when it judges (the server's
/// `seen.caption`), the switch, and the quiet hours (Janus's time zone).
struct StewardProactive: View {
    let store: AppStore
    let setup: JSON
    let caption: String
    @Local private var from = ""
    @Local private var to = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !caption.isEmpty {
                Text(caption).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            SettingRow(title: L.text("来了事情就判断要不要告诉我"), detail: L.text("只看设成「主动判断」的应用。关掉后不再判断，排着的事全部作废，只写简报、只回答你"), font: .body) {
                Toggle(L.text("主动提醒"), isOn: Binding(get: { setup["proactive"].truthy }, set: { on in
                    if !on, !confirm(L.text("关掉主动提醒？"), L.text("不再判断来的事，排着的全部作废；简报和回答照常。"), ok: L.text("关掉")) { return }
                    Task { await store.setStewardProactive(on) }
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
        Task { if !(await store.setStewardQuiet(from: from, to: to)) { reset() } }
    }
}
