import Foundation
import JanusWire

extension AppStore {
    /// Fetch the model prices again (`POST /api/prices/sync`).
    func syncPrices() async throws {
        _ = try await api.post("/api/prices/sync", [:])
    }

    /// The usage over `period`, as the service writes it.
    func usageSummary(_ period: UsagePeriod) async throws -> UsageSummary {
        UsageSummary(try await api.get("/api/usage?period=\(period.rawValue)")["summary"])
    }
}
