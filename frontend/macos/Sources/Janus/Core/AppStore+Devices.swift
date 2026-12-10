import Foundation

/// 手机访问: the switch that lets phones on the local network reach Janus, pairing codes for the
/// QR code, and the browsers and phones already paired. Only this app may turn the switch or make
/// a code (docs/operations/20261206-security_network.md#paired_devices).
extension AppStore {
    /// Read the switch and the paired devices; what went wrong, if anything.
    func loadDevices() async -> Problem? {
        do {
            phoneAccess = try await api.get("/api/phone-access")
            devices = try await api.get("/api/devices").array
            return nil
        } catch {
            return Problem.of(error)
        }
    }

    /// Turn phone access on or off; the listener starts or stops at once.
    func setPhoneAccess(_ on: Bool) async -> Problem? {
        do {
            phoneAccess = try await api.put("/api/phone-access", ["enabled": JSON(on)])
            return nil
        } catch {
            return Problem.of(error)
        }
    }

    /// A new one-time pairing code with the links to open it at (`{code, expiresAt, urls}`).
    func newPairing() async throws -> JSON {
        try await api.post("/api/devices/pairing")
    }

    /// Unpair a device: its cookie stops working at once.
    func revokeDevice(_ id: String) async {
        do {
            try await api.delete("/api/devices/\(API.q(id))")
            _ = await loadDevices()
        } catch { fail(error) }
    }
}
