/// Whose a record is (`backend/crates/janus-model/src/record/mod.rs`, `LogOwner`, `events.owner`): a goal run's or
/// a Solo's. It says where the record is read and acted on: `/api/runs/{id}` or `/api/solos/{id}`.
/// A value this app does not know reads as a run.
package enum Owner: String, CaseIterable {
    case run, solo

    package init(_ raw: String) { self = Owner(rawValue: raw) ?? .run }
}
