import SwiftUI

/// Settings › 助理 › 微信: connect the person's WeChat ClawBot to the assistant. Where it stands
/// (not connected, scanning, a number to type, connected, lapsed), every line and every button's
/// words come from the server's `weixin` view; the app draws the QR code from what the server
/// gives and sends what the person types.
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct AssistantWeixin: View {
    let store: AppStore
    /// The view's `weixin`.
    let w: JSON
    @Local private var code = ""

    var body: some View {
        Card(spacing: 12) {
            HStack(spacing: 8) {
                Circle().fill(dot).frame(width: 8, height: 8)
                Text(w["title"].str).font(.headline)
            }
            if !w["line"].str.isEmpty {
                Text(w["line"].str).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            switch w["state"].str {
            case "binding": binding(w["binding"])
            case "connected": connected
            case "lapsed": lapsed
            default: off
            }
        }
        if w["state"].str == "connected" || w["state"].str == "lapsed" {
            SectionTitle(title: w["about"]["title"].str)
            Text(w["about"]["text"].str).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var dot: Color {
        switch w["state"].str {
        case "connected": .weixin
        case "lapsed": .orange
        case "binding": .accent
        default: .secondary
        }
    }

    /// Not connected: what connecting means, then the button that says the person read it.
    private var off: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(w["intro"].array, id: \.self) { line in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(verbatim: "•").foregroundStyle(.secondary)
                        Text(line.str).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .font(.callout)
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.soft, in: RoundedRectangle(cornerRadius: 9))
            error
            Button(w["button"].str) { Task { await store.connectWeixin() } }.buttonStyle(.primary)
        }
    }

    @ViewBuilder private var error: some View {
        if let e = w["error"].string {
            Label(e, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Binding: the code to scan and what comes next, or the field for the phone's number.
    @ViewBuilder private func binding(_ b: JSON) -> some View {
        if b["step"].str == "code" {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    TextField(b["codePlaceholder"].str, text: $code)
                        .textFieldStyle(.roundedBorder).font(.title3.monospacedDigit()).frame(width: 140)
                        .onSubmit(submit)
                    Button(w["submit"].str, action: submit).buttonStyle(.primary)
                        .disabled(code.trimmingCharacters(in: .whitespaces).isEmpty)
                    Button(w["cancel"].str) { Task { await store.cancelWeixin() } }
                }
                Text(b["codeHint"].str).font(.caption).foregroundStyle(.secondary)
            }
        } else {
            HStack(alignment: .top, spacing: 18) {
                Group {
                    if let qr = b["qr"].string, let image = QRCode.image(qr) {
                        Image(nsImage: image).interpolation(.none).resizable().frame(width: 168, height: 168)
                            .accessibilityLabel(b["qrLabel"].str)
                    } else {
                        ProgressView().frame(width: 168, height: 168)
                    }
                }
                .padding(8)
                .background(Color.white, in: RoundedRectangle(cornerRadius: 8))
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(b["steps"].array, id: \.self) { s in
                        Text(verbatim: "· \(s.str)").font(.callout).foregroundStyle(.secondary)
                    }
                    Button(w["cancel"].str) { Task { await store.cancelWeixin() } }.padding(.top, 4)
                }
            }
        }
    }

    private func submit() {
        let c = code.trimmingCharacters(in: .whitespaces)
        guard !c.isEmpty else { return }
        code = ""
        Task { await store.weixinPin(c) }
    }

    private func disconnect() {
        let c = w["confirm"]
        guard confirm(c["title"].str, c["text"].str, ok: c["ok"].str) else { return }
        Task { await store.disconnectWeixin() }
    }

    private var connected: some View {
        VStack(alignment: .leading, spacing: 12) {
            KV(rows: w["rows"].array.map { ($0["label"].str, $0["value"].str) })
            Button(w["disconnect"].str, role: .destructive, action: disconnect)
        }
    }

    private var lapsed: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let note = w["note"].string { Text(note).font(.callout).foregroundStyle(.secondary) }
            error
            HStack {
                Button(w["button"].str) { Task { await store.connectWeixin() } }.buttonStyle(.primary)
                Button(w["disconnect"].str, role: .destructive, action: disconnect)
            }
        }
    }
}

/// Under a message of the conversation: the person's from WeChat is marked so, and an answer to
/// WeChat says whether it went back, both in the server's words.
struct AssistantMessageVia: View {
    let message: JSON

    var body: some View {
        if let via = message["viaLabel"].string {
            Text(via).font(.caption.weight(.semibold)).foregroundStyle(Color.weixin)
                .padding(.horizontal, 6).padding(.vertical, 1)
                .background(Color.weixin.opacity(0.12), in: RoundedRectangle(cornerRadius: 5))
        }
        let d = message["delivery"]
        if let text = d["text"].string {
            Label(text, systemImage: d["ok"].truthy ? "checkmark" : "exclamationmark.circle")
                .font(.caption).foregroundStyle(d["ok"].truthy ? Color.secondary : Color.orange)
        }
    }
}
