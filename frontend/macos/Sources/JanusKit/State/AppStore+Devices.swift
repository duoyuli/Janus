import Foundation
import JanusBase
import JanusWire

/// 手机访问: the switch that lets phones on the local network reach Janus, pairing codes for the
/// QR code, and the browsers and phones already paired. Only this app may turn the switch or make
/// a code (docs/operations/20261206-security_network.md#paired_devices).
extension AppStore {
    /// Read the switch and the paired devices.
    func loadDevices() async {
        await load(self, \.phoneAccess, "/api/phone-access", context: L.text("读取手机访问失败")) { $0 }
        await refresh(self, \.devices, "/api/devices", context: L.text("读取已配对的设备失败")) { $0.array }
    }

    /// Turn phone access on or off; the listener starts or stops at once.
    func setPhoneAccess(_ on: Bool) async {
        if let r = await mutate(.put, "/api/phone-access", ["enabled": JSON(on)], failed: L.text("切换手机访问失败")) { phoneAccess = .loaded(r) }
    }

    /// A new one-time pairing code with the links to open it at (`{code, expiresAt, urls}`).
    func newPairing() async throws -> JSON {
        try await api.post("/api/devices/pairing")
    }

    /// Unpair a device: its cookie stops working at once.
    func revokeDevice(_ id: String) async {
        await mutate(.delete, "/api/devices/\(API.q(id))", failed: L.text("取消配对失败"), then: loadDevices)
    }
}
