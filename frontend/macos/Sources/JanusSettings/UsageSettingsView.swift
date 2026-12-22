import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Settings › 用量: what every Agent used over a period, tasks, chats, Loops and all: the total,
/// what it would cost at list prices, a bar for each Agent and its models, and the numbers behind
/// them (`GET /api/usage`). The last period picked comes back next time.
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_summary
struct UsageSettingsView: View {
    let store: AppStore
    let agents: AgentsStore
    @AppStorage("janus.usagePeriod", store: .janus) private var period: UsagePeriod = .days30
    @Local private var summary: Loadable<UsageSummary> = .loading
    @Environment(\.copy) private var copy

    var body: some View {
        SettingsPage(L.text("用量")) {
            AsyncButton(L.text("同步价格"), busy: L.text("正在同步价格…")) { await syncPrices() }
                .buttonStyle(.line).controlSize(.small)
                .help(L.text("价格每天同步一次，现在就从 models.dev 下载最新的"))
            if let summary = summary.value {
                Button(L.text("复制用量")) {
                    copy(summary.text)
                    store.show(L.text("已复制用量"))
                }
                .buttonStyle(.line).controlSize(.small)
            }
        } content: {
            Segmented(UsagePeriod.allCases, selection: $period, label: L.text("区间"), title: \.title)
            LoadableView(state: summary, style: .note, store: store, retry: { await load() }) { UsageSummaryView(store: store, summary: $0) }
                .padding(.top, 22)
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

/// A period's usage: the headline, who used how much on which model, then the numbers behind it and
/// what they leave out. Every value is the service's, to select and to be read with its label.
struct UsageSummaryView: View {
    let store: AppStore
    let summary: UsageSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 2) {
                Text(summary.headline).font(.ui(34, .semibold)).monospacedDigit().help(summary.headlineHelp)
                Text(summary.headlineCaption).foregroundStyle(Color.faint)
                Text(summary.headlineDetail).font(.note).foregroundStyle(Color.faint)
            }
            .selectable()
            .accessibilityElement(children: .combine)
            if !summary.groups.isEmpty {
                SettingsBlock(L.text("按 Agent 和模型")) { bars.padding(.top, 6) }
            }
            SettingsBlock(L.text("明细")) {
                ForEach(summary.meta + summary.stats + summary.totalRows) { line in
                    HStack(alignment: .firstTextBaseline, spacing: 20) {
                        Text(line.label).foregroundStyle(Color.dim)
                        Spacer(minLength: 8)
                        Text(line.value).monospacedDigit().multilineTextAlignment(.trailing).selectable()
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.horizontal, 8).padding(.vertical, 8)
                    .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
                    .accessibilityElement(children: .combine)
                }
            }
            VStack(alignment: .leading, spacing: 3) { ForEach(summary.notes, id: \.self) { Text($0) } }
                .font(.note).foregroundStyle(Color.faint)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 8).padding(.top, 14)
        }
    }

    /// The Agents one under another, each with its models; every bar against the largest.
    private var bars: some View {
        let most = summary.groups.compactMap(\.total).max() ?? 0
        return VStack(alignment: .leading, spacing: 12) {
            ForEach(summary.groups) { g in
                VStack(alignment: .leading, spacing: 0) {
                    UsageBar(line: g, most: most, logo: store.agent(g.agent)?["kind"].str ?? "")
                    ForEach(g.models) { UsageBar(line: $0, most: most) }
                }
            }
        }
    }
}

/// An Agent's or a model's share: its name, its bar, its tokens and what they would cost.
private struct UsageBar: View {
    let line: UsageGroup
    let most: Int
    /// The Agent's kind; nil for a model, which stands under its Agent.
    var logo: String?

    var body: some View {
        HStack(spacing: 14) {
            HStack(spacing: 8) {
                if let logo { AgentLogo(kind: logo, size: 16) }
                Text(line.name).lineLimit(1).truncationMode(.middle)
                    .font(logo == nil ? .note : .ui(14, .medium)).foregroundStyle(logo == nil ? Color.dim : .ink)
                    .padding(.leading, logo == nil ? 24 : 0)
            }
            .frame(minWidth: 90, idealWidth: 200, maxWidth: 200, alignment: .leading)
            GeometryReader { g in
                RoundedRectangle(cornerRadius: Radius.chip).fill(logo == nil ? Color.up2 : .dim)
                    .frame(width: most > 0 ? max(2, g.size.width * CGFloat(line.total ?? 0) / CGFloat(most)) : 0)
            }
            .frame(minWidth: 40).frame(height: 10)
            .accessibilityHidden(true)
            Text(line.tokens).frame(width: 60, alignment: .trailing)
            Text(line.estimate ?? line.cost ?? "").font(.note).monospacedDigit().foregroundStyle(Color.faint).lineLimit(1)
                .frame(minWidth: 54, idealWidth: 130, maxWidth: 130, alignment: .trailing)
                .help(line.cost ?? "")
        }
        .font(.mono)
        .padding(.horizontal, 8).padding(.vertical, 5)
        .help(line.help)
        .selectable()
        .accessibilityElement(children: .combine)
    }
}
