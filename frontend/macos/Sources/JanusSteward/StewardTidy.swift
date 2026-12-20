import JanusBase
import JanusDesign
import SwiftUI

/// A folder's tidying, on its card: how often the steward looks at it to propose a plan (a menu,
/// never by default), how that stands, and a way to look now or to the plan that waits. Words and
/// choices are the server's (`sources[].tidy`).
// @project-doc docs/domains/20261206-steward_sources.md#tidy
struct FolderTidy: View {
    let steward: StewardStore
    let source: JSON

    var body: some View {
        let t = source["tidy"]
        let id = source["id"].str
        let plan = steward.view?["today"]["tidyPlans"].array.first { $0["sourceId"].str == id }
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(L.text("让管家收拾")).font(.callout)
            Picker(L.text("让管家收拾"), selection: Binding(get: { TidyEvery(rawValue: t["every"].str) }, set: { every in
                Task { await steward.updateStewardSource(id, ["tidy": JSON(every?.rawValue)]) }
            })) {
                ForEach(t["choices"].array, id: \.["every"].str) { c in Text(c["label"].str).tag(TidyEvery(rawValue: c["every"].str)) }
            }
            .labelsHidden().pickerStyle(.menu).fixedSize().controlSize(.small)
            Text(t["line"].str).font(.callout).foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 0)
            if let plan {
                Button(L.text("看看收拾方案")) { steward.stewardPlan = plan["id"].str }
                    .buttonStyle(.primary).controlSize(.small)
            } else if TidyEvery(rawValue: t["every"].str) != .off {
                Button(L.text("现在收拾")) { Task { await steward.tidyStewardNow(id) } }
                    .controlSize(.small)
                    .disabled(t["busy"].truthy)
            }
        }
        .help(t["note"].str)
    }
}

/// A plan waiting for the person, on a line at the head of the conversation as a draft is: what
/// folder, what it does in sum, and the answers.
struct StewardPlanLine: View {
    let steward: StewardStore
    let plan: JSON

    var body: some View {
        HStack(spacing: 8) {
            Text(L.text("等你确认")).fontWeight(.semibold).foregroundStyle(Tone.amber.color)
            Text(L.text("收拾「\(plan["source"].str)」")).lineLimit(1)
            Text(verbatim: "\(plan["line"].str) · \(plan["at"].str)").foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 8)
            Button(L.text("不用了")) { Task { await steward.dismissStewardPlan(plan["id"].str) } }.controlSize(.small)
            Button(L.text("看看")) { steward.stewardPlan = plan["id"].str }
                .buttonStyle(.primary).controlSize(.small)
        }
        .padding(.horizontal, 12).padding(.vertical, 7)
        .help(plan["title"].str)
    }
}

/// A plan opened to look at before it runs: why, its changes grouped as the steward grouped them
/// (a group's box keeps or leaves out all of it, and it opens into its changes, each with its
/// own), and what running it never does. 「不用了」 sets it aside; the main action runs what is
/// kept; Cancel (Esc) closes it undecided.
package struct StewardPlanSheet: View {
    let steward: StewardStore
    let plan: JSON
    /// After the person answered.
    var answered: () -> Void = {}
    @Local private var left: Set<Int> = []
    @Local private var open: Set<String> = []
    @Local private var busy = false

    package init(steward: StewardStore, plan: JSON, answered: @escaping () -> Void = {}) {
        self.steward = steward
        self.plan = plan
        self.answered = answered
    }

    package var body: some View {
        let groups = plan["groups"].array
        let all = groups.flatMap { $0["changes"].array.map { $0["index"].int ?? 0 } }
        let kept = all.filter { !left.contains($0) }
        SheetLayout(title: plan["title"].str, subtitle: "\(plan["source"].str) · \(plan["at"].str)") {
            VStack(alignment: .leading, spacing: 12) {
                if !plan["why"].str.isEmpty {
                    Text(plan["why"].str).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Text(L.text("会做的（\(kept.count)/\(all.count)）")).font(.subheadline.weight(.semibold))
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(groups, id: \.["name"].str) { g in group(g) }
                }
                Text(L.text("不会做的")).font(.subheadline.weight(.semibold))
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(plan["keeps"].array.map(\.str), id: \.self) { k in
                        Label(k, systemImage: "checkmark.shield").font(.callout).foregroundStyle(.secondary)
                    }
                }
            }
        } footer: {
            Spacer(minLength: 0)
            Button(L.text("取消")) { answered() }.keyboardShortcut(.cancelAction)
            Button(L.text("不用了")) {
                $busy.run { await steward.dismissStewardPlan(plan["id"].str); answered() }
            }
            .disabled(busy)
            Button(busy ? L.text("正在收拾…") : kept.count == all.count ? L.text("全部执行") : L.text("执行选中的 \(kept.count) 项")) {
                $busy.run { await steward.runStewardPlan(plan["id"].str, skip: Array(left).sorted()); answered() }
            }
            .buttonStyle(.primary)
            .keyboardShortcut(.defaultAction)
            .disabled(busy || kept.isEmpty)
        }
        .frame(minWidth: 560, idealWidth: 620, minHeight: 380, idealHeight: 520)
    }

    /// One group: a box for all of it, its sum, and its changes once opened.
    private func group(_ g: JSON) -> some View {
        let name = g["name"].str
        let changes = g["changes"].array
        let indexes = changes.map { $0["index"].int ?? 0 }
        let on = indexes.filter { !left.contains($0) }.count
        let isOpen = open.contains(name)
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Toggle(isOn: Binding(get: { on > 0 }, set: { keep in
                    if keep { left.subtract(indexes) } else { left.formUnion(indexes) }
                })) {
                    Text(name).fontWeight(.medium)
                }
                .toggleStyle(.checkbox)
                Text(g["line"].str).font(.callout).foregroundStyle(.secondary)
                if on > 0 && on < indexes.count {
                    Text(L.text("选了 \(on) 项")).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                Button { withAnimation(Motion.quick) { if isOpen { open.remove(name) } else { open.insert(name) } } } label: {
                    Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                        .rotationEffect(.degrees(isOpen ? 90 : 0))
                }
                .buttonStyle(.plain)
                .help(isOpen ? L.text("收起这一组") : L.text("展开看每一项"))
            }
            if isOpen {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(changes, id: \.["index"].int) { c in
                        let i = c["index"].int ?? 0
                        Toggle(isOn: Binding(get: { !left.contains(i) }, set: { keep in if keep { left.remove(i) } else { left.insert(i) } })) {
                            HStack(spacing: 6) {
                                Image(systemName: TidyChangeKind(rawValue: c["kind"].str)?.symbol ?? TidyChangeKind.move.symbol).foregroundStyle(.secondary).accessibilityHidden(true)
                                Text(c["line"].str).font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                            }
                        }
                        .toggleStyle(.checkbox)
                    }
                }
                .padding(.leading, 22)
            }
        }
    }

}
