import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Settings › 管家 › 聊天渠道: the chat apps the person can talk to the steward in, a tab each, each connected
/// on its own (the server's `channels` view: their order, which is in sight at first, and every mark and line).
struct StewardChannels: View {
    let store: AppStore
    let steward: StewardStore
    /// The view's `channels`.
    let channels: JSON
    /// What they filled in for each, here so that another tab can be looked at meanwhile.
    @Local private var drafts: [String: ChannelDraft] = [:]

    var body: some View {
        let rows = channels["rows"].array, tab = steward.stewardPanels.channelTab ?? channels["first"].str
        VStack(alignment: .leading, spacing: 0) {
            Segmented(rows.map { $0["id"].str }, selection: Binding(get: { tab }, set: { steward.stewardPanels.channelTab = $0 }), label: L.text("聊天渠道"), mark: { id in
                let mark = row(id)["mark"]
                return mark.isNull ? nil : SegmentMark(mark.tone(), mark["label"].str)
            }) { row($0)["name"].str }
                .padding(.top, 6)
            if let w = rows.first(where: { $0["id"].str == tab }) {
                StewardChannel(store: store, steward: steward, w: w, draft: Binding(get: { drafts[tab] ?? ChannelDraft() }, set: { drafts[tab] = $0 })).id(tab)
            }
            let push = channels["push"]
            if !push.isNull {
                SettingsRow(push["label"].str, push["line"].str) {
                    let choices = push["choices"].array.map { ($0["value"].str, $0["label"].str) }
                    if choices.isEmpty {
                        Text(push["name"].str).foregroundStyle(Color.dim)
                    } else {
                        Choice(label: push["label"].str, choices: choices, picked: push["value"].str, look: .field) { c in
                            Task { await steward.setPushChannel(c) }
                        }
                    }
                }
            }
        }
        // It stays where it was as they came, whatever becomes of any of them, until they pick another.
        .onAppear { steward.stewardPanels.channelTab = tab }
        .onDisappear { steward.stewardPanels.channelTab = nil }
        .onChange(of: rows.map(ChannelState.of)) { before, now in
            for (w, (was, state)) in zip(rows, zip(before, now)) where was != state { moved(w["id"].str, to: state) }
        }
    }

    private func row(_ id: String) -> JSON { channels["rows"].array.first { $0["id"].str == id } ?? .null }

    /// Connecting `channel` got further, or it was let go: what was open under it is done with.
    private func moved(_ channel: String, to state: ChannelState) {
        steward.stewardPanels.channelOpen.remove(channel)
        drafts[channel]?.code = ""
        // Kept while it did not connect: tried again, it need not be filled in again.
        if state == .connected { (steward.stewardPanels.channelWay[channel], drafts[channel]) = (nil, nil) }
    }
}

/// What the person filled in to connect a chat app.
private struct ChannelDraft {
    /// For the way to connect it they chose (`ways`), by each line's key.
    var given: [String: String] = [:]
    /// The number the phone shows.
    var code = ""
}

/// One chat app: connect a bot of the person's to the steward. Where it stands (not connected,
/// scanning, a number to type, an account to confirm, connected, lapsed), every line and every button's words
/// come from the server; the app draws the QR code from what the server gives and sends what the person fills in.
private struct StewardChannel: View {
    let store: AppStore
    let steward: StewardStore
    /// Its row of the view's `channels`.
    let w: JSON
    @Binding var draft: ChannelDraft
    @Local private var id = UUID()
    @Environment(\.openURL) private var openURL
    @Environment(\.copy) private var copy

    private var channel: String { w["id"].str }
    /// The person chose to connect it: what to know before is shown, with the button that says they read it.
    private var open: Bool { steward.stewardPanels.channelOpen.contains(channel) }

    var body: some View {
        let state = ChannelState.of(w)
        VStack(alignment: .leading, spacing: 14) {
            if state != .binding, let p = Problem(w["problem"]) {
                // One still connected goes on by itself, and connecting it again is refused.
                if state == .connected { ProblemNote(problem: p, store: store) } else { ProblemNote(problem: p, store: store) { await again() } }
            }
            HStack(spacing: 20) {
                TwoLines(w["title"].str, w["line"].str)
                Spacer(minLength: 0)
                HStack(spacing: 8) {
                    switch state {
                    case .off: begin
                    case .binding: Button(w["cancel"].str) { Task { await steward.cancelChannel(channel) } }.buttonStyle(.line)
                    case .connected: disconnect
                    case .lapsed:
                        if open { close }
                        disconnect
                    }
                }
                .controlSize(.small)
            }
            switch state {
            case .off:
                if open {
                    lines(w["intro"].strings)
                    connecting
                }
            case .binding: binding(w["binding"])
            case .connected: EmptyView()
            case .lapsed: if open { connecting }
            }
        }
        .rowGround()
    }

    /// The way to connect it they chose, the plain one until they do.
    private var way: JSON? {
        let ways = w["ways"].array
        return ways.first { $0["id"].str == steward.stewardPanels.channelWay[channel] } ?? ways.first
    }

    /// Connect again after it did not, the way they chose: with something to fill in first, that is shown.
    private func again() async {
        if let way, !way["inputs"].array.isEmpty {
            steward.stewardPanels.channelOpen.insert(channel)
        } else {
            await steward.connectChannel(channel)
        }
    }

    /// Connecting: what to know and to do is opened under it.
    @ViewBuilder private var begin: some View {
        if open {
            close
        } else {
            let label = w["open"].str, act = { _ = steward.stewardPanels.channelOpen.insert(channel) }
            Button(label, action: act).buttonStyle(.line).probedButton(label, id: id, action: act)
        }
    }

    private var close: some View {
        Button(w["cancel"].str) { steward.stewardPanels.channelOpen.remove(channel) }.buttonStyle(.line)
    }

    /// The way to connect it: how to come by what it asks for, the lines to fill in, the button that begins, and
    /// the other ways there are.
    @ViewBuilder private var connecting: some View {
        if let now = way {
            let inputs = now["inputs"].array
            if !now["guide"].strings.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(now["guide"].strings, id: \.self) { Text($0).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
                }
                // Some steps name what is pasted elsewhere (a command, a permission).
                .textSelection(.enabled)
                .frame(maxWidth: 620, alignment: .leading)
            }
            ForEach(inputs, id: \.["key"].str) { i in
                FormField(i["label"].str) { input(i) }.frame(maxWidth: 420, alignment: .leading)
            }
            HStack(spacing: 8) {
                AsyncButton(now["button"].str) {
                    let keys = inputs.map { $0["key"].str }
                    await steward.connectChannel(channel, way: now["id"].str, given: draft.given.filter { keys.contains($0.key) })
                }
                .buttonStyle(.primary)
                .disabled(inputs.contains { $0["choices"].array.isEmpty && typed($0["key"].str).isEmpty })
                ForEach(w["ways"].array.filter { $0["id"].str != now["id"].str }, id: \.["id"].str) { other in
                    Button(other["name"].str) { steward.stewardPanels.channelWay[channel] = other["id"].str }.buttonStyle(.line)
                }
            }
        }
    }

    private func typed(_ key: String) -> String { (draft.given[key] ?? "").trimmingCharacters(in: .whitespacesAndNewlines) }

    @ViewBuilder private func input(_ i: JSON) -> some View {
        let key = i["key"].str
        let text = Binding(get: { draft.given[key] ?? "" }, set: { draft.given[key] = $0 })
        let choices = i["choices"].array.map { ($0["value"].str, $0["label"].str) }
        if !choices.isEmpty {
            Choice(label: i["label"].str, choices: choices, picked: draft.given[key] ?? choices[0].0, look: .field) { draft.given[key] = $0 }
        } else if i["secret"].truthy {
            SecureField(i["placeholder"].str, text: text).field()
        } else {
            TextField(i["placeholder"].str, text: text).field()
        }
    }

    private var disconnect: some View {
        Button(w["disconnect"].str) {
            let c = w["confirm"]
            guard confirm(c["title"].str, c["text"].str, ok: c["ok"].str) else { return }
            Task { await steward.disconnectChannel(channel) }
        }
        .buttonStyle(.line)
    }

    private func lines(_ lines: [String]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(lines, id: \.self) { Text($0).fixedSize(horizontal: false, vertical: true) }
        }
        .font(.note).foregroundStyle(Color.faint)
        .frame(maxWidth: 620, alignment: .leading)
    }

    /// Binding: what to scan, open or send and what comes next, the field for the phone's number, or the account to
    /// confirm.
    @ViewBuilder private func binding(_ b: JSON) -> some View {
        let step = ChannelStep(rawValue: b["step"].str)
        if step == .confirm {
            AsyncButton(b["who"]["confirm"].str) { await steward.confirmChannel(channel) }.buttonStyle(.primary)
        } else if step == .code {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    TextField(b["codePlaceholder"].str, text: $draft.code).font(.heading.monospacedDigit()).field().frame(width: 140).onSubmit(submit)
                    Button(w["submit"].str, action: submit).buttonStyle(.primary)
                        .disabled(draft.code.trimmingCharacters(in: .whitespaces).isEmpty)
                }
                lines([b["codeHint"].str])
            }
        } else {
            HStack(alignment: .top, spacing: 18) {
                // Words to send alone need no code.
                if b["qr"].string != nil || b["say"].isNull {
                    Group {
                        if let qr = b["qr"].string, let image = QRCode.image(qr) {
                            Image(nsImage: image).interpolation(.none).resizable().accessibilityLabel(b["qrLabel"].str)
                        } else {
                            ProgressView()
                        }
                    }
                    .frame(width: 168, height: 168)
                    .padding(8)
                    // A phone reads a code only on white, whatever the appearance.
                    .background(Color.white, in: RoundedRectangle(cornerRadius: Radius.field))
                }
                VStack(alignment: .leading, spacing: 8) {
                    if let say = b["say"]["text"].string {
                        HStack(spacing: 8) {
                            Text(say).font(.heading.monospacedDigit()).textSelection(.enabled)
                            Button(L.text("复制")) { copy(say) }.buttonStyle(.line)
                        }
                        .accessibilityLabel(b["say"]["label"].str)
                    }
                    if let link = b["link"]["url"].string.flatMap(URL.init(string:)) {
                        Button(b["link"]["label"].str) { openURL(link) }.buttonStyle(.line)
                    }
                    ForEach(b["steps"].strings, id: \.self) { Text($0).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
                }
            }
        }
    }

    private func submit() {
        let c = draft.code.trimmingCharacters(in: .whitespaces)
        guard !c.isEmpty else { return }
        draft.code = ""
        Task { await steward.channelPin(channel, c) }
    }
}
