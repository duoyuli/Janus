import Foundation
import JanusBase
import JanusState
import JanusWire

/// Who and what reaches this Mac: 手机访问 (the switch that lets phones on the local network reach
/// Janus, pairing codes for the QR code, the browsers and phones already paired) and 本机环境 (what
/// of the person's home folder agents and MCP servers do not see). Only this app may turn the
/// switch or make a code (docs/operations/20261206-security_network.md#paired_devices).
@Observable @MainActor
package final class DevicesStore {
    let root: AppStore
    let api: API

    /// The phone access switch and the paired devices, once the settings page showed them.
    package var phoneAccess: Loadable<JSON> = .idle
    package var devices: [JSON] = []
    /// What of the person's home agents do not see, as the settings page last read it.
    package var hostEnv: Loadable<JSON> = .idle
    /// The last command tried as the person and as an agent (`tryOnHost`).
    package var hostTry: JSON?

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    /// Read the switch and the paired devices.
    func loadDevices() async {
        await root.load(self, \.phoneAccess, "/api/phone-access", context: L.text("读取手机访问失败")) { $0 }
        await root.refresh(self, \.devices, "/api/devices", context: L.text("读取已配对的设备失败")) { $0.array }
    }

    /// Turn phone access on or off; the listener starts or stops at once.
    func setPhoneAccess(_ on: Bool) async {
        if let r = await root.mutate(.put, "/api/phone-access", ["enabled": JSON(on)], failed: L.text("切换手机访问失败")) { phoneAccess = .loaded(r) }
    }

    /// A new one-time pairing code with the links to open it at (`{code, expiresAt, urls}`).
    func newPairing() async throws -> JSON {
        try await api.post("/api/devices/pairing")
    }

    /// Unpair a device: its cookie stops working at once.
    func revokeDevice(_ id: String) async {
        await root.mutate(.delete, "/api/devices/\(API.q(id))", failed: L.text("取消配对失败"), then: loadDevices)
    }

    /// Read the hidden list.
    package func loadHostEnv() async {
        await root.load(self, \.hostEnv, "/api/host-env", context: L.text("读取本机环境失败")) { $0 }
    }

    /// Hide exactly `paths` from now on (`nil`: back to the defaults); the server refuses a path it
    /// cannot take.
    @discardableResult
    package func hideFromAgents(_ paths: [String]?) async -> Bool {
        guard let r = await root.mutate(.put, "/api/host-env", ["paths": paths.map { JSON.array($0.map(JSON.init)) } ?? .null]) else { return false }
        hostEnv = .loaded(r)
        return true
    }

    /// The paths hidden now, as the list stands.
    package var hostHidden: [String] { hostEnv.value?["hidden"].array.map(\.["path"].str) ?? [] }

    /// Run `command` as the person and as an agent would; the two results, or nil when it could not run.
    package func tryOnHost(_ command: String) async -> JSON? {
        do {
            hostTry = try await api.post("/api/host-env/try", ["command": JSON(command)], timeout: 60)
            return hostTry
        } catch {
            root.fail(error)
            return nil
        }
    }
}

/// The paired devices as the global stream changes them: read again once the settings page showed them.
extension DevicesStore: StreamListener {
    package func heard(_ notice: StreamNotice) async {
        if notice == .devices, phoneAccess.asked { await loadDevices() }
    }

    package func readAll() async {
        if phoneAccess.asked { await loadDevices() }
    }
}
