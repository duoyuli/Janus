import JanusBase
import JanusDesign
import JanusPeople
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// A project's Loops: the day of each as a line of the timeline, and under it the one picked: what it
/// watches, who does, when, who gets what it finds, what can be done to it, and what it did.
// @project-doc docs/architecture/20261206-macos_screens.md#loops_page
package struct LoopsView: View {
    let store: AppStore
    let loops: LoopsStore
    let project: Project

    package init(store: AppStore, loops: LoopsStore, project: Project) {
        self.store = store
        self.loops = loops
        self.project = project
    }

    package var body: some View {
        let list = loops.loops(of: project.id), shown = loops.shown(in: project.id)
        VStack(spacing: 6) {
            Bar {
                Crumb(project.name) { store.open(.project(project.id)) }
                Text(L.text("值班")).font(.strong)
            } trail: {
                Button { loops.newLoop(in: project.id) } label: { Label(L.text("新建值班"), systemImage: "plus") }.controlSize(.small)
            }
            ScrollPage {
                Text(L.text("值班")).font(.display).accessibilityAddTraits(.isHeader)
                if let shown {
                    LoopDays(loops: list, picked: shown["id"].str) { loops.picked = $0["id"].str }.padding(.top, 18)
                    Text(legend(list)).font(.note).foregroundStyle(Color.faint).padding(.top, 4)
                        .fixedSize(horizontal: false, vertical: true)
                    AdaptiveColumns(side: 336, minMain: 380, spacing: 40) {
                        LoopDetail(store: store, loops: loops, loop: shown)
                        LoopRecord(store: store, loops: loops, loop: shown["id"].str)
                    }
                    .padding(.top, 26)
                } else {
                    Text(LoopsView.what).foregroundStyle(Color.dim).padding(.top, 8).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        // Its times are written against now.
        .task(id: project.id) { await loops.loadLoops() }
    }

    /// What a Loop is, where there is none yet.
    static var what: String { L.text("让一个人按时间来看一眼，有事再派出去。") }

    /// How to read the timeline; what stands for one that failed only when there is one.
    private func legend(_ list: [JSON]) -> String {
        let marks = L.text("前后 12 小时。竖线是现在，空心方块是看过没事，实心是派出了活，圆圈是还没到。")
        let failed = list.contains { $0["day"]["past"].array.contains { $0["state"].str == WakeState.failed.rawValue } }
        return failed ? L.text("\(marks)橙色的那次没看成。") : marks
    }
}

/// The Loop picked: what it is and what can be done to it.
private struct LoopDetail: View {
    let store: AppStore
    let loops: LoopsStore
    let loop: JSON

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(loop["title"].str) { Pill(loop["pill"]["text"].str, loop["pill"].tone(.gray)) }
            Text(loop["prompt"].str).fixedSize(horizontal: false, vertical: true).selectable().padding(.top, 6)
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 9) {
                fact(L.text("谁来值班"), faces: [Person(loop["byPerson"], by: One(loop["by"]))], loop["byName"].str)
                fact(L.text("什么时候"), LoopText.when(loop))
                fact(L.text("发现要改的"), faces: Who(loop["to"]).map(store.people) ?? [], LoopText.to(loop))
                if let asked = LoopText.asked(loop) { fact(L.text("另外"), asked) }
            }
            .padding(.vertical, 14)
            if loop["status"]["watchesFiles"] == .bool(false) {
                Text(L.text("这里不是 Git 仓库，它改了什么 Janus 看不出来，也没法提醒你。")).foregroundStyle(Color.dim)
                    .fixedSize(horizontal: false, vertical: true).padding(.bottom, 12)
            }
            FlowLayout {
                AsyncButton(L.text("现在看一次")) { await loops.loopAction(loop, .wake) }
                    .buttonStyle(.primary)
                    .disabled(!loop["canWake"].truthy)
                    .help(loop["canWake"].truthy ? L.text("不等时间到，现在就去看一次") : L.text("它正在看"))
                Button(L.text("和它说话")) { store.open(.solo(loop["solo"].str)) }
                if LoopState.of(loop) == .paused {
                    AsyncButton(L.text("继续")) { await loops.loopAction(loop, .resume) }
                } else {
                    AsyncButton(L.text("暂停")) { await loops.loopAction(loop, .pause) }
                        .help(L.text("先不按时间来；暂停时仍可以叫它看一次"))
                }
                Button(L.text("修改")) { loops.editingLoop = loop }
                Button(L.text("删除…")) { Task { await loops.deleteLoop(loop) } }
            }
            .buttonStyle(.line)
        }
    }

    private func fact(_ name: String, faces: [Person] = [], _ value: String) -> some View {
        GridRow {
            Text(name).foregroundStyle(Color.faint)
            HStack(spacing: 8) {
                // The faces stand on the words' line without making the row taller for it.
                if !faces.isEmpty { Faces(faces, size: 20).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 5 } }
                Text(value).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// What the Loop picked did, wake by wake, each opening what it handed out.
private struct LoopRecord: View {
    let store: AppStore
    let loops: LoopsStore
    let loop: String

    var body: some View {
        let log = loops.log.flatMap { $0.loop == loop ? $0 : nil }
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(L.text("记录")).padding(.bottom, 6)
            if let log {
                if log.wakes.isEmpty { EmptyNote(L.text("还没看过。")) }
                ForEach(log.wakes, id: \.self, content: row)
                if log.more {
                    Line(action: { Task { await loops.loadLog(loop, limit: LoopsStore.Log.most) } }) {
                        Text(L.text("更早的")).foregroundStyle(Color.dim)
                    }
                }
            }
        }
        .task(id: loop) { await loops.loadLog(loop) }
        .onDisappear { loops.log = nil }
    }

    @ViewBuilder private func row(_ w: JSON) -> some View {
        let out = w["dispatched"].array
        let state = WakeState(rawValue: w["state"].str)
        let said = state == .awake ? L.text("正在看…") : w["summary"].string.flatMap { $0.isEmpty ? nil : $0 } ?? w["reasonText"].str
        let time = state == .failed ? L.text("\(w["time"].str)，没看成") : w["time"].str
        if out.count == 1 {
            Line(action: { open(out[0]) }) { TwoLines(said, L.text("\(time)，打开派出的活")) }.help(out[0]["title"].str)
        } else {
            Line {
                VStack(alignment: .leading, spacing: 4) {
                    TwoLines(said, time)
                    ForEach(out, id: \.self) { d in
                        Button(d["title"].str) { open(d) }.buttonStyle(.textLink).font(.note).lineLimit(1)
                    }
                }
            }
        }
    }

    private func open(_ d: JSON) { store.open(.record(d["id"].str, Owner(d["owner"].str))) }
}

/// The Loops of a project, a part of its page: each with who watches and when, opening its Loops page
/// on it.
// @project-doc docs/architecture/20261206-macos_screens.md#loops
package struct ProjectLoops: View {
    let store: AppStore
    let loops: LoopsStore
    let project: Project

    package init(store: AppStore, loops: LoopsStore, project: Project) {
        self.store = store
        self.loops = loops
        self.project = project
    }

    package var body: some View {
        let list = loops.loops(of: project.id)
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(L.text("值班")) {
                IconButton(symbol: "plus", label: L.text("新建值班")) { loops.newLoop(in: project.id) }
            }
            .padding(.bottom, 6)
            if list.isEmpty {
                Text(LoopsView.what).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            }
            ForEach(list, id: \.self) { l in
                Line(action: { loops.open(l) }) {
                    Face(Person(l["byPerson"], by: One(l["by"])), size: 24)
                } content: {
                    TwoLines(l["title"].str, LoopText.when(l))
                }
            }
        }
    }
}

/// A Loop's own session, the same one from wake to wake: 「和它说话」 opens it. Talking to it does not
/// change when it looks.
// @project-doc docs/architecture/20261206-macos_screens.md#loop_session
package struct LoopSessionView: View {
    let run: RecordModel
    let loops: LoopsStore

    package init(run: RecordModel, loops: LoopsStore) {
        self.run = run
        self.loops = loops
    }

    package var body: some View {
        let st = run.shown, loop = loops.loop(ofRun: run.id)
        let title = loop?["title"].str ?? st.run.goal
        VStack(spacing: 6) {
            Bar {
                if let project = run.store.project(run.projectId) { Crumb(project.name) { run.store.open(.project(project.id)) } }
                if let loop { Crumb(L.text("值班")) { loops.open(loop) } }
                Text(title).font(.strong)
            } trail: {
                if let loop { Text(LoopText.when(loop)).font(.note).foregroundStyle(Color.faint).padding(.trailing, 8) }
            }
            VStack(spacing: 0) {
                if st.run.status == .failed, let p = st.run.problem {
                    Yielding { ProblemNote(problem: p.within(L.text("会话已结束，下次开工时再接上")), store: run.store).padding(14) }
                }
                SessionCard(run: run, st: st, title: title, info: st.session(.member("lead")), target: .member("lead"), chrome: false)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .pane()
        }
    }
}
