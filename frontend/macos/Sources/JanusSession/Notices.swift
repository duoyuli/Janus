import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Over a page's composer, what its state asks the person to know and to do: it or its last turn failed, Janus paused
/// it, it stopped short and can go on, an Agent ran out of quota.
package struct Notices: View {
    let run: RecordModel
    let st: Served.Record
    @Local private var resumeId = UUID()

    init(run: RecordModel, st: Served.Record) {
        self.run = run
        self.st = st
    }

    /// Whether there is anything to say.
    @MainActor static func any(_ run: RecordModel, _ st: Served.Record) -> Bool {
        failure(run, st) != nil || st.pauseNote != nil || resumeNote(run, st) != nil || st.tokenNote != nil || !run.outOfQuota(st).isEmpty
    }

    /// Out of quota a chat has failed, and may be waiting for its answer with its session closed: the card says
    /// both what went wrong and how it goes on, so neither of these is said beside it.
    @MainActor package static func failure(_ run: RecordModel, _ st: Served.Record) -> Problem? {
        run.outOfQuota(st).isEmpty ? st.run.problem : nil
    }

    @MainActor static func resumeNote(_ run: RecordModel, _ st: Served.Record) -> String? {
        run.outOfQuota(st).isEmpty ? st.resumeNote : nil
    }

    package var body: some View {
        if let p = Self.failure(run, st) {
            ProblemNote(problem: p, store: run.store)
        }
        if let p = st.pauseNote {
            ProblemNote(problem: p, store: run.store, retry: resume)
        }
        if let note = Self.resumeNote(run, st) {
            Note(text: note, tone: .amber) {
                Button(L.text("从中断处继续")) { Task { await run.act(.resumeRun) } }.buttonStyle(.primary)
                    .disabled(!st.allowed.ok("resumeRun"))
                    .help(st.allowed.why("resumeRun"))
                    .probedButton(L.text("从中断处继续"), id: resumeId, enabled: st.allowed.ok("resumeRun")) { Task { await run.act(.resumeRun) } }
            }
        }
        if let note = st.tokenNote { Text(verbatim: note).font(.note).foregroundStyle(Color.faint) }
        ForEach(run.outOfQuota(st), id: \.key) { QuotaCard(run: run, wait: $0) }
    }

    /// 「继续」 on Janus's own pause, where the run may be continued now.
    private var resume: (@MainActor () async -> Void)? {
        guard st.allowed.ok("resume") else { return nil }
        let run = run
        return { _ = await run.act(.resume) }
    }
}

/// An Agent ran out of quota and those on it stopped: go on on another one, or on the same once the
/// person dealt with it. It says when the quota resets if the Agent did as it refused.
struct QuotaCard: View {
    let run: RecordModel
    let wait: QuotaWait
    @Local private var swapping: Bool
    @Local private var to: String
    @Local private var always = false
    @Local private var sending = false
    @Local private var answerId = UUID()

    init(run: RecordModel, wait: QuotaWait) {
        self.run = run
        self.wait = wait
        _swapping = Local(initialValue: !wait.suggested.isEmpty)
        _to = Local(initialValue: wait.suggested)
    }

    var body: some View {
        let choice = wait.choices.first { $0.agent == to } ?? wait.choices.first
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Faces(wait.members.map { run.who($0).person }, size: 20)
                Text(wait.title).font(.strong).fixedSize(horizontal: false, vertical: true)
            }
            ForEach([wait.line, wait.resets].filter { !$0.isEmpty }, id: \.self) {
                Text($0).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            }
            VStack(alignment: .leading, spacing: 8) {
                if let choice {
                    way(on: swapping, detail: choice.line, pick: { swapping = true }) {
                        Text(L.text("换成")).fixedSize()
                        OptionMenu(choice.name, widest: 360, help: L.text("换成哪个 Agent")) {
                            // The server lists other accounts of the same kind first.
                            ForEach(wait.choices) { c in
                                Button { to = c.agent; swapping = true } label: {
                                    if c.agent == choice.agent { Label(c.name, systemImage: "checkmark") } else { Text(c.name) }
                                }
                            }
                        }
                        Text(L.text("接着做")).fixedSize()
                    }
                }
                way(on: !swapping, detail: wait.note, pick: { swapping = false }) { Text(L.text("我处理好了，还用 \(wait.agentName)")) }
            }
            HStack(spacing: 12) {
                // It says who goes on: the ways above may be out of view in a low window.
                let words = wait.goOn(on: swapping ? choice : nil), answers = !sending && (!swapping || choice != nil)
                let answer = { $sending.run { await run.act(.quota(key: wait.key, to: swapping ? choice?.agent : nil, always: swapping && always)) } }
                Button(action: answer) { Text(verbatim: words).lineLimit(1).truncationMode(.middle).help(words) }
                    .buttonStyle(.primary).disabled(!answers)
                    .probedButton(words, id: answerId, enabled: answers, action: answer)
                if swapping, choice != nil {
                    Button { always.toggle() } label: {
                        HStack(spacing: 7) {
                            Image(systemName: always ? "checkmark.square.fill" : "square").font(.icon(.regular)).foregroundStyle(always ? Color.ink : .faint)
                            Text(L.text("以后 \(wait.agentName) 额度用完都这样换，不再问我")).font(.note).foregroundStyle(Color.dim)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(always ? .isSelected : [])
                }
            }
            .slabControls()
        }
        .slab(waits: true)
        // The server's suggestion moved: an Agent it would have gone to ran out too.
        .onChange(of: wait.suggested) { _, now in to = now; swapping = !now.isEmpty }
    }

    /// One way to go on: a mark, what it is, and what it means under it.
    private func way<Label: View>(on: Bool, detail: String, pick: @escaping () -> Void, @ViewBuilder label: () -> Label) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: on ? "largecircle.fill.circle" : "circle").font(.icon(.regular)).foregroundStyle(on ? Color.ink : .faint).frame(height: 26)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 2) { label() }.frame(minHeight: 26)
                if !detail.isEmpty { Text(detail).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
            }
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: pick)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
    }
}
