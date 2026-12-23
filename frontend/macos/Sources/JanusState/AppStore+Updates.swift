import JanusBase
import JanusDesign
import JanusPlatform

/// What the person does about updates of the app, from the page, the sidebar and the menus.
// @project-doc docs/architecture/20261031-frontend.md#updates
extension AppStore {
    /// 「检查更新…」: shows the update page and looks for a newer version.
    package func checkForUpdates() {
        openSettings(.updates)
        Task { await services.updater.check() }
    }

    /// Does what the update page's button, or the sidebar's, says.
    package func update(_ action: UpdateStatus.Action) async {
        switch action {
        case .check: await services.updater.check()
        case .download: await services.updater.download()
        case .restart: await restartToUpdate(services.updater)
        case .retry: await services.updater.retry()
        }
    }

    /// 「重启并更新」: reopening the app cuts off the runs and what the steward is at, so with any
    /// under way it asks first.
    func restartToUpdate(_ updater: Updater) async {
        if await updater.isBusy() {
            let asked = question(L.text("现在重启并更新？"), L.text("还有任务、对话在跑，或管家正在做事。重启会中断它们，重开后任务自动接着做。"), ok: L.text("重启并更新"), destructive: false)
            guard services.effects.ask(asked) else { return }
        }
        updater.installStaged()
    }
}
