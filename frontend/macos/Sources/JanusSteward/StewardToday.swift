import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// 今天: what waits for the person's go (drafts, routines proposed, plans to tidy a folder), the follow-ups due first,
/// and what was handed off lately with how it stands.
struct StewardToday: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON

    var body: some View {
        let projects = view["projects"], followUps = view["followUps"]
        let drafts = projects["drafts"].array, plans = view["today"]["tidyPlans"].array
        let routines = view["routines"]["proposals"].array
        let open = followUps["open"].array, dispatched = projects["dispatched"].array
        if !drafts.isEmpty || !plans.isEmpty || !routines.isEmpty {
            BlockTitle(L.text("等你确认"), waiting: view["waiting"].int ?? 0).padding(.bottom, 6)
            ForEach(drafts, id: \.["id"].str, content: draft)
            ForEach(routines, id: \.["n"].int) { RoutineProposal(steward: steward, proposal: $0).padding(.vertical, 6) }
            ForEach(plans, id: \.["id"].str) { TidyPlan(steward: steward, plan: $0) }
            Color.clear.frame(height: 26)
        }
        BlockTitle(L.text("要跟进的")) {
            if open.count > 3 { link(L.text("全部 \(open.count) 条")) { store.stewardTab = .followUps } }
        }
        .padding(.bottom, 6)
        if open.isEmpty { quiet(followUps["line"].str) }
        ForEach(open.prefix(3), id: \.["id"].str) { FollowUpRow(store: store, steward: steward, row: $0) }
        BlockTitle(L.text("交出去的")) {
            // Last, what it sees and what goes to whom.
            HowItWorks(title: L.text("交活"), lines: projects["flow"].array.map { L.text("\($0["title"].str)：\($0["detail"].str)") } + [projects["note"].str])
        }
        .padding(.top, 26).padding(.bottom, 6)
        .help(projects["dispatchedNote"].str)
        if dispatched.isEmpty { quiet(L.text("最近没有。对它说一件要做的事，它写好要什么，交给接口人，或你点名的 Agent、团队。")) }
        ForEach(Array(dispatched.enumerated()), id: \.offset) { _, r in
            Line { store.openHandedOff(r) } content: {
                TwoLines(r["title"].str, "\(r["to"].str) · \(r["via"].str) · \(r["at"].str)")
            } trail: {
                Pill(r["state"].str, r.tone())
            }
        }
    }

    private func draft(_ d: JSON) -> some View {
        let id = d["id"].str
        let choice = steward.draftChoice(d)
        let place = choice.project.map { store.project($0)?.name ?? d["projectName"].str } ?? view["projects"]["temporary"].str
        return Line {
            TwoLines(d["title"].str, L.text("\(place)，\(choice.who.map(store.name) ?? L.text("还没选交给谁"))"))
        } trail: {
            Button(L.text("看看")) { steward.stewardPanels.draftSought = id }.buttonStyle(.line).controlSize(.small)
            AsyncButton(L.text("派出")) { await steward.dispatchStewardDraft(id) }.buttonStyle(.primary).controlSize(.small).disabled(choice.who == nil)
        }
    }

    private func link(_ title: String, action: @escaping () -> Void) -> some View {
        Button(title, action: action).buttonStyle(.textLink).foregroundStyle(Color.faint)
    }

    private func quiet(_ text: String) -> some View {
        Text(text).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
    }
}

/// A plan to tidy a folder, to look at before it runs: what it does in sum, and once opened why, its
/// changes grouped as the steward grouped them (a group's box keeps or leaves out all of it, and it
/// opens into its changes, each with its own box) and what running it never does.
private struct TidyPlan: View {
    let steward: StewardStore
    let plan: JSON
    @Local private var groupsOpen: Set<String> = []
    @Local private var busy = false

    private var id: String { plan["id"].str }
    private var left: Set<Int> { steward.stewardPanels.changesLeft[id] ?? [] }

    var body: some View {
        let open = steward.stewardPanels.plansOpen.contains(id)
        Line {
            TwoLines(L.text("收拾「\(plan["source"].str)」"), "\(plan["line"].str) · \(plan["at"].str)")
        } trail: {
            Button(open ? L.text("收起") : L.text("看方案")) {
                withAnimation(Motion.quick) { if open { steward.stewardPanels.plansOpen.remove(id) } else { steward.stewardPanels.plansOpen.insert(id) } }
            }
            .buttonStyle(.line).controlSize(.small)
        }
        if open { changes.padding(.horizontal, 8).padding(.top, 2).padding(.bottom, 14) }
    }

    private var changes: some View {
        let groups = plan["groups"].array
        let all = groups.flatMap(indexes)
        let kept = all.filter { !left.contains($0) }.count
        return VStack(alignment: .leading, spacing: 10) {
            if !plan["why"].str.isEmpty { Text(plan["why"].str).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
            ForEach(groups, id: \.["name"].str, content: group)
            VStack(alignment: .leading, spacing: 2) {
                ForEach(plan["keeps"].strings, id: \.self) { Text($0).fixedSize(horizontal: false, vertical: true) }
            }
            .font(.note).foregroundStyle(Color.faint)
            HStack(spacing: 8) {
                Button(busy ? L.text("正在收拾…") : kept == all.count ? L.text("全部执行") : L.text("执行选中的 \(kept) 项")) {
                    $busy.run { await steward.runStewardPlan(id) }
                }
                .buttonStyle(.primary).disabled(kept == 0)
                Button(L.text("不用了")) { $busy.run { await steward.dismissStewardPlan(id) } }.buttonStyle(.line)
            }
            .controlSize(.small)
            .disabled(busy)
        }
    }

    private func indexes(_ group: JSON) -> [Int] { group["changes"].array.map { $0["index"].int ?? 0 } }

    private func keep(_ changes: [Int], _ on: Bool) {
        steward.stewardPanels.changesLeft[id] = on ? left.subtracting(changes) : left.union(changes)
    }

    private func group(_ g: JSON) -> some View {
        let name = g["name"].str
        let all = indexes(g)
        let on = all.filter { !left.contains($0) }.count
        let open = groupsOpen.contains(name)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                CheckBox(on: on > 0, label: name) { keep(all, on == 0) }.alignmentGuide(.firstTextBaseline) { $0[.bottom] - 4 }
                TwoLines(name, on > 0 && on < all.count ? L.text("\(g["line"].str)，选了 \(on) 项") : g["line"].str)
                Spacer(minLength: 6)
                Button(open ? L.text("收起") : L.text("看每一项")) {
                    withAnimation(Motion.quick) { if open { groupsOpen.remove(name) } else { groupsOpen.insert(name) } }
                }
                .buttonStyle(.textLink).font(.note).foregroundStyle(Color.faint)
            }
            if open {
                ForEach(g["changes"].array, id: \.["index"].int) { c in
                    let i = c["index"].int ?? 0
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        CheckBox(on: !left.contains(i), label: c["line"].str) { keep([i], left.contains(i)) }.alignmentGuide(.firstTextBaseline) { $0[.bottom] - 4 }
                        Image(systemName: (TidyChangeKind(rawValue: c["kind"].str) ?? .move).symbol).font(.note).foregroundStyle(Color.faint).accessibilityHidden(true)
                        Text(c["line"].str).font(.mono).selectable().fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(.leading, 28)
            }
        }
    }
}
