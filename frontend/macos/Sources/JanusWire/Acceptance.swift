import Foundation
import JanusBase

// Acceptance evidence as the server groups it (`evidence` and `delivery` of the run's view,
// `backend/crates/janus-view/src/evidence.rs`): each subtask's checks against its criteria with the method
// counts and reminders, its independent verifications, and the delivery's per-subtask rows. The app
// decodes and draws them; whether a subtask passed stays with `subtask.succeeded` and `verification.*`
// (docs/architecture/20261206-macos_run_page.md#evidence_methods).

/// A criterion with the check that answered it, as the server writes it (`CheckLine`,
/// `backend/crates/janus-view/src/checks.rs`): how it came out, how it was checked (a word, a colour, a
/// symbol and what it means), the evidence and whether it folds, and the whole line read out.
/// The view writes each line once (`checkLines`, their methods in `checkMethods`); the places that
/// show one name it by its place there.
package struct CheckView: Equatable {
    package enum Mark: String { case passed, failed, unchecked }
    package struct Method: Equatable { package let text: String; package let tone: Tone; package let icon: String; package let help: String }

    package let mark: Mark
    package let method: Method
    package let criterion: String
    package let evidence: String
    package let noEvidence: String?
    package let folds: Bool
    package let voice: String

    init(_ j: JSON, methods: [Method]) {
        mark = Mark(rawValue: j["mark"].str) ?? .unchecked
        method = j["method"].int.flatMap { methods.indices.contains($0) ? methods[$0] : nil } ?? Method([:])
        criterion = j["criterion"].str
        evidence = j["evidence"].str
        noEvidence = j["noEvidence"].string
        folds = j["folds"].bool ?? false
        voice = j["voice"].str
    }

    /// A view's check lines (`checkLines`, `checkMethods`), by their places.
    static func table(_ view: JSON) -> [CheckView] {
        let methods = view["checkMethods"].array.map(Method.init)
        return view["checkLines"].array.map { CheckView($0, methods: methods) }
    }

    /// The line at place `j` of `table`.
    static func at(_ j: JSON, in table: [CheckView]) -> CheckView? { j.int.flatMap { table.indices.contains($0) ? table[$0] : nil } }

    /// The lines at the places `j` lists.
    static func list(_ j: JSON, in table: [CheckView]) -> [CheckView] { j.array.compactMap { at($0, in: table) } }
}

extension CheckView.Method {
    /// A method as `checkMethods` writes it once for every line it names.
    init(_ j: JSON) { self.init(text: j["text"].str, tone: j.tone(), icon: j["icon"].str, help: j["help"].str) }
}

/// A criterion with the check that answered it, as the server pairs them: every criterion has a
/// row and every check is kept.
package struct CriterionCheck: Identifiable {
    let n: Int
    package let line: CheckView
    package var id: Int { n }

    init?(_ j: JSON, lines: [CheckView]) {
        guard let line = CheckView.at(j["line"], in: lines) else { return nil }
        n = j["n"].int ?? 0
        self.line = line
    }
}

/// An independent verifier's judgment on the target subtask (`verdict` in `evidence.rs`).
package enum Verdict: String {
    case approved, rejected, inconclusive
}

/// One independent verification of a subtask: a subtask whose `verifies` names it, with its own result,
/// as the server gives it (now, or as the delivery recorded it).
package struct VerificationRecord: Identifiable {
    package let subtask: String
    package let label: String
    /// The verdict as the server words it, in its colour (`verdictPill`); none before it gave one.
    package let verdictPill: (String, Tone)?
    package let passed: Bool
    package let summary: String
    package let checks: [CheckView]
    package let evidence: [String]
    package let risks: [String]
    package var id: String { subtask }

    init(_ j: JSON, lines: [CheckView]) {
        subtask = j["subtask"].str
        label = j["label"].str
        verdictPill = j["verdictPill"].exists ? servedPill(j["verdictPill"]) : nil
        passed = j["passed"].bool ?? false
        summary = j["summary"].str
        checks = CheckView.list(j["lines"], in: lines)
        evidence = j["evidence"].strings
        risks = j["risks"].strings
    }
}

/// One subtask's evidence, as its page shows it.
package struct SubtaskEvidence {
    package var criteria = 0
    package var passed = 0
    /// 「测试 2 条、命令 1 条、未说明 1 条」.
    package var counts = ""
    package var reminders: [String] = []
    package var rows: [CriterionCheck] = []
    package var verifications: [VerificationRecord] = []

    package init() {}

    /// One subtask's evidence in a view whose check lines are `lines`.
    init(_ j: JSON, lines: [CheckView]) {
        criteria = j["criteria"].int ?? 0
        passed = j["passed"].int ?? 0
        counts = j["counts"].str
        reminders = j["reminders"].strings
        rows = j["rows"].array.compactMap { CriterionCheck($0, lines: lines) }
        verifications = j["verifications"].array.map { VerificationRecord($0, lines: lines) }
    }
}

/// How a subtask's checks were verified, in three bands: run (tests, commands), read (inspection),
/// or only said; and the same in words.
package struct EvidenceStrength: Equatable {
    package var ran = 0
    package var read = 0
    package var said = 0
    package var text = ""
    package var total: Int { ran + read + said }

    init(_ j: JSON) {
        ran = j["ran"].int ?? 0
        read = j["read"].int ?? 0
        said = j["said"].int ?? 0
        text = j["text"].str
    }
}

/// One subtask's acceptance in the delivery under review (W1 F6): what the record says, its numbers
/// in words, the markers that need attention and whether the row starts open, as the server works
/// them out.
package struct DeliveryAcceptance: Identifiable {
    package let subtask: String
    package let title: String
    let status: SubtaskStatus
    let passed: Int
    let criteria: Int
    /// 「测试 1 条、命令 2 条、推理判断 1 条」.
    package let counts: String
    package let reminders: [String]
    package let strength: EvidenceStrength
    /// 「通过 4 / 5 条 · 测试 1 条、命令 2 条、推理判断 1 条」.
    package let metrics: String
    /// Inline text, not colour: the status when it is not success, and risks, trace gaps and
    /// reminders when there are any.
    package let markers: [String]
    /// Starts open when a criterion failed, a trace gap exists, or an independent verification did
    /// not pass.
    package let needsAttention: Bool
    package let checks: [CheckView]
    package let verifications: [VerificationRecord]
    package let traceGaps: [String]
    /// What its traces showed that is no mismatch, in the server's words: listed, never a marker.
    package let traceNotes: [String]
    package let risks: [String]
    package var id: String { subtask }

    init(_ j: JSON, lines: [CheckView]) {
        subtask = j["subtask"].str
        title = j["title"].str
        status = SubtaskStatus(j["status"].str)
        passed = j["passed"].int ?? 0
        criteria = j["criteria"].int ?? 0
        counts = j["counts"].str
        reminders = j["reminders"].strings
        strength = EvidenceStrength(j["strength"])
        metrics = j["metrics"].str
        markers = j["markers"].strings
        needsAttention = j["needsAttention"].bool ?? false
        checks = CheckView.list(j["lines"], in: lines)
        verifications = j["verifications"].array.map { VerificationRecord($0, lines: lines) }
        traceGaps = j["traceGaps"].strings
        traceNotes = j["traceNotes"].strings
        risks = j["risks"].strings
    }

    /// What VoiceOver reads: the id, title, passed count, method counts, markers and whether the
    /// row is open.
    package func voice(open: Bool) -> String {
        var parts = [subtask, title, L.text("通过 \(passed) / \(criteria) 条"), counts, open ? L.text("已展开") : L.text("已收起")]
        parts += markers
        return parts.joined(separator: L.text("，"))
    }
}

/// The delivery under review as its card shows it: the round's line of numbers and each subtask's row.
package struct DeliveryEvidence {
    package var facts = ""
    package var subtasks: [DeliveryAcceptance] = []

    package init() {}

    /// The delivery in a view whose check lines are `lines`.
    init(_ j: JSON, lines: [CheckView]) {
        facts = j["facts"].str
        subtasks = j["subtasks"].array.map { DeliveryAcceptance($0, lines: lines) }
    }
}
