import AppKit
import SwiftUI

/// The usage over a period, across every run: Agents and their models, the token total and its
/// parts, active days and the cache hit rate, from `GET /api/usage`. The last period picked comes
/// back next time.
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_summary
struct UsageSettingsView: View {
    let store: AppStore
    @AppStorage("janus.usagePeriod", store: .janus) private var period: UsagePeriod = .days30
    @Local private var summary: UsageSummary?
    @Local private var failure: Problem?
    @Local private var syncing = false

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
                    Button(syncing ? L.text("正在同步价格…") : L.text("同步价格")) { Task { await syncPrices() } }
                        .disabled(syncing)
                        .help(L.text("立即从 models.dev 下载最新的模型价格"))
                    if let summary {
                        Button(L.text("复制用量")) {
                            copyText(summary.text)
                            store.show(L.text("已复制用量"))
                        }
                    }
                }
                if let failure {
                    ProblemNote(problem: failure, store: store)
                } else if let summary {
                    Card(padding: 22) { UsageSummaryCard(summary: summary) }
                        .frame(maxWidth: 520)
                        .frame(maxWidth: .infinity)
                } else {
                    ProgressView().frame(maxWidth: .infinity)
                }
            }
            .padding(20)
        }
        .task(id: period) { await load() }
    }

    private func syncPrices() async {
        syncing = true
        defer { syncing = false }
        do {
            try await store.syncPrices()
            await load()
        } catch {
            store.fail(error, context: L.text("同步价格失败"))
        }
    }

    private func load() async {
        do {
            summary = try await store.usageSummary(period)
            failure = nil
        } catch {
            var p = Problem.of(error)
            p.context = L.text("读取用量失败")
            failure = p
        }
    }
}
