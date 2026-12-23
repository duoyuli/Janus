import Foundation
import JanusBase

/// What the update page says at its top, in one place: how things stand, a quieter line on it, how
/// far a download is, and the one thing to do now.
// @project-doc docs/architecture/20261031-frontend.md#updates
package struct UpdateStatus: Equatable {
    /// What the page's one button does.
    package enum Action {
        case check, download, restart, retry

        package var label: String {
            switch self {
            case .check: L.text("检查更新")
            case .download: L.text("下载更新")
            case .restart: L.text("重启并更新")
            case .retry: L.text("重试")
            }
        }
    }

    package var title: String
    package var note = ""
    /// How much of the download is here, while it runs and while it is checked.
    package var progress: Updater.Download?
    /// Something goes on that has no measure.
    package var busy = false
    package var action: Action?
    /// Why it did not work.
    package var problem: Problem?
}

extension Updater {
    /// What to say of the update now.
    package var status: UpdateStatus {
        guard enabled else {
            return UpdateStatus(title: L.text("这个 Janus 不会自己更新"), note: L.text("从 GitHub 下载安装的 Janus 才检查更新"))
        }
        let new = latest.map { Self.label($0.version) } ?? ""
        switch state {
        case .idle:
            return UpdateStatus(title: L.text("还没检查过更新"), note: L.text("打开后会自己检查，之后每 5 分钟一次"), action: .check)
        case .checking:
            return UpdateStatus(title: L.text("正在检查更新…"), busy: true)
        case .upToDate:
            let at = checkedAt.map { L.text("\(L.dateTime($0.timeIntervalSince1970 * 1000)) 检查过") } ?? ""
            return UpdateStatus(title: L.text("已是最新"), note: at, action: .check)
        case .available:
            return UpdateStatus(title: L.text("有新版本 \(new)"), note: L.text("要下载 \(L.bytes(downloadSize))，下载时照常用"), action: .download)
        case .downloading(let progress):
            return UpdateStatus(title: L.text("正在下载 \(new)"), note: "\(L.bytes(progress.done)) / \(L.bytes(progress.total))", progress: progress)
        case .verifying:
            return UpdateStatus(title: L.text("正在校验 \(new)"), note: L.text("下载完了，确认它完整、没被改过"), busy: true)
        case .ready:
            let note = automatic
                ? L.text("没有事在做时会自己装上。现在装会重开 Janus，进行中的任务重开后接着做。")
                : L.text("装上时会重开 Janus，进行中的任务重开后接着做。")
            return UpdateStatus(title: L.text("\(new) 已下载"), note: note, action: .restart)
        case .relaunching:
            return UpdateStatus(title: L.text("正在重开 Janus…"), busy: true)
        case .failed(.check, let problem):
            return UpdateStatus(title: L.text("没能检查更新"), action: .retry, problem: problem)
        case .failed(.install, let problem):
            return UpdateStatus(title: L.text("没能更新到 \(new)"), action: .retry, problem: problem)
        }
    }
}
