import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Settings › 手机访问: let phones on the local network and the tailnet reach Janus, pair a phone by
/// its QR code (a fresh one-time code each time it is shown, renewed before it expires) on the
/// address picked (the tailnet's first), open the web client in this Mac's browser already paired,
/// and unpair what was paired.
// @project-doc docs/architecture/20261217-macos_settings.md#phone_access
struct PhoneAccessView: View {
    let store: AppStore
    let devices: DevicesStore
    @Environment(\.openURL) private var openURL
    /// The code the QR code shows, read anew before it expires; a code that could not be made
    /// says why and is asked for again.
    @Local private var pairing: Loadable<JSON> = .idle
    /// Bumped by 「重试」 on the code: asks for one now.
    @Local private var codeAsks = 0
    @Local private var busy = false
    /// The address picked for the QR code, by its host; none: the first, the tailnet's when there is one.
    @Local private var picked: String?

    private var access: JSON { devices.phoneAccess.value ?? .null }
    private var on: Bool { access["enabled"].bool ?? false }
    private var listening: Bool { access["listening"].bool ?? false }
    /// The pairing links on the tailnet and the local network, the tailnet's first.
    private var links: [JSON] {
        listening ? (pairing.value?["links"].array ?? []).filter { PhoneNetwork.of($0) != .local } : []
    }
    /// The link the QR code opens.
    private var link: JSON? {
        links.first { Self.host($0) == picked } ?? links.first
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                SettingRow(title: L.text("允许局域网里的手机访问"),
                           detail: L.text("打开后，同一局域网或同一 Tailscale 里的手机扫码配对后能用 Janus 的 Web 版。局域网里是明文传输，只在家里、公司这类可信的网络上打开；在外面经 Tailscale 连回来，不要把端口转发到外网。")) {
                    Toggle(L.text("允许局域网里的手机访问"), isOn: Binding(get: { on }, set: { v in $busy.run { await devices.setPhoneAccess(v) } }))
                        .labelsHidden()
                        .toggleStyle(.switch)
                        .disabled(busy || devices.phoneAccess.value == nil)
                }
                if let problem = devices.phoneAccess.problem {
                    ProblemNote(problem: problem, store: store) { await devices.loadDevices() }
                }
                if let problem = Problem(access["problem"]) {
                    ProblemNote(problem: problem, store: store, here: .phoneAccess)
                }
                if listening {
                    qrSection
                }
                Divider()
                SettingRow(title: L.text("在这台 Mac 的浏览器里用"), detail: L.text("用默认浏览器打开 Web 版，并配对这个浏览器。")) {
                    AsyncButton(L.text("在浏览器中打开")) { await openInBrowser() }
                }
                Divider()
                Text(L.text("已配对的设备")).font(.headline)
                if devices.devices.isEmpty {
                    EmptyNote(L.text("还没有配对的设备"))
                } else {
                    VStack(spacing: 0) {
                        ForEach(Array(devices.devices.enumerated()), id: \.offset) { i, d in
                            if i > 0 { Divider() }
                            deviceRow(d)
                        }
                    }
                }
            }
            .padding(20)
        }
        .task { await devices.loadDevices() }
        .task(id: [listening, codeAsks] as [AnyHashable]) { await keepCodeFresh() }
    }

    private var qrSection: some View {
        HStack(alignment: .top, spacing: 22) {
            if let problem = pairing.problem {
                ProblemNote(problem: problem, store: store) { codeAsks += 1 }
                    .frame(width: 200)
            } else {
                Group {
                    if let link, let image = QRCode.image(link["url"].str) {
                        Image(nsImage: image)
                            .interpolation(.none)
                            .resizable()
                            .frame(width: 180, height: 180)
                            .accessibilityLabel(L.text("配对二维码"))
                    } else {
                        ProgressView().frame(width: 180, height: 180)
                    }
                }
                .padding(10)
                .background(Color.white, in: RoundedRectangle(cornerRadius: Radius.control))
            }
            VStack(alignment: .leading, spacing: 8) {
                Text(L.text("用手机的相机扫码")).font(.headline)
                Text(L.text("手机要和这台 Mac 在同一个局域网里，或者连着同一个 Tailscale。二维码只能用一次，几分钟后自动换一个。"))
                    .font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if links.count > 1 {
                    Picker(L.text("配对用的地址"), selection: Binding(get: { link.map(Self.host) ?? "" }, set: { picked = $0 })) {
                        // By value, not by index: the links change under the picker when the switch turns.
                        ForEach(links.map { (host: Self.host($0), label: Self.label($0)) }, id: \.host) { l in
                            Text(verbatim: l.label).tag(l.host)
                        }
                    }
                    .pickerStyle(.menu)
                    .labelsHidden()
                    .frame(maxWidth: 360, alignment: .leading)
                }
                if let link {
                    Text(verbatim: link["url"].str)
                        .font(.callout.monospaced())
                        .textSelection(.enabled)
                }
                Text(L.text("用哪个地址配对，手机以后就从那个地址打开 Janus。Tailscale 的地址在家里和外面都能用。"))
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func deviceRow(_ d: JSON) -> some View {
        let now = L.nowMs()
        return HStack(spacing: 12) {
            Image(systemName: "iphone").foregroundStyle(.secondary).frame(width: 18)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: d["name"].str)
                Text(L.text("配对于 \(L.ago(d["createdAt"].double ?? 0, now)) · 最近使用 \(L.ago(d["lastSeenAt"].double ?? 0, now))"))
                    .font(.caption).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            Button(L.text("取消配对")) { Task { await devices.revokeDevice(d["id"].str) } }
        }
        .padding(.vertical, 8)
    }

    /// While the network listener runs, show a fresh code, and a new one shortly before it expires.
    /// A code that could not be made says why, and is asked for again a while later (or on 「重试」).
    private func keepCodeFresh() async {
        guard listening else { pairing = .idle; return }
        var failures = 0
        while !Task.isCancelled {
            guard let read = await Loadable.read(L.text("没拿到配对码"), { try await devices.newPairing() }) else { return }
            pairing = read
            let wait: Duration
            if let p = read.value {
                failures = 0
                wait = .milliseconds(max(5_000, (p["expiresAt"].double ?? 0) - L.nowMs() - 20_000))
            } else {
                failures += 1
                wait = Backoff().delay(after: failures)
            }
            do { try await Task.sleep(for: wait) } catch { return }
        }
    }

    /// Open the web client in the default browser on this Mac's own address, with a code to pair it.
    private func openInBrowser() async {
        do {
            let p = try await devices.newPairing()
            if let url = p["urls"].array.last?.string.flatMap(URL.init(string:)) {
                openURL(url)
            }
        } catch { store.fail(error, context: L.text("打不开浏览器里的 Web 版")) }
    }

    /// A link's host (its address), which stays while the code in it changes.
    static func host(_ link: JSON) -> String { URL(string: link["url"].str)?.host ?? link["url"].str }

    /// A link as the picker names it: its network, then its address.
    static func label(_ link: JSON) -> String {
        let network = PhoneNetwork.of(link) == .tailscale ? "Tailscale" : L.text("局域网")
        return "\(network) · \(host(link))"
    }
}
