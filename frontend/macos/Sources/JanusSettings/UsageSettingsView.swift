import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The usage over a period, across every run: Agents and their models, the token total and its
/// parts, active days and the cache hit rate, from `GET /api/usage`. The last period picked comes
/// back next time.
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_summary
struct UsageSettingsView: View {
    let store: AppStore
    let agents: AgentsStore
    @AppStorage("janus.usagePeriod", store: .janus) private var period: UsagePeriod = .days30
    @Local private var summary: Loadable<UsageSummary> = .loading
    @Environment(\.copy) private var copy

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(L.text("按时间段汇总各 Agent 上报的 Token。金额按 models.dev API 价估算，仅供参考，价格每天同步。"))
                    .font(.callout).foregroundStyle(.secondary)
                HStack {
                    Picker(L.text("区间"), selection: $period) {
                        ForEach(UsagePeriod.allCases) { Text($0.title).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(maxWidth: 360)
                    Spacer()
                    AsyncButton(L.text("同步价格"), busy: L.text("正在同步价格…")) { await syncPrices() }
                        .help(L.text("立即从 models.dev 下载最新的模型价格"))
                    if let summary = summary.value {
                        Button(L.text("复制用量")) {
                            copy(summary.text)
                            store.show(L.text("已复制用量"))
                        }
                    }
                }
                LoadableView(state: summary, style: .note, store: store, retry: { await load() }) { summary in
                    Card(padding: 22) { UsageSummaryCard(summary: summary) }
                        .frame(maxWidth: 520)
                        .frame(maxWidth: .infinity)
                }
            }
            .padding(20)
        }
        .task(id: period) { await load() }
    }

    private func syncPrices() async {
        do {
            try await agents.syncPrices()
            await load()
        } catch {
            store.fail(error, context: L.text("同步价格失败"))
        }
    }

    private func load() async {
        if let read = await Loadable.read(L.text("读取用量失败"), { try await agents.usageSummary(period) }) { summary = read }
    }
}

/// A period's usage on one card: what it covers, the headline total, the numbers behind it, which
/// Agent used tokens on which model, the parts of the tokens and the notes. Every value is text, selectable,
/// and read by VoiceOver with its label; the dashed rules are decoration.
struct UsageSummaryCard: View {
    let summary: UsageSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(summary.title).font(.display(.title3)).frame(maxWidth: .infinity)
            ForEach(summary.meta) { SummaryRow(line: $0) }
            SummaryRule()
            VStack(spacing: 3) {
                Text(summary.headlineCaption).font(.caption2.weight(.semibold)).tracking(0.3).foregroundStyle(.secondary)
                Text(summary.headline).font(.system(size: 34, weight: .bold, design: .rounded)).monospacedDigit().tracking(-0.6)
                    .help(summary.headlineHelp)
                Text(summary.headlineDetail).font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity)
            .selectable()
            .accessibilityElement(children: .combine)
            SummaryRule()
            ForEach(summary.stats) { SummaryRow(line: $0) }
            if !summary.groups.isEmpty {
                SummaryRule()
                HStack {
                    Text(summary.groupsTitle)
                    Spacer()
                    Text(summary.amountTitle)
                }
                .font(.caption2.weight(.semibold)).tracking(0.3).foregroundStyle(.secondary)
                ForEach(summary.groups) { g in SummaryGroup(group: g) }
            }
            SummaryRule()
            ForEach(summary.totalRows) { SummaryRow(line: $0) }
            if !summary.notes.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(summary.notes, id: \.self) { Text($0) }
                }
                .font(.caption2).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// One Agent of the usage and its models, most tokens first.
private struct SummaryGroup: View {
    let group: UsageGroup

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text(group.name).font(.callout.weight(.bold))
                if let cost = group.cost {
                    Text(verbatim: cost).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 8)
                SummaryAmount(line: group, bold: true)
            }
            ForEach(group.models) { m in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text("•").foregroundStyle(.secondary).accessibilityHidden(true)
                    Text(m.name).font(.system(.caption, design: .monospaced)).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 8)
                    SummaryAmount(line: m, bold: false)
                }
                .padding(.leading, 6)
                .accessibilityElement(children: .combine)
            }
        }
        .selectable()
    }
}

/// An Agent's or a model's amount: the estimate with the tokens beside it when priced, else the tokens.
private struct SummaryAmount: View {
    let line: UsageGroup
    let bold: Bool

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            if let estimate = line.estimate {
                Text(line.tokens).font(.caption2).foregroundStyle(.secondary)
                Text(estimate).font(bold ? .callout.weight(.bold) : .caption)
            } else {
                Text(line.tokens).font(bold ? .callout.weight(.bold) : .caption)
            }
        }
        .monospacedDigit()
        .help(line.help)
    }
}

/// A label and its value on one line of the summary.
private struct SummaryRow: View {
    let line: UsageLine

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(line.label).foregroundStyle(.secondary)
            Spacer(minLength: 8)
            Text(line.value).monospacedDigit().multilineTextAlignment(.trailing).selectable()
                .fixedSize(horizontal: false, vertical: true)
        }
        .font(.callout)
        .accessibilityElement(children: .combine)
    }
}

/// The summary's dashed rule.
private struct SummaryRule: View {
    var body: some View {
        GeometryReader { g in
            Path { p in
                p.move(to: CGPoint(x: 0, y: 0.5))
                p.addLine(to: CGPoint(x: g.size.width, y: 0.5))
            }
            .stroke(Color.secondary.opacity(0.45), style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
        }
        .frame(height: 1)
        .accessibilityHidden(true)
    }
}
