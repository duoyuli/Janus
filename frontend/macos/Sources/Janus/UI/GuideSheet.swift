import SwiftUI

/// The guide, one page at a time: what Janus is, a page for each first step with whether the
/// server counts it done and a button that goes where it is done, then where things are once it
/// runs. Esc or 「跳过引导」 closes it; ↩ goes to the next page.
// @project-doc docs/architecture/20261031-frontend.md#guide
struct GuideSheet: View {
    let store: AppStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var page: GuidePage { store.guide.page ?? .welcome }

    var body: some View {
        SheetLayout(title: title, subtitle: subtitle, lead: { EmptyView() }, trailing: { dots }) {
            content.id(page)
        } footer: {
            if page.next != nil {
                Button(L.text("跳过引导")) { store.guide.close() }
                    .help(L.text("之后可以在「设置 › 通用 › 新手引导」重新看"))
            }
            Spacer(minLength: 0)
            if let previous = page.previous {
                Button(L.text("上一步")) { store.guide.page = previous }
            }
            Button(page.next == nil ? L.text("开始用 Janus") : L.text("下一步")) {
                if let next = page.next { store.guide.page = next } else { store.guide.close() }
            }
            .buttonStyle(.primary)
            .keyboardShortcut(.defaultAction)
        }
        .onExitCommand { store.guide.close() }
        .animation(Motion.quick(reduceMotion), value: page)
        .frame(minWidth: 620, idealWidth: 680, minHeight: 460, idealHeight: 520)
    }

    private var title: String {
        switch page {
        case .welcome: L.text("欢迎来到 Janus")
        case .agent: L.text("接入 Agent")
        case .team: L.text("数字员工")
        case .workspace: L.text("工作区")
        case .use: L.text("这样用起来")
        }
    }

    private var subtitle: String {
        switch page {
        case .welcome: L.text("你定目标，一支 Agent 团队替你干活。")
        case .agent: L.text("干活的是你电脑上的 Codex、Claude Code 或 Pi。")
        case .team: L.text("数字员工 = Agent + 职责 + 指令。")
        case .workspace: L.text("工作区 = 一个目录 + 一支数字员工团队。")
        case .use: L.text("配好了就能开工，常用的就这几处。")
        }
    }

    /// Where the person is in the guide: a dot per page, the shown one in the accent color.
    private var dots: some View {
        let pages = GuidePage.allCases
        let at = pages.firstIndex(of: page) ?? 0
        return HStack(spacing: 6) {
            ForEach(pages, id: \.self) { p in
                Circle().fill(p == page ? Color.accent : Color.secondary.opacity(0.3)).frame(width: 7, height: 7)
            }
        }
        .accessibilityElement()
        .accessibilityLabel(L.text("第 \(at + 1) 页，共 \(pages.count) 页"))
    }

    @ViewBuilder private var content: some View {
        switch page {
        case .welcome:
            VStack(alignment: .leading, spacing: 22) {
                HStack(alignment: .top, spacing: 12) {
                    flow("scope", L.text("你提目标"), L.text("在工作区写下想做成的事"))
                    flow("person.3", L.text("负责人派活"), L.text("拆成子任务，协作者并行做"))
                    flow("checkmark.seal", L.text("你来验收"), L.text("看交付和证据，拍板合并"))
                }
                VStack(alignment: .leading, spacing: 10) {
                    Text(L.text("先花一分钟配好三样东西")).font(.headline)
                    ForEach(Array(store.onboarding.enumerated()), id: \.offset) { i, s in
                        HStack(spacing: 8) {
                            StepMark(n: i + 1, done: s.done)
                            Text(s.text).foregroundStyle(s.done ? .secondary : .primary)
                        }
                    }
                }
            }
        case .agent:
            stepPage(.agent, action: L.text("去接入 Agent"), points: [
                ("plus.circle", L.text("在「设置 › 数字员工」添加 Agent，登录账号或填 API")),
                ("checkmark.circle", L.text("保存后 Janus 自动检查，通过就能用")),
                ("info.circle", L.text("负责人要 Codex 或 Claude Code，Pi 只做协作者和对话")),
            ])
        case .team:
            stepPage(.team, action: L.text("去看数字员工"), points: [
                ("person.2", L.text("已经备好一组默认的，绑上 Agent 就能上岗")),
                ("star", L.text("每个团队要一名负责人，由它拆活、派活")),
                ("books.vertical", L.text("Skill 和 MCP 放进资源库，全员可用")),
            ])
        case .workspace:
            stepPage(.workspace, action: L.text("新建工作区"), points: [
                ("folder", L.text("选你的项目目录，任务就在这里改文件")),
                ("arrow.triangle.branch", L.text("Git 仓库里每个任务各改各的，交付时再合并")),
                ("doc.text", L.text("共享资料写项目背景，每个任务都带上")),
            ])
        case .use:
            VStack(alignment: .leading, spacing: 14) {
                place("scope", L.text("提目标"), L.text("在工作区首页写下目标，交给负责人"))
                place("tray", L.text("收件箱"), L.text("要你回答、审批、验收的事都在这"))
                place("bubble.left.and.bubble.right", L.text("对话"), L.text("和一个 Agent 或数字员工一对一聊"))
                place("person.crop.circle", L.text("助理"), L.text("你自己的助理：盯信息、写简报、找出要跟进的事"))
                place("iphone", L.text("手机访问"), L.text("在手机上跟进任务、回答请求"))
                let left = store.onboarding.filter { !$0.done }.count
                if left > 0 {
                    Note(text: L.text("还差 \(left) 步没配好，工作区页顶上会一直提醒。"), tone: .amber)
                }
                Text(L.text("想再看一遍：设置 › 通用 › 新手引导"))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    /// One of the three things Janus does, side by side on the first page.
    private func flow(_ symbol: String, _ title: String, _ line: String) -> some View {
        Card {
            IconTile(symbol: symbol, size: 32)
            Text(title).font(.headline)
            Text(line).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    /// A page for a first step: what to know, then whether it is done and where it is done.
    private func stepPage(_ step: SetupStep, action: String, points: [(String, String)]) -> some View {
        let n = (SetupStep.allCases.firstIndex(of: step) ?? 0) + 1
        let progress = store.onboarding.first { $0.step == step }
        let done = progress?.done == true
        return VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 12) {
                ForEach(points, id: \.1) { symbol, text in
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Image(systemName: symbol).foregroundStyle(Color.accent).frame(width: 18).accessibilityHidden(true)
                        Text(text).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            Card(tint: done ? nil : .accent) {
                HStack(spacing: 10) {
                    StepMark(n: n, done: done)
                    Text(progress?.text ?? "").font(.headline)
                    Pill(done ? L.text("已完成") : L.text("还没做"), done ? .green : .amber)
                    Spacer(minLength: 8)
                    if done {
                        Button(L.text("再去看看")) { store.guide.leave(for: page) }
                    } else {
                        Button(action) { store.guide.leave(for: page) }.buttonStyle(.primary)
                    }
                }
                Text(L.text("做完回来，引导会停在这一步。")).font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    /// Where something is once Janus runs, on the last page.
    private func place(_ symbol: String, _ title: String, _ line: String) -> some View {
        HStack(spacing: 12) {
            IconTile(symbol: symbol, size: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.callout.weight(.semibold))
                Text(line).font(.callout).foregroundStyle(.secondary)
            }
        }
    }
}
