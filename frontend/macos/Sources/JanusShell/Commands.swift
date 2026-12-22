import AppKit
import JanusBase
import JanusDesign
import JanusRuns
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// Every command in the window is also in the menu bar, with the standard shortcuts where one
/// exists. Commands that do not apply right now stay visible and disabled.
package struct JanusCommands: Commands {
    let model: AppModel

    package init(model: AppModel) {
        self.model = model
    }

    package var body: some Commands {
        // While the demonstration shows, the window's commands wait: they would act on pages out of sight.
        let store = model.stores?.tour == nil ? model.store : nil
        let run = store?.run
        let loops = model.stores?.tour == nil ? model.stores?.loops : nil
        let side = model.stores?.tour == nil ? model.stores?.sidebar : nil
        let onRun = store?.screen?.record != nil && run != nil
        // A chat or a Loop has nothing to pause or stop as a goal run: a Loop is paused on its own page.
        let onGoal = onRun && run?.isChat != true && run?.isLoop != true
        // A task's or a chat's page, with its panel beside the conversation.
        let onPage = onRun && run?.isLoop != true && run?.isConsolidation != true
        CommandGroup(after: .appInfo) {
            Button(L.text("检查更新…")) {
                store?.openSettings(.updates)
                Task { await model.services.updater.check() }
            }.disabled(store == nil)
        }
        CommandGroup(replacing: .appSettings) {
            Button(L.text("设置…")) { store?.openSettings(store?.settingsTab ?? .general) }.keyboardShortcut(",").disabled(store == nil)
        }
        CommandGroup(replacing: .newItem) {
            Button(L.text("新建")) { store?.open(.start(.anywhere)) }.keyboardShortcut("n").disabled(store == nil)
            Button(L.text("新建临时对话")) { store?.open(.start(.loose)) }.keyboardShortcut("n", modifiers: [.command, .option]).disabled(store == nil)
            Button(L.text("新建项目…")) { store?.show(.newProject) }.keyboardShortcut("n", modifiers: [.command, .shift]).disabled(store == nil)
            Divider()
            Button(L.text("打开 Markdown 文件…")) { if let store { DocumentWindow.choose(store) } }.keyboardShortcut("o").disabled(store == nil)
        }
        CommandGroup(replacing: .importExport) {
            Button(L.text("导出审计日志…")) { run?.exportLog() }.keyboardShortcut("e", modifiers: [.command, .shift]).disabled(!onRun)
        }
        CommandGroup(before: .sidebar) {
            // The panel beside the conversation, as the bar's buttons open and close it.
            Button(L.text("改动")) { run?.toggle(.changes) }.keyboardShortcut("1").disabled(!onPage)
            Button(run?.isChat == true && onPage ? L.text("计划") : L.text("验收标准")) { run?.toggle(.plan) }.keyboardShortcut("2").disabled(!onPage)
            Button(L.text("产出")) { run?.toggle(.files) }.keyboardShortcut("3").disabled(!onPage)
            Button(L.text("审计日志")) { run?.toggle(.audit) }.keyboardShortcut("4").disabled(!onPage || run?.isChat == true)
            // Of the page shown, a task's or the steward's.
            let steward = store?.screen == .steward && store?.stewardTab != nil
            let full = steward ? store?.stewardPanelFull == true : run?.panelFull == true
            Button(full ? L.text("右侧面板和对话并排") : L.text("右侧面板铺满页面")) {
                if steward { store?.stewardPanelFull.toggle() } else { run?.panelFull.toggle() }
            }
            .keyboardShortcut("p", modifiers: [.command, .control]).disabled(!steward && !(onPage && run?.panel != nil))
            Button(side?.open == false ? L.text("显示侧栏") : L.text("隐藏侧栏")) { side?.open.toggle() }
                .keyboardShortcut("s", modifiers: [.command, .control]).disabled(side == nil)
            // One way back everywhere (docs/architecture/20261206-macos_ui_conventions.md#navigation): to
            // the page the person came from.
            Button(L.text("返回")) { store?.back() }.keyboardShortcut("[").disabled(!(store?.canGoBack ?? false))
            Button(L.text("前进")) { store?.goForward() }.keyboardShortcut("]").disabled(store?.forwardStack.isEmpty ?? true)
            Divider()
            Button(L.text("刷新")) { Task { await model.refresh() } }.keyboardShortcut("r").disabled(store == nil)
            Divider()
            // A picture shown large (`LargeImage`) zooms with these too; its popover takes the same
            // keys itself while it has them. On exactly while it shows: the popover shows while
            // `largeImage` names its thumbnail, which clears it as it leaves the screen.
            let noPicture = store?.largeImage == nil
            Button(L.text("放大图片")) { ZoomScrollView.shown?.step(.zoomIn) }.keyboardShortcut("+").disabled(noPicture)
            Button(L.text("缩小图片")) { ZoomScrollView.shown?.step(.zoomOut) }.keyboardShortcut("-").disabled(noPicture)
            Button(L.text("显示整张图片")) { ZoomScrollView.shown?.step(.whole) }.keyboardShortcut("0").disabled(noPicture)
            Divider()
        }
        CommandMenu(L.text("任务")) {
            let r = run?.state.run
            // What the server allows at the shown position (a replayed one allows nothing).
            let allowed = run?.shown.allowed ?? RunActions()
            Button(r?.paused == true ? L.text("继续") : L.text("暂停")) { Task { await run?.togglePause() } }
                .keyboardShortcut("p", modifiers: [.command, .shift])
                .disabled(!(onGoal && allowed.ok(r?.paused == true ? "resume" : "pause")))
            Button(L.text("从中断处继续")) { Task { await run?.act(.resumeRun) } }
                .disabled(!(onGoal && allowed.ok("resumeRun")))
            Button(L.text("停止任务…")) { if let run { cancelRun(run) } }.disabled(!(onGoal && allowed.ok("cancel")))
            Divider()
            // The approval above the composer on screen, while the composer is empty: a bare ↩
            // answers nothing, so a Return typed in a message never approves.
            Button(L.text("选建议的回答")) { run?.answerDocked(deny: false) }
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(!(onRun && run?.dock?.primary != nil))
            Button(L.text("拒绝这一次")) { run?.answerDocked(deny: true) }
                .keyboardShortcut(.delete, modifiers: .command)
                .disabled(!(onRun && run?.dock?.deny != nil))
            Button(run?.isChat == true && onRun ? L.text("删除对话…") : run?.isLoop == true && onRun ? L.text("删除值班…") : L.text("删除任务…"), role: .destructive) {
                if let run {
                    if run.isLoop, let loops, let loop = loops.loop(ofRun: run.id) {
                        Task { await loops.deleteLoop(loop) }
                    } else {
                        Task { await run.store.deleteRecord(run.id, owner: run.owner, title: run.state.page.title, project: run.store.project(run.projectId)?.name, allowed: .null) }
                    }
                }
            }
            // As the server allows: a chat or a Loop goes even while it talks; a goal is stopped first.
            .disabled(!(onRun && run?.loaded == true && run?.state.allowed.ok("delete") == true))
            Divider()
            Button(L.text("复制交付摘要")) { run?.copySummary() }.keyboardShortcut("c", modifiers: [.command, .shift]).disabled(!onRun || run?.state.latestDelivery == nil)
            Button(L.text("回到实时")) { run?.replay = nil }.disabled(!(run?.isReplaying ?? false))
        }
        CommandGroup(replacing: .help) {
            Button(L.text("新手引导")) { store?.replayGuide() }.disabled(store == nil)
            Button(L.text("观看演示")) { model.stores?.startTour() }.disabled(store == nil)
            Button(L.text("反馈问题…")) { store?.openSettings(.feedback) }.disabled(store == nil)
            Button(L.text("打开日志")) { model.openLogs() }
        }
    }
}
