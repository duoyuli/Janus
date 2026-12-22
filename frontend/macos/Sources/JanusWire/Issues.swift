import Foundation
import JanusBase

/// Something found wrong with the work, as the server words it (`IssueView`,
/// `backend/crates/janus-view/src/issues.rs`).
// @project-doc docs/domains/20261031-run_lifecycle.md#issues
package struct IssueLine: Identifiable {
    package let id: String
    /// What is wrong, in the words of whoever found it.
    package let text: String
    /// What it rests on, who found it, and why the lead leaves it as it is when it does.
    package let detail: String
    /// Where it stands.
    package let pill: (String, Tone)

    init(_ j: JSON) {
        id = j["id"].str
        text = j["text"].str
        detail = j["detail"].str
        pill = servedPill(j["pill"])
    }
}
