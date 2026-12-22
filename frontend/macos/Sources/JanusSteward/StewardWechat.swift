import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Settings › 管家 › 微信: connect the person's WeChat ClawBot to the steward. Where it stands
/// (not connected, scanning, a number to type, connected, lapsed), every line and every button's
/// words come from the server's `wechat` view; the app draws the QR code from what the server
/// gives and sends what the person types.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_settings
struct StewardWechat: View {
    let store: AppStore
    let steward: StewardStore
    /// The view's `wechat`.
    let w: JSON
    @Local private var code = ""

    var body: some View {
        let state = WechatState.of(w)
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 20) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    if state.linked { Circle().fill(w.tone().color).frame(width: 7, height: 7).accessibilityHidden(true) }
                    TwoLines(w["title"].str, w["line"].str)
                }
                Spacer(minLength: 0)
                HStack(spacing: 8) {
                    switch state {
                    case .off: connect
                    case .binding: Button(w["cancel"].str) { Task { await steward.cancelWechat() } }.buttonStyle(.line)
                    case .connected: disconnect
                    case .lapsed: connect; disconnect
                    }
                }
                .controlSize(.small)
            }
            if state != .binding, let p = Problem(w["problem"]) {
                ProblemNote(problem: p, store: store) { await steward.connectWechat() }
            }
            switch state {
            case .off: lines(w["intro"].strings)
            case .binding: binding(w["binding"])
            case .connected, .lapsed:
                if let note = w["note"].string { lines([note]) }
                Labelled(rows: w["rows"].array.map { ($0["label"].str, $0["value"].str) }).font(.note)
                lines([w["about"]["text"].str, w["otherRuns"].str])
            }
        }
        .settingLine()
    }

    private var connect: some View {
        AsyncButton(w["button"].str) { await steward.connectWechat() }.buttonStyle(.primary)
    }

    private var disconnect: some View {
        Button(w["disconnect"].str) {
            let c = w["confirm"]
            guard confirm(c["title"].str, c["text"].str, ok: c["ok"].str) else { return }
            Task { await steward.disconnectWechat() }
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

    /// Binding: the code to scan and what comes next, or the field for the phone's number.
    @ViewBuilder private func binding(_ b: JSON) -> some View {
        if WechatStep(rawValue: b["step"].str) == .code {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    TextField(b["codePlaceholder"].str, text: $code).font(.heading.monospacedDigit()).field().frame(width: 140).onSubmit(submit)
                    Button(w["submit"].str, action: submit).buttonStyle(.primary)
                        .disabled(code.trimmingCharacters(in: .whitespaces).isEmpty)
                }
                lines([b["codeHint"].str])
            }
        } else {
            HStack(alignment: .top, spacing: 18) {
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
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(b["steps"].strings, id: \.self) { Text($0).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
                }
            }
        }
    }

    private func submit() {
        let c = code.trimmingCharacters(in: .whitespaces)
        guard !c.isEmpty else { return }
        code = ""
        Task { await steward.wechatPin(c) }
    }
}
